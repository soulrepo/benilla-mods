//! `C_StringUtil`'s text and number functions (`text/StringUtil.cpp`). The formatter factories are
//! in `lua/late2.lua` and `lua/ref_numbers.lua`.

use mlua::{Lua, Value, Variadic};

type Args = Variadic<Value>;

/// An argument error, worded as `lua/Arg.cpp` words it.
fn bad(arg: usize, what: &str, usage: &str) -> mlua::Error {
    let dash = if what.is_empty() { "" } else { " - " };
    mlua::Error::RuntimeError(format!("bad argument #{arg} to '?' ({what}{dash}{usage})"))
}

/// A `stringView` argument, `None` when it is missing.
fn view(args: &Args, arg: usize, usage: &str) -> mlua::Result<Option<Vec<u8>>> {
    match args.get(arg - 1) {
        None | Some(Value::Nil) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_bytes().to_vec())),
        Some(v @ (Value::Integer(_) | Value::Number(_))) => Ok(Some(v.to_string()?.into_bytes())),
        Some(_) => Err(bad(arg, "", usage)),
    }
}

fn need(args: &Args, arg: usize, usage: &str) -> mlua::Result<Vec<u8>> {
    view(args, arg, usage)?.ok_or_else(|| bad(arg, "", usage))
}

/// A `string` argument: up to its first NUL.
fn text(args: &Args, usage: &str) -> mlua::Result<Vec<u8>> {
    let mut s = need(args, 1, usage)?;
    s.truncate(s.iter().position(|&b| b == 0).unwrap_or(s.len()));
    Ok(s)
}

fn number(args: &Args, arg: usize) -> Option<f64> {
    match args.get(arg - 1)? {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        Value::String(s) => s.to_string_lossy().trim().parse().ok(),
        _ => None,
    }
}

fn finite(args: &Args, usage: &str) -> mlua::Result<f64> {
    if matches!(args.first(), None | Some(Value::Nil)) {
        return Err(bad(1, "", usage));
    }
    number(args, 1).filter(|v| v.is_finite()).ok_or_else(|| bad(1, "must be a finite number", usage))
}

const TWO63: f64 = 9_223_372_036_854_775_808.0;

/// The x64 client's `cvttsd2si`: the lowest integer for a number that does not fit.
fn trunc(d: f64) -> i64 {
    if (-TWO63..TWO63).contains(&d) { d as i64 } else { i64::MIN }
}

/// The client's double to `uint64`.
fn trunc_unsigned(d: f64) -> u64 {
    if d < TWO63 {
        return trunc(d) as u64;
    }
    let rest = d - TWO63;
    let high = if rest < TWO63 { 1 << 63 } else { 0 };
    (trunc(rest) as u64).wrapping_add(high)
}

/// Half away from zero, through the unsigned conversion.
fn round(v: f64) -> i64 {
    if v > 0.0 { trunc_unsigned(v + 0.5) as i64 } else { 0u64.wrapping_sub(trunc_unsigned(0.5 - v)) as i64 }
}

/// The client's UTF-8 decoder: whether the character is escaped, and its bytes.
fn escaped(s: &[u8]) -> (bool, usize) {
    let lead = s[0];
    if lead < 0x80 {
        return (lead < 9 || matches!(lead, 11 | 12 | 14..=31), 1);
    }
    let extra = match lead {
        0xFC..=0xFD => 5,
        0xF8..=0xFB => 4,
        0xF0..=0xF7 => 3,
        0xE0..=0xEF => 2,
        0xC0..=0xDF => 1,
        _ => return (true, 1),
    };
    let more = s[1..].iter().take(extra).take_while(|&&b| b & 0xC0 == 0x80).count();
    (std::str::from_utf8(&s[..=more]).is_err(), 1 + more)
}

fn escape_non_printables(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut at = 0;
    while at < s.len() {
        let (escape, len) = escaped(&s[at..]);
        for &b in &s[at..at + len] {
            if escape { out.extend(format!("\\{b:03}").bytes()) } else { out.push(b) }
        }
        at += len;
    }
    out
}

fn double(s: &[u8], what: u8) -> Vec<u8> {
    s.iter().flat_map(|&b| std::iter::repeat_n(b, 1 + usize::from(b == what))).collect()
}

fn escape_patterns(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for (i, &b) in s.iter().enumerate() {
        let special = match b {
            b'^' => i == 0,
            b'$' => i + 1 == s.len(),
            _ => b"%()*+-.?[]".contains(&b),
        };
        if special {
            out.push(b'%');
        }
        out.push(b);
    }
    out
}

fn cut_spaces(s: &[u8], most: u32) -> Vec<u8> {
    let mut run = 0;
    s.iter()
        .copied()
        .filter(|&b| {
            run = if b == b' ' { run + 1 } else { 0 };
            run <= u64::from(most)
        })
        .collect()
}

/// Past the `|<close>` that ends the block at `p`, or the end.
fn skip(s: &[u8], p: usize, close: u8) -> usize {
    (p..s.len()).find(|&i| s[i] == b'|' && s.get(i + 1) == Some(&close)).map_or(s.len(), |i| i + 2)
}

/// `[color, brackets, no newlines, atlases, textures]`.
fn strip_links(s: &[u8], [color, brackets, newlines, atlases, textures]: [bool; 5]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut link = false;
    let mut p = 0;
    while p < s.len() && out.len() < s.len() {
        if s[p] != b'|' {
            if !link || !matches!(s[p], b'[' | b']') {
                out.push(s[p]);
            }
            p += 1;
            continue;
        }
        let mut keep = false;
        match s.get(p + 1).copied().unwrap_or(0) {
            b'A' if !atlases => p = skip(s, p + 1, b'a'),
            b'T' if !textures => p = skip(s, p + 1, b't'),
            b'W' => p = skip(s, p + 1, b'w'),
            b'H' => {
                p = skip(s, p + 1, b'h');
                link = !brackets;
            }
            b'h' => {
                p += 2;
                link = false;
            }
            b'C' | b'c' if !color => {
                p += 2;
                if matches!(s.get(p), Some(b'n' | b'N')) {
                    p = s[p..].iter().position(|&b| b == b':').map_or(p, |i| p + i + 1);
                } else {
                    p = (p + 8).min(s.len());
                }
            }
            b'n' if newlines => p += 2,
            b'r' if !color => p += 2,
            b'|' => {
                out.extend(b"||");
                p += 2;
            }
            _ => keep = true,
        }
        if keep {
            out.push(b'|');
            p += 1;
        }
    }
    out
}

/// Whether a `|T` texture stays. A number is a file ID, kept when it is not negative; any other
/// path stays unless it names a loose file, which here is one under `Interface\AddOns`.
fn keep_texture(path: &[u8]) -> bool {
    let path = String::from_utf8_lossy(path);
    let digits = path.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
    let (negative, digits) = match digits.as_bytes().first() {
        Some(b'-') => (true, &digits[1..]),
        Some(b'+') => (false, &digits[1..]),
        _ => (false, digits),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    if digits[..end].bytes().any(|b| b != b'0') {
        return !negative;
    }
    !path.replace('/', "\\").to_ascii_lowercase().starts_with("interface\\addons\\")
}

fn strip_loose(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut start = 0;
    while let Some(bar) = (start..s.len().saturating_sub(1)).find(|&i| s[i] == b'|') {
        out.extend(&s[start..bar]);
        if s[bar + 1] != b'T' {
            out.push(b'|');
            start = bar + 1;
            continue;
        }
        // With no `|t` after it the client copies the text before the `|T` a second time.
        let Some(close) = (bar + 2..s.len().saturating_sub(1)).find(|&i| &s[i..i + 2] == b"|t") else {
            break;
        };
        let path = s[bar + 2..close].split(|&b| b == b':').next().unwrap_or_default();
        if keep_texture(path) {
            out.extend(&s[bar..close + 2]);
        }
        start = close + 2;
    }
    out.extend(&s[start..]);
    out
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let t = match g.get("C_StringUtil")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    type F = fn(&Args) -> mlua::Result<Vec<u8>>;
    let all: [(&str, F); 11] = [
        ("FloorToNearestString", |a| {
            let v = finite(a, "Usage: local text = C_StringUtil.FloorToNearestString(number)")?;
            Ok(trunc(v).to_string().into())
        }),
        ("RoundToNearestString", |a| {
            let v = finite(a, "Usage: local text = C_StringUtil.RoundToNearestString(number)")?;
            Ok(round(v).to_string().into())
        }),
        ("TruncateWhenZero", |a| {
            let v = finite(a, "Usage: local text = C_StringUtil.TruncateWhenZero(number)")?;
            Ok(if v.abs() >= 1e-6 { trunc(v).to_string().into() } else { Vec::new() })
        }),
        ("EscapeDecimalNonPrintables", |a| {
            let usage = "Usage: local escapedText = C_StringUtil.EscapeDecimalNonPrintables(text)";
            Ok(escape_non_printables(&need(a, 1, usage)?))
        }),
        ("EscapeLuaFormatString", |a| {
            let usage = "Usage: local escapedText = C_StringUtil.EscapeLuaFormatString(text)";
            Ok(double(&text(a, usage)?, b'%'))
        }),
        ("EscapeQuotedCodes", |a| {
            Ok(double(&text(a, "Usage: local escaped = C_StringUtil.EscapeQuotedCodes(text)")?, b'|'))
        }),
        ("EscapeLuaPatterns", |a| {
            let usage = "Usage: local escapedText = C_StringUtil.EscapeLuaPatterns(text)";
            Ok(escape_patterns(&need(a, 1, usage)?))
        }),
        ("RemoveContiguousSpaces", |a| {
            let usage =
                "Usage: local trimmedText = C_StringUtil.RemoveContiguousSpaces(text, maxAllowedSpaces)";
            let s = need(a, 1, usage)?;
            if matches!(a.get(1), None | Some(Value::Nil)) {
                return Err(bad(2, "", usage));
            }
            let most = number(a, 2).filter(|v| (0.0..=4_294_967_295.0).contains(v));
            let most = most.ok_or_else(|| bad(2, "outside of expected range 0 to 4294967295", usage))?;
            Ok(cut_spaces(&s, most as u32))
        }),
        ("WrapString", |a| {
            let usage = "Usage: local text = C_StringUtil.WrapString(infix [, prefix, suffix])";
            let infix = need(a, 1, usage)?;
            let (prefix, suffix) = (view(a, 2, usage)?, view(a, 3, usage)?);
            if infix.is_empty() {
                return Ok(infix);
            }
            Ok([prefix.unwrap_or_default(), infix, suffix.unwrap_or_default()].concat())
        }),
        ("StripHyperlinks", |a| {
            let usage = "Usage: local stripped = C_StringUtil.StripHyperlinks(text, options)";
            let on = |i: usize| !matches!(a.get(i), None | Some(Value::Nil | Value::Boolean(false)));
            Ok(strip_links(&text(a, usage)?, [on(1), on(2), on(3), on(4), on(5)]))
        }),
        ("StripTextureMarkupForLooseFiles", |a| {
            let usage =
                "Usage: local stripped = C_StringUtil.StripTextureMarkupForLooseFiles(text)";
            Ok(strip_loose(&text(a, usage)?))
        }),
    ];
    for (name, f) in all {
        t.set(name, lua.create_function(move |lua, args: Args| lua.create_string(f(&args)?))?)?;
    }
    g.set("C_StringUtil", t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_escapes() {
        assert_eq!((trunc(-1.5), round(-1.5), round(2.5), round(0.4)), (-1, -2, 3, 0));
        assert_eq!(escape_non_printables(b"a\tb\x01\x7f\0"), b"a\tb\\001\x7f\\000");
        assert_eq!(escape_non_printables("é".as_bytes()), "é".as_bytes());
        assert_eq!(escape_non_printables(b"\xc3x"), b"\\195x");
        assert_eq!(escape_patterns(b"^a.b$c$"), b"%^a%.b$c%$");
        assert_eq!(double(b"5%|", b'%'), b"5%%|");
        assert_eq!(cut_spaces(b"a   b c", 1), b"a b c");
    }

    #[test]
    fn stripping() {
        let link = b"|cffffffff|Hitem:1|h[Axe]|h|r and |TInterface\\Icons\\a:12|t|n[x]";
        assert_eq!(strip_links(link, [false; 5]), b"Axe and |n[x]");
        assert_eq!(strip_links(link, [false, true, true, false, false]), b"[Axe] and [x]");
        let two = b"a |TInterface\\AddOns\\X\\y:12|t b |TInterface\\Icons\\z|t |T-5:1|t|T7|t";
        assert_eq!(strip_loose(two), b"a  b |TInterface\\Icons\\z|t |T7|t");
        assert_eq!(strip_loose(b"ab |Tx"), b"ab ab |Tx");
    }
}
