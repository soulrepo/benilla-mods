//! `C_EncodingUtil`, as ClassicAPI documents it (encoding/*.cpp): Base64 (both alphabets, lenient
//! decode), deflate / zlib / gzip compression, CBOR and JSON for Lua values. pfUI's profile
//! share strings are `EncodeBase64(CompressString(SerializeCBOR(config)))`.

use mlua::{Lua, MultiValue, Table, Value};

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const MAX_DEPTH: usize = 100;

fn bytes_of(v: &Value) -> mlua::Result<Vec<u8>> {
    match v {
        Value::String(s) => Ok(s.as_bytes().to_vec()),
        Value::Integer(i) => Ok(i.to_string().into_bytes()),
        Value::Number(n) => Ok(n.to_string().into_bytes()),
        _ => Err(mlua::Error::runtime("bad argument #1: string expected")),
    }
}

fn int_arg(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Integer(i)) => *i,
        Some(Value::Number(n)) => *n as i64,
        _ => 0,
    }
}

fn encode64(src: &[u8], url: bool) -> String {
    let a = if url { URL } else { STD };
    let mut out = String::with_capacity(src.len().div_ceil(3) * 4);
    for c in src.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        out.push(a[(n >> 18) as usize & 63] as char);
        out.push(a[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { a[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { a[n as usize & 63] as char } else { '=' });
    }
    out
}

fn decode64(src: &[u8]) -> Vec<u8> {
    if matches!(src.first(), None | Some(0) | Some(b'\n')) {
        return Vec::new();
    }
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let (mut out, mut acc, mut n) = (Vec::new(), 0u32, 0);
    for &c in src {
        if c == b'=' {
            if n == 2 {
                out.push((acc >> 4) as u8);
            } else if n == 3 {
                out.push((acc >> 10) as u8);
                out.push((acc >> 2) as u8);
            }
            return out;
        }
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        n += 1;
        if n == 4 {
            out.extend_from_slice(&[(acc >> 16) as u8, (acc >> 8) as u8, acc as u8]);
            acc = 0;
            n = 0;
        }
    }
    out
}

fn compress(src: &[u8], method: i64, level: i64) -> Vec<u8> {
    let lvl: u8 = match level {
        1 => 1,
        2 => 9,
        _ => 6,
    };
    match method {
        1 => miniz_oxide::deflate::compress_to_vec_zlib(src, lvl),
        2 => {
            let body = miniz_oxide::deflate::compress_to_vec(src, lvl);
            let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(src).to_le_bytes());
            out.extend_from_slice(&(src.len() as u32).to_le_bytes());
            out
        }
        _ => miniz_oxide::deflate::compress_to_vec(src, lvl),
    }
}

fn decompress(src: &[u8], method: i64) -> Option<Vec<u8>> {
    match method {
        1 => miniz_oxide::inflate::decompress_to_vec_zlib(src).ok(),
        2 => {
            if src.len() < 18 || src[0] != 0x1f || src[1] != 0x8b {
                return None;
            }
            let flags = src[3];
            let mut i = 10;
            if flags & 4 != 0 {
                let x = usize::from(src[i]) | usize::from(src[i + 1]) << 8;
                i += 2 + x;
            }
            for bit in [8u8, 16] {
                if flags & bit != 0 {
                    while i < src.len() && src[i] != 0 {
                        i += 1;
                    }
                    i += 1;
                }
            }
            if flags & 2 != 0 {
                i += 2;
            }
            miniz_oxide::inflate::decompress_to_vec(src.get(i..src.len().saturating_sub(8))?).ok()
        }
        _ => miniz_oxide::inflate::decompress_to_vec(src).ok(),
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A table as an array (`Some(len)`) when every key is a whole number 1..2^31-1 and the largest is
/// at most `limit(count)`; `json` asks for exactly 1..n.
fn array_len(t: &Table, json: bool) -> mlua::Result<Option<usize>> {
    let (mut count, mut max) = (0usize, 0i64);
    for pair in t.clone().pairs::<Value, Value>() {
        let (k, _) = pair?;
        let i = match k {
            Value::Integer(i) => i,
            Value::Number(n) if n.fract() == 0.0 => n as i64,
            _ => return Ok(None),
        };
        if i < 1 || i > i64::from(i32::MAX) {
            return Ok(None);
        }
        count += 1;
        max = max.max(i);
    }
    let max = max as usize;
    let ok = if json { max == count } else { max <= 2 * count };
    Ok(ok.then_some(max))
}

fn num_of(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        _ => None,
    }
}

// ── CBOR ─────────────────────────────────────────────────────────────────────────────────────

fn cbor_head(out: &mut Vec<u8>, major: u8, v: u64) {
    let m = major << 5;
    if v < 24 {
        out.push(m | v as u8);
    } else if v <= 0xff {
        out.extend_from_slice(&[m | 24, v as u8]);
    } else if v <= 0xffff {
        out.push(m | 25);
        out.extend_from_slice(&(v as u16).to_be_bytes());
    } else if v <= 0xffff_ffff {
        out.push(m | 26);
        out.extend_from_slice(&(v as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&v.to_be_bytes());
    }
}

fn cbor_number(out: &mut Vec<u8>, n: f64) {
    if n == 0.0 || n.is_subnormal() {
        out.push(0);
    } else if n.fract() == 0.0 && n.abs() < 9.2e18 {
        let i = n as i64;
        if i >= 0 {
            cbor_head(out, 0, i as u64);
        } else {
            cbor_head(out, 1, (-1 - i) as u64);
        }
    } else if n.is_nan() {
        out.extend_from_slice(&[0xf9, 0x7e, 0x00]);
    } else if n.is_infinite() {
        out.extend_from_slice(if n > 0.0 { &[0xf9, 0x7c, 0x00] } else { &[0xf9, 0xfc, 0x00] });
    } else if f64::from(n as f32) == n {
        out.push(0xfa);
        out.extend_from_slice(&(n as f32).to_be_bytes());
    } else {
        out.push(0xfb);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

fn cbor_write(out: &mut Vec<u8>, v: &Value, depth: usize, path: &mut Vec<usize>) -> mlua::Result<()> {
    match v {
        Value::Nil => out.push(0xf6),
        Value::Boolean(b) => out.push(if *b { 0xf5 } else { 0xf4 }),
        Value::Integer(_) | Value::Number(_) => cbor_number(out, num_of(v).unwrap_or(0.0)),
        Value::String(s) => {
            let b = s.as_bytes();
            cbor_head(out, 2, b.len() as u64);
            out.extend_from_slice(&b);
        }
        Value::Table(t) => {
            let id = t.to_pointer() as usize;
            if depth >= MAX_DEPTH || path.contains(&id) {
                return Err(mlua::Error::runtime("serialization error: table nested too deep or cyclic"));
            }
            path.push(id);
            if let Some(n) = array_len(t, false)? {
                cbor_head(out, 4, n as u64);
                for i in 1..=n {
                    cbor_write(out, &t.raw_get::<Value>(i)?, depth + 1, path)?;
                }
            } else {
                let pairs: Vec<(Value, Value)> = t.clone().pairs::<Value, Value>().collect::<mlua::Result<_>>()?;
                cbor_head(out, 5, pairs.len() as u64);
                for (k, val) in pairs {
                    cbor_write(out, &k, depth + 1, path)?;
                    cbor_write(out, &val, depth + 1, path)?;
                }
            }
            path.pop();
        }
        _ => return Err(mlua::Error::runtime("serialization error: cannot serialize a function or userdata")),
    }
    Ok(())
}

fn half_to_f64(h: u16) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = (h >> 10) & 0x1f;
    let mant = f64::from(h & 0x3ff);
    sign * match exp {
        0 => mant * 2f64.powi(-24),
        31 => {
            if mant == 0.0 {
                f64::INFINITY
            } else {
                f64::NAN
            }
        }
        e => (1.0 + mant / 1024.0) * 2f64.powi(i32::from(e) - 15),
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> mlua::Result<u8> {
        let v = *self.b.get(self.i).ok_or_else(|| mlua::Error::runtime("unexpected end of CBOR data"))?;
        self.i += 1;
        Ok(v)
    }
    fn take(&mut self, n: usize) -> mlua::Result<&[u8]> {
        let s = self.b.get(self.i..self.i + n).ok_or_else(|| mlua::Error::runtime("unexpected end of CBOR data"))?;
        self.i += n;
        Ok(s)
    }
    fn arg(&mut self, info: u8) -> mlua::Result<u64> {
        Ok(match info {
            0..=23 => u64::from(info),
            24 => u64::from(self.byte()?),
            25 => u64::from(u16::from_be_bytes(self.take(2)?.try_into().unwrap())),
            26 => u64::from(u32::from_be_bytes(self.take(4)?.try_into().unwrap())),
            27 => u64::from_be_bytes(self.take(8)?.try_into().unwrap()),
            28..=30 => 0,
            _ => return Err(mlua::Error::runtime("indefinite lengths are not supported")),
        })
    }
    fn value(&mut self, lua: &Lua, depth: usize) -> mlua::Result<Value> {
        if depth > MAX_DEPTH {
            return Err(mlua::Error::runtime("CBOR nested too deep"));
        }
        let first = self.byte()?;
        let (major, info) = (first >> 5, first & 31);
        Ok(match major {
            0 => Value::Number(self.arg(info)? as i64 as f64),
            1 => Value::Number((-1 - self.arg(info)? as i64) as f64),
            2 | 3 => {
                let n = self.arg(info)? as usize;
                Value::String(lua.create_string(self.take(n)?)?)
            }
            4 => {
                let n = self.arg(info)? as usize;
                let t = lua.create_table()?;
                for i in 1..=n {
                    let v = self.value(lua, depth + 1)?;
                    t.raw_set(i, v)?;
                }
                Value::Table(t)
            }
            5 => {
                let n = self.arg(info)? as usize;
                let t = lua.create_table()?;
                for _ in 0..n {
                    let k = self.value(lua, depth + 1)?;
                    let v = self.value(lua, depth + 1)?;
                    if !k.is_nil() {
                        t.raw_set(k, v)?;
                    }
                }
                Value::Table(t)
            }
            7 => match info {
                20 => Value::Boolean(false),
                21 => Value::Boolean(true),
                22 | 23 => Value::Nil,
                25 => Value::Number(half_to_f64(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))),
                26 => Value::Number(f64::from(f32::from_be_bytes(self.take(4)?.try_into().unwrap()))),
                27 => Value::Number(f64::from_be_bytes(self.take(8)?.try_into().unwrap())),
                _ => return Err(mlua::Error::runtime("unsupported CBOR simple value")),
            },
            _ => return Err(mlua::Error::runtime("CBOR tags are not supported")),
        })
    }
}

// ── JSON ─────────────────────────────────────────────────────────────────────────────────────

fn json_string(out: &mut String, b: &[u8]) {
    out.push('"');
    for &c in b {
        match c {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            0x0c => out.push_str("\\f"),
            b'\r' => out.push_str("\\r"),
            c if c < 0x20 => out.push_str(&format!("\\u{c:04X}")),
            c => out.push(c as char),
        }
    }
    out.push('"');
}

fn json_write(out: &mut String, v: &Value, depth: usize, path: &mut Vec<usize>) -> mlua::Result<()> {
    match v {
        Value::Nil => out.push_str("null"),
        Value::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Integer(_) | Value::Number(_) => {
            let n = num_of(v).unwrap_or(0.0);
            if !n.is_finite() {
                return Err(mlua::Error::runtime("serialization error: number is not finite"));
            }
            if n == 0.0 || n.is_subnormal() {
                out.push('0');
            } else if n.fract() == 0.0 && n.abs() < 9.2e18 {
                out.push_str(&(n as i64).to_string());
            } else {
                out.push_str(&format!("{n}"));
            }
        }
        Value::String(s) => json_string(out, &s.as_bytes()),
        Value::Table(t) => {
            let id = t.to_pointer() as usize;
            if depth >= MAX_DEPTH || path.contains(&id) {
                return Err(mlua::Error::runtime("serialization error: table nested too deep or cyclic"));
            }
            path.push(id);
            if let Some(n) = array_len(t, true)? {
                out.push('[');
                for i in 1..=n {
                    if i > 1 {
                        out.push(',');
                    }
                    json_write(out, &t.raw_get::<Value>(i)?, depth + 1, path)?;
                }
                out.push(']');
            } else {
                out.push('{');
                let mut first = true;
                for pair in t.clone().pairs::<Value, Value>() {
                    let (k, val) = pair?;
                    let Value::String(ks) = &k else {
                        return Err(mlua::Error::runtime("serialization error: object key is not a string"));
                    };
                    if !first {
                        out.push(',');
                    }
                    first = false;
                    json_string(out, &ks.as_bytes());
                    out.push(':');
                    json_write(out, &val, depth + 1, path)?;
                }
                out.push('}');
            }
            path.pop();
        }
        _ => return Err(mlua::Error::runtime("serialization error: cannot serialize a function or userdata")),
    }
    Ok(())
}

struct Json<'a> {
    b: &'a [u8],
    i: usize,
}

impl Json<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn string(&mut self) -> Option<Vec<u8>> {
        self.i += 1; // the opening quote
        let mut out = Vec::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            self.i += 4;
                            let cp = u32::from_str_radix(hex, 16).ok()?;
                            let ch = char::from_u32(cp).unwrap_or('?');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
        None
    }
    /// One value; `None` on a parse error (the caller keeps what it read).
    fn value(&mut self, lua: &Lua, depth: usize) -> mlua::Result<Option<Value>> {
        self.ws();
        let Some(c) = self.peek() else { return Ok(None) };
        if depth > MAX_DEPTH {
            return Ok(None);
        }
        Ok(Some(match c {
            b'{' => {
                self.i += 1;
                let t = lua.create_table()?;
                loop {
                    self.ws();
                    match self.peek() {
                        Some(b'}') => {
                            self.i += 1;
                            break;
                        }
                        Some(b',') => {
                            self.i += 1;
                            continue;
                        }
                        Some(b'"') => {
                            let Some(k) = self.string() else { break };
                            self.ws();
                            if self.peek() != Some(b':') {
                                break;
                            }
                            self.i += 1;
                            let Some(v) = self.value(lua, depth + 1)? else { break };
                            t.raw_set(lua.create_string(&k)?, v)?;
                        }
                        _ => break,
                    }
                }
                Value::Table(t)
            }
            b'[' => {
                self.i += 1;
                let t = lua.create_table()?;
                let mut n = 0;
                loop {
                    self.ws();
                    match self.peek() {
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        Some(b',') => {
                            self.i += 1;
                            continue;
                        }
                        Some(_) => {
                            let Some(v) = self.value(lua, depth + 1)? else { break };
                            n += 1;
                            t.raw_set(n, v)?;
                        }
                        None => break,
                    }
                }
                Value::Table(t)
            }
            b'"' => match self.string() {
                Some(s) => Value::String(lua.create_string(&s)?),
                None => return Ok(None),
            },
            b't' if self.b[self.i..].starts_with(b"true") => {
                self.i += 4;
                Value::Boolean(true)
            }
            b'f' if self.b[self.i..].starts_with(b"false") => {
                self.i += 5;
                Value::Boolean(false)
            }
            b'n' if self.b[self.i..].starts_with(b"null") => {
                self.i += 4;
                Value::Nil
            }
            _ => {
                let start = self.i;
                while self.i < self.b.len()
                    && matches!(self.b[self.i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    self.i += 1;
                }
                let s = std::str::from_utf8(&self.b[start..self.i]).ok();
                match s.and_then(|s| s.parse::<f64>().ok()) {
                    Some(n) => Value::Number(n),
                    None => return Ok(None),
                }
            }
        }))
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let ns: Table = match lua.globals().get::<Value>("C_EncodingUtil")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    ns.set(
        "EncodeBase64",
        lua.create_function(|lua, (src, variant): (Value, Option<Value>)| {
            lua.create_string(encode64(&bytes_of(&src)?, int_arg(variant.as_ref()) == 1))
        })?,
    )?;
    ns.set(
        "DecodeBase64",
        lua.create_function(|lua, (src, _variant): (Value, Option<Value>)| {
            lua.create_string(decode64(&bytes_of(&src)?))
        })?,
    )?;
    ns.set(
        "CompressString",
        lua.create_function(|lua, (src, method, level): (Value, Option<Value>, Option<Value>)| {
            lua.create_string(compress(&bytes_of(&src)?, int_arg(method.as_ref()), int_arg(level.as_ref())))
        })?,
    )?;
    ns.set(
        "DecompressString",
        lua.create_function(|lua, (src, method): (Value, Option<Value>)| {
            match decompress(&bytes_of(&src)?, int_arg(method.as_ref())) {
                Some(out) => Ok(Value::String(lua.create_string(out)?)),
                None => Err(mlua::Error::runtime("decompression failed")),
            }
        })?,
    )?;
    ns.set(
        "SerializeCBOR",
        lua.create_function(|lua, (v, _opts): (Value, Option<Value>)| {
            let mut out = Vec::new();
            cbor_write(&mut out, &v, 0, &mut Vec::new())?;
            lua.create_string(out)
        })?,
    )?;
    ns.set(
        "DeserializeCBOR",
        lua.create_function(|lua, src: Value| {
            let b = bytes_of(&src)?;
            let mut r = Reader { b: &b, i: 0 };
            let mut out = Vec::new();
            while r.i < b.len() && out.len() < 100 {
                out.push(r.value(lua, 0)?);
            }
            Ok(MultiValue::from_vec(out))
        })?,
    )?;
    ns.set(
        "SerializeJSON",
        lua.create_function(|lua, (v, _opts): (Value, Option<Value>)| {
            let mut out = String::new();
            json_write(&mut out, &v, 0, &mut Vec::new())?;
            lua.create_string(out)
        })?,
    )?;
    ns.set(
        "DeserializeJSON",
        lua.create_function(|lua, src: Value| {
            let b = bytes_of(&src)?;
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            let mut p = Json { b: &b[..end], i: 0 };
            match p.value(lua, 0)? {
                Some(v) => Ok(v),
                None => Err(mlua::Error::runtime("attempted to deserialize an unknown json value")),
            }
        })?,
    )?;
    lua.globals().set("C_EncodingUtil", ns)?;
    Ok(())
}
