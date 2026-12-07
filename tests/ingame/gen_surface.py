#!/usr/bin/env python3
"""Regenerate surface.lua's UPSTREAM list from a ClassicAPI checkout.

usage: gen_surface.py <ClassicAPI checkout> (keeps surface.lua's code and FLOOR, swaps the list)
"""
import glob, os, re, sys

src = sys.argv[1]
names = set()
for f in glob.glob(os.path.join(src, "src/**/*.cpp"), recursive=True):
    s = open(f, encoding="utf-8", errors="replace").read()
    names.update(re.findall(r'Register(?:GlobalFunction|GlobalAlias)\(\s*"([A-Za-z_0-9]+)"', s))
    for t, n in re.findall(r'RegisterTableFunction\(\s*"([A-Za-z_0-9.]+)"\s*,\s*"([A-Za-z_0-9]+)"', s):
        names.add(t + "." + n)
lines, cur = [], ""
for n in sorted(names):
    piece = '"%s", ' % n
    if len(cur) + len(piece) > 98:
        lines.append(cur.rstrip())
        cur = ""
    cur += piece
lines.append(cur.rstrip())
here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "surface.lua")
lua = open(here).read()
body = "local UPSTREAM = {\n" + "\n".join("    " + l for l in lines) + "\n}"
lua = re.sub(r"local UPSTREAM = \{.*?\n\}", lambda _: body, lua, flags=re.S)
lua = re.sub(r"\d+ names;", "%d names;" % len(names), lua, count=1)
open(here, "w").write(lua)
print(len(names), "names")
