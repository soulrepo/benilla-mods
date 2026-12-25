#!/usr/bin/env python3
"""C_APIDocumentation's data: read ClassicAPI's C++ descriptors (Game::Doc) and write one line per
system, `name<TAB>namespace<TAB>Lua table`, sorted by name.
Usage: apidoc.py <ClassicAPI src folder> <output file>"""
import re, sys, os, collections

TOK = re.compile(r'''//[^\n]*|/\*.*?\*/|(?P<raw>R"\((?P<rawtext>.*?)\)")|(?P<str>"(?:\\.|[^"\\])*")|(?P<chr>'(?:\\.|[^'\\])')'''
                 r'''|(?P<num>\d[\w.]*)|(?P<id>[A-Za-z_]\w*(?:::[A-Za-z_~]\w*)*)|(?P<op>->|::|<<|>>|\S)''', re.S)
ESC = {'n': '\n', 't': '\t', '"': '"', '\\': '\\', "'": "'", 'r': '\r', '0': '\0'}

def unescape(s):
    out = re.sub(r'\\x([0-9a-fA-F]{2})|\\(.)', lambda m: chr(int(m[1], 16)) if m[1] else ESC.get(m[2], m[2]), s)
    return out

def tokens(text):
    text = re.sub(r'^[ \t]*#(?:\\\n|[^\n])*', '', text, flags=re.M)
    for m in TOK.finditer(text):
        k = m.lastgroup
        if m['raw']: yield ('str', m['rawtext'])
        elif m['str']: yield ('str', unescape(m['str'][1:-1]))
        elif m['num']: yield ('num', m['num'])
        elif m['id']: yield ('id', m['id'])
        elif m['op'] or m['chr']: yield ('op', m[0])

def parse(t, i, stop):
    """An expression up to a token of `stop` at this level."""
    parts = []
    while i < len(t) and not (t[i][0] == 'op' and t[i][1] in stop):
        k, v = t[i]
        if k == 'op' and v in '{(':
            items, i = parse_list(t, i + 1, '}' if v == '{' else ')')
            if v == '(' and parts and parts[-1][0] == 'id': parts[-1] = ('call', parts[-1][1], items)
            elif parts and parts[-1][0] == 'id': parts[-1] = ('call', parts[-1][1], items)
            else: parts.append(('list', items))
            continue
        if k == 'str' and parts and parts[-1][0] == 'str': parts[-1] = ('str', parts[-1][1] + v)
        else: parts.append((k, v))
        i += 1
    if parts and parts[0] == ('op', '&'): parts = parts[1:]
    return (parts[0] if len(parts) == 1 else ('expr', parts)), i

def parse_list(t, i, end):
    items = []
    while t[i] != ('op', end):
        e, i = parse(t, i, ',' + end)
        items.append(e)
        if t[i] == ('op', ','): i += 1
    return items, i + 1

def short(name): return name.split('::')[-1]

SRC, OUT = sys.argv[1], sys.argv[2]
decl_kinds = {'Field', 'Function', 'Structure', 'Event', 'EventDoc', 'Method', 'EnumIntegerEntry', 'AutoReserve'}
files = {}
for d, _, names in os.walk(SRC):
    if '/embed' in d: continue
    for n in sorted(names):
        if n.endswith(('.cpp', '.h')): files[os.path.join(d, n)] = list(tokens(open(os.path.join(d, n), encoding='utf-8', errors='replace').read()))

consts_global = {}
decls = {}
def scan(path, t):
    consts, d = {}, collections.OrderedDict()
    i = 0
    while i < len(t) - 3:
        k, v = t[i]
        if k == 'id' and v != 'enum' and t[i + 1][0] == 'id' and t[i + 2][0] == 'op' and t[i + 2][1] in '[{=' and (t[i-1] != ('op', '.')):
            kind, name, j = short(v), t[i + 1][1], i + 2
            if t[j] == ('op', '['):
                while t[j] != ('op', ']'): j += 1
                j += 1
            if j < len(t) and t[j] == ('op', '='): j += 1
            if j < len(t):
                try: e, j2 = parse(t, j, ';')
                except IndexError: i += 1; continue
                if kind in decl_kinds or (e[0] == 'list' and e[1] and all(x[0] == 'list' for x in e[1])): d[name] = (kind, e)
                elif kind in ('int', 'uint32_t', 'int32_t', 'uint8_t', 'char', 'bool', 'size_t', 'uint16_t', 'long', 'float', 'double', 'const'): consts[name] = e
        elif k == 'op' and v in '*' and t[i + 1][0] == 'id' and t[i + 2] == ('op', '=') :
            try:
                e, _ = parse(t, i + 3, ';'); consts[t[i + 1][1]] = e
            except IndexError: pass
        elif k == 'id' and v == 'enum':
            j = i + 1
            while j < len(t) and t[j][1] not in ('{', ';'): j += 1
            if t[j] == ('op', '{'):
                try: items, _ = parse_list(t, j + 1, '}')
                except IndexError: items = []
                last = -1
                for e in items:
                    if e[0] == 'expr' and len(e[1]) >= 3 and e[1][1] == ('op', '='):
                        consts[e[1][0][1]] = ('expr', e[1][2:]) if len(e[1]) > 3 else e[1][2]
                        last = e[1][0][1]; off = 0
                    elif e[0] == 'id':
                        off = (off + 1) if last != -1 else (off + 1 if 'off' in dir() and last == -2 else 0)
                        if last == -1: last, off = -2, 0
                        consts[e[1]] = ('num', str(off)) if last == -2 else ('expr', [('id', last), ('op', '+'), ('num', str(off))])
        i += 1
    return consts, d

for p, t in files.items():
    c, d = scan(p, t)
    decls[p] = (c, d)
    for k, v in c.items(): consts_global.setdefault(k, v)

problems = []
class Scope:
    def __init__(s, path): s.path = path; s.c, s.d = decls[path]
    def text(s, e, depth=0):
        if e is None or depth > 8: return None
        if e[0] == 'str': return e[1]
        if e[0] == 'id':
            n = short(e[1])
            if n == 'nullptr': return None
            v = s.c.get(n) or consts_global.get(n)
            if v: return s.text(v, depth + 1)
        if e[0] == 'expr':
            parts = [s.text(p, depth + 1) for p in e[1] if p[0] in ('str', 'id')]
            if len(parts) == len(e[1]) and all(parts): return ''.join(parts)
        if e[0] == 'list' and len(e[1]) == 1: return s.text(e[1][0], depth + 1)
        return None
    def number(s, e, depth=0):
        if depth > 12: return None
        if e[0] == 'num':
            try: return int(e[1].rstrip('uUlL'), 0)
            except ValueError:
                try: return float(e[1].rstrip('fF'))
                except ValueError: return None
        if e[0] == 'id':
            n = short(e[1])
            v = s.c.get(n) or consts_global.get(n)
            return s.number(v, depth + 1) if v else None
        if e[0] == 'list' and len(e[1]) == 1: return s.number(e[1][0], depth + 1)
        if e[0] == 'call' and short(e[1]) in ('static_cast', 'int') and e[2]: return s.number(e[2][0], depth + 1)
        if e[0] == 'expr':
            out = ''
            for p in e[1]:
                if p[0] == 'op' and p[1] in '+-*/|&~<<>>()': out += p[1]
                else:
                    n = s.number(p, depth + 1)
                    if n is None: return None
                    out += '(%r)' % n
            try: return eval(out, {'__builtins__': {}})
            except Exception: return None
        return None
    def look(s, e, kind=None):
        if e is None: return None
        if e[0] == 'expr' and e[1] and e[1][0][0] == 'id': e = e[1][0]
        if e[0] != 'id': return None
        n = short(e[1])
        if n in s.d: return s, s.d[n]
        for p, (c, d) in decls.items():
            if n in d and (kind is None or d[n][0] in kind) and e[1] != n: return Scope(p), d[n]
        for p, (c, d) in decls.items():
            if p.endswith('.h') and n in d: return Scope(p), d[n]
        return None

def field(s, e):
    if e[0] == 'call':
        f, a = short(e[1]), e[2]
        g = lambda i: s.text(a[i]) if len(a) > i else None
        if f == 'Req': return (g(0), g(1), False, None, g(2))
        if f == 'Opt': return (g(0), g(1), g(2) is None, g(2), g(3))
        if f == 'Vararg': return ('...', g(0), True, None, g(1))
        if f == 'Field': e = ('list', a)
    if e[0] == 'list':
        a = e[1]; g = lambda i: s.text(a[i]) if len(a) > i else None
        return (g(0), g(1), len(a) > 2 and a[2] == ('id', 'true'), g(3), g(4))
    hit = s.look(e)
    if hit: return field(hit[0], hit[1][1])
    problems.append((s.path, 'field', e)); return None

def fields(s, e):
    if e is None: return []
    if e[0] == 'list': return [f for f in (field(s, x) for x in e[1]) if f]
    if e[0] == 'call' and short(e[1]) in ('FieldList', 'ArrayRef'): return fields(s, e[2][0]) if e[2] else []
    hit = s.look(e, ('Field',))
    if hit: return fields(hit[0], hit[1][1])
    if e != ('id', 'nullptr'): problems.append((s.path, 'fields', e))
    return []

def args_of(e):
    return e[1] if e[0] == 'list' else e[2] if e[0] == 'call' else []

def function(s, e):
    if e is None or e == ('id', 'nullptr'): return None
    if e[0] == 'id' and short(e[1]) == 'Deprecated': return 'deprecated'
    hit = s.look(e, ('Function',))
    if hit: s, e = hit[0], hit[1][1]
    a = args_of(e)
    if not a: problems.append((s.path, 'function', e)); return None
    at = lambda i: a[i] if len(a) > i else None
    return dict(summary=s.text(a[0]), args=fields(s, at(1)), rets=fields(s, at(2)),
                system=s.text(at(3)), extension=at(4) == ('id', 'true'))

REGISTRY = {'GAMETOOLTIP': 'GameTooltipAPI', 'REGION': 'SimpleScriptRegionAPI', 'FRAME': 'SimpleFrameAPI', 'TEXTURE': 'SimpleTextureAPI',
    'FONTSTRING': 'SimpleFontStringAPI', 'FONT': 'SimpleFontAPI', 'EDITBOX': 'SimpleEditBoxAPI', 'MODEL': 'SimpleModelAPI',
    'BUTTON': 'SimpleButtonAPI', 'SLIDER': 'SimpleSliderAPI', 'STATUSBAR': 'SimpleStatusBarAPI', 'MESSAGEFRAME': 'SimpleMessageFrameAPI',
    'SIMPLEHTML': 'SimpleHTMLAPI', 'SCROLLINGMESSAGEFRAME': 'SimpleScrollingMessageFrameAPI', 'PLAYERMODEL': 'SimplePlayerModelAPI',
    'DRESSUPMODEL': 'SimpleDressUpModelAPI'}
entries, structs, events = collections.OrderedDict(), [], []
def record(kind, table, name, env, doc, system=None, values=None):
    if name is None or doc == 'deprecated': return
    k = (kind, table, name)
    e = entries.setdefault(k, dict(kind=kind, table=table, name=name, env=0, doc=None, system=system, values=values))
    e['env'] |= env
    e['doc'] = e['doc'] or doc

def flatten(e):
    if e[0] == 'expr': return [x for p in e[1] for x in flatten(p)]
    return [e]

for p, t in files.items():
    s = Scope(p)
    for name, (kind, e) in s.d.items():
        a = args_of(e)
        if kind == 'Structure' and len(a) >= 3: structs.append((s.text(a[0]), s.text(a[1]), fields(s, a[2]), s.text(a[3]) if len(a) > 3 else None))
        if kind == 'AutoReserve' and a and s.text(a[0]):
            hit = s.look(a[1]) if len(a) > 1 else None
            if hit:
                b = args_of(hit[1][1]); h = hit[0]
                events.append((s.text(a[0]), h.text(b[0]), h.text(b[1]), fields(h, b[2]) if len(b) > 2 else []))
    # Which passes run each function: the glue pass for one a GlueModuleAutoRegister names.
    glue, world, fn, depth, spans = set(), set(), None, 0, []
    for i in range(len(t) - 4):
        if t[i][0] == 'id' and short(t[i][1]) in ('GlueModuleAutoRegister', 'ModuleAutoRegister'):
            for j in range(i + 1, min(i + 8, len(t))):
                if t[j] == ('op', '&') and t[j + 1][0] == 'id':
                    (glue if short(t[i][1]).startswith('Glue') else world).add(short(t[j + 1][1])); break
    calls, owner, stack = collections.defaultdict(set), {}, []
    current = None
    for i in range(len(t) - 2):
        if t[i][0] == 'op' and t[i][1] == '{':
            j = i - 1
            name = None
            if t[j] == ('op', ')'):
                d = 0
                while j >= 0:
                    if t[j] == ('op', ')'): d += 1
                    if t[j] == ('op', '('):
                        d -= 1
                        if d == 0: break
                    j -= 1
                if j > 0 and t[j - 1][0] == 'id' and t[j - 1][1] not in ('for', 'if', 'while', 'switch'): name = short(t[j - 1][1])
            stack.append(current)
            if current is None and name: current = name
        elif t[i][0] == 'op' and t[i][1] == '}':
            if stack: current = stack.pop()
        elif t[i][0] == 'id' and t[i + 1] == ('op', '(') and current:
            calls[current].add(short(t[i][1]))
            owner[i] = current
    def reach(roots):
        seen, todo = set(), list(roots)
        while todo:
            f = todo.pop()
            if f in seen: continue
            seen.add(f); todo += calls.get(f, ())
        return seen
    glue, world = reach(glue), reach(world)
    own_widget = next((s.text(parse_list(t, i + 2, ')')[0][1]) for i in range(len(t) - 2)
                       if t[i][0] == 'id' and short(t[i][1]) == 'NameWidgetSystem' and t[i + 1] == ('op', '(') and '/api/' not in p), None)
    def env_of(i, default):
        f = owner.get(i)
        return ((1 if f in world else 0) | (2 if f in glue else 0)) or default
    for i, (k, v) in enumerate(t):
        if k != 'id' or i + 1 >= len(t) or t[i + 1] != ('op', '('): continue
        f = short(v)
        if f not in ('RegisterTableFunction', 'RegisterGlobalFunction', 'RegisterGlueFunction', 'RegisterGlobalAlias',
                     'RegisterFrameMethods', 'RecordFrameMethods', 'RegisterIntegerEnum', 'RegisterConstants') or p.endswith(('/Game.cpp', '/Game.h', '/Documentation.cpp', '/Documentation.h')): continue
        try: a, _ = parse_list(t, i + 2, ')')
        except IndexError: continue
        env = env_of(i, 2 if f == 'RegisterGlueFunction' else 1)
        def member(e): return e is not None and e[0] == 'expr' and len(e[1]) >= 3 and e[1][1] in (('op', '.'), ('op', '->'))
        nm = {'RegisterTableFunction': 1}.get(f, 0)
        if f in ('RegisterTableFunction', 'RegisterGlobalFunction', 'RegisterGlueFunction', 'RegisterGlobalAlias'):
            table = s.text(a[0]) if nm else None
            rows = [(a[nm], a[-1] if len(a) > nm + 1 else None)]
            if member(a[nm]):
                # A loop over a local array of { name, function, descriptor } rows.
                rows = []
                j = i
                while j > 0 and t[j] != ('id', 'for'): j -= 1
                loop = [short(x[1]) for x in t[j:i] if x[0] == 'id' and short(x[1]) in s.d]
                for row in (s.d[loop[-1]][1][1] if loop else []):
                    r = args_of(row)
                    doc = [x for x in r if x[0] == 'id' and s.look(x, ('Function',)) and s.look(x)[1][0] == 'Function']
                    strs = [x for x in r if s.text(x) is not None]
                    if strs: rows.append((strs[0], doc[-1] if doc else None))
            for n, d in rows:
                n2 = s.text(n)
                if n2 is None: problems.append((p, 'name', n)); continue
                doc = function(s, d) if d is not None and (d[0] != 'id' or not short(d[1]).startswith('Script_')) else None
                record('table' if nm else 'global', table, n2, env, doc)
        elif f in ('RegisterFrameMethods', 'RecordFrameMethods'):
            reg = next((m for x in flatten(a[0]) for m in re.findall(r'VAR_(\w+?)_METHOD_REGISTRY', repr(x))), None)
            system_name = REGISTRY.get(reg) or own_widget
            hit = s.look(a[1])
            if not hit: problems.append((p, 'methods', a[1])); continue
            docs = {}
            d = s.look(a[2]) if len(a) > 2 else None
            for m in args_of(d[1][1]) if d else []:
                r = args_of(m)
                if len(r) > 1: docs[d[0].text(r[0])] = function(d[0], r[1])
            for m in args_of(hit[1][1]):
                r = args_of(m)
                n = hit[0].text(r[0]) if r else None
                # One set of methods over a list of registries: every one the file names.
                every = sorted({REGISTRY[m] for x in t if x[0] == 'id' for m in re.findall(r'VAR_(\w+?)_METHOD_REGISTRY', x[1]) if m in REGISTRY})
                if n and reg is None and not own_widget and every:
                    for one in every: record('method', one, n, env, docs.get(n))
                elif n and system_name: record('method', system_name, n, env, docs.get(n))
                elif n: problems.append((p, 'registry', (reg, n)))
        else:
            enum = f == 'RegisterIntegerEnum'
            if len(a) < (4 if enum else 3): continue
            name, arr, system = (a[1], a[2], a[3]) if enum else (a[0], a[1], a[2])
            hit = s.look(arr)
            if not hit: problems.append((p, 'enum', arr)); continue
            vals = []
            for r in args_of(hit[1][1]):
                r = args_of(r)
                n, v2 = (hit[0].text(r[0]), hit[0].number(r[1])) if len(r) > 1 else (None, None)
                if n is None or v2 is None: problems.append((p, 'value', r)); continue
                vals.append((n, v2))
            record('enum' if enum else 'constants', None, s.text(name), env, None, s.text(system), vals)

def q(v):
    if v is None: return 'nil'
    if isinstance(v, bool): return 'true' if v else 'false'
    if isinstance(v, (int, float)): return repr(v)
    return '"' + v.replace('\\', '\\\\').replace('"', '\\"').replace('\n', '\\n').replace('\t', '\\t') + '"'
def table(pairs): return '{' + ','.join('%s=%s' % kv for kv in pairs if kv[1] is not None) + '}'
def array(items): return '{' + ','.join(items) + '}'
def docs(*lines):
    lines = [l for l in lines if l]
    return array(map(q, lines)) if lines else None
def default(v):
    if v is None: return None
    if v in ('true', 'false') or v.startswith('"'): return v
    try: return repr(int(v, 0))
    except ValueError:
        try: return repr(float(v))
        except ValueError: return '0'
def rows(fs):
    return array(table([('Name', q(n)), ('Type', q(ty)), ('Nilable', q(nil)), ('Default', default(d)), ('Documentation', docs(doc))])
                 for n, ty, nil, d, doc in fs) if fs else None

def system_of(e):
    if e['kind'] == 'table': return e['table'][2:] if e['table'].startswith('C_') and len(e['table']) > 2 else e['table']
    if e['kind'] == 'global': return e['doc'] and e['doc']['system']
    return e['table'] if e['kind'] == 'method' else e['system']
systems = collections.OrderedDict()
def system(name, ns=None, ty=None, env=0):
    if not name: return
    r = systems.setdefault(name.lower(), dict(name=name, ns=None, type='System', env=0))
    r['ns'] = r['ns'] or ns; r['type'] = ty or r['type']; r['env'] |= env
for e in entries.values():
    k = e['kind']
    if k == 'table': system(system_of(e), e['table'], 'System', e['env'])
    elif k == 'global': system(system_of(e), None, 'System', e['env'])
    elif k == 'method': system(system_of(e), None, 'ScriptObject', e['env'])
    else: system(system_of(e))
for st in structs: system(st[1])
for ev in events: system(ev[1])
ENV = {0: 'All', 3: 'All', 2: 'Glue', 1: 'Game'}
out = []
for key, r in sorted(systems.items()):
    mine = [e for e in entries.values() if (system_of(e) or '').lower() == key]
    fns = []
    for e in mine:
        if e['kind'] not in ('table', 'global', 'method') or e['name'].startswith('_classicapi_'): continue
        note = None if e['env'] == r['env'] or not e['env'] else ('Available only on the glue screen.' if e['env'] == 2 else 'Available only in-game.')
        d = e['doc']
        if d is None: extra = [('Documentation', docs('Not documented yet. Its arguments and return values are not listed here.', note))]
        else: extra = [('Documentation', docs(d['summary'], 'ClassicAPI extension - not part of the Blizzard API.' if d['extension'] else None, note)),
                       ('Arguments', rows(d['args'])), ('Returns', rows(d['rets']))]
        fns.append(table([('Name', q(e['name'])), ('Type', '"Function"')] + extra))
    evs = [table([('Name', q(''.join(w.capitalize() for w in n.split('_')))), ('Type', '"Event"'), ('LiteralName', q(n)), ('Documentation', docs(doc)), ('Payload', rows(pl))])
           for n, sy, doc, pl in events if (sy or '').lower() == key]
    tabs = [table([('Name', q(n)), ('Type', '"Structure"'), ('Documentation', docs(doc)), ('Fields', rows(fs))]) for n, sy, fs, doc in structs if (sy or '').lower() == key]
    for e in mine:
        v = e['values']
        if e['kind'] == 'enum':
            nums = [x for _, x in v] or [0]
            tabs.append(table([('Name', q(e['name'])), ('Type', '"Enumeration"'), ('NumValues', len(v)), ('MinValue', min(nums)), ('MaxValue', max(nums)),
                ('Fields', array(table([('Name', q(n)), ('Type', q(e['name'])), ('EnumValue', x)]) for n, x in v))]))
        elif e['kind'] == 'constants':
            tabs.append(table([('Name', q(e['name'])), ('Type', '"Constants"'), ('Values', array(table([('Name', q(n)), ('Type', '"number"'), ('Value', x)]) for n, x in v))]))
    body = table([('Name', q(r['name'])), ('Type', q(r['type'])), ('Namespace', q(r['ns']) if r['ns'] else None), ('Environment', q(ENV[r['env']])),
                  ('Functions', array(fns)), ('Events', array(evs)), ('Tables', array(tabs))])
    assert '\n' not in body
    out.append('%s\t%s\t%s\n' % (r['name'], r['ns'] or '', body))
open(OUT, 'w', encoding='utf-8').writelines(out)
kinds = collections.Counter(e['kind'] for e in entries.values())
bare = [e for e in entries.values() if e['kind'] in ('table', 'global', 'method') and e['doc'] is None]
print(len(out), 'systems', dict(kinds), len(structs), 'structures', len(events), 'events;', len(bare), 'without a descriptor;', len(problems), 'unread')
if '-v' in sys.argv:
    for x in problems[:60]: print(x[0].replace(SRC, ''), x[1], str(x[2])[:140])
    print([(e['table'], e['name']) for e in bare][:80])
