//! A data file read without running it: one assignment, `name["a"]["b"] = { [id] = record, ... }`,
//! whose values are numbers, plain strings, booleans and tables of them. Anything else, a call, a
//! name, an operator, an escape in a string, is refused, and the file runs as a script instead.

use std::collections::HashMap;

use super::blob::{put_decimal, put_scalar, put_table, Blob, Scalar, PLACES};

/// The largest file read, and the deepest table in one.
const MAX_BYTES: usize = 64 << 20;
const MAX_DEPTH: usize = 16;

type R<T> = Result<T, String>;

/// What a data file holds.
pub struct File {
    /// The variable it assigns, a global's name and then the keys from there.
    pub path: Vec<Vec<u8>>,
    /// Each record's id and place in `blob`, in id order.
    pub records: Vec<(i32, u32)>,
    pub blob: Blob,
}

pub fn file(src: &[u8]) -> R<File> {
    if src.len() > MAX_BYTES {
        return Err(format!("{} bytes, more than {MAX_BYTES}", src.len()));
    }
    let mut p = Parser {
        src,
        at: 0,
        strings: Vec::new(),
        known: HashMap::new(),
    };
    let mut path = vec![p.name()?];
    loop {
        p.blank()?;
        match p.peek() {
            Some(b'[') => {
                p.at += 1;
                p.blank()?;
                let key = p.string()?.to_vec();
                p.expect(b']')?;
                path.push(key);
            }
            Some(b'.') => {
                p.at += 1;
                path.push(p.name()?);
            }
            _ => break,
        }
    }
    p.expect(b'=')?;
    p.expect(b'{')?;
    let (mut records, mut data) = (Vec::new(), Vec::new());
    while !p.closes()? {
        p.expect(b'[')?;
        p.blank()?;
        let id = match p.decimal() {
            Some((m, 0)) => f64::from(m),
            Some(_) => return Err(p.error("an id that is no whole number")),
            None => p.number()?,
        };
        let id = mlua::benilla_lua::table::num_to_int(id)
            .ok_or_else(|| p.error("an id that is no whole number"))?;
        p.expect(b']')?;
        p.expect(b'=')?;
        records.push((
            id,
            u32::try_from(data.len()).map_err(|_| p.error("too much data"))?,
        ));
        p.value(&mut data, 0)?;
        p.separator()?;
    }
    p.blank()?;
    if p.peek() == Some(b';') {
        p.at += 1;
        p.blank()?;
    }
    if p.at != src.len() {
        return Err(p.error("more than one assignment"));
    }
    // Of two records with one id the later stands, as in a constructor.
    records.reverse();
    records.sort_by_key(|&(id, _)| id);
    records.dedup_by_key(|&mut (id, _)| id);
    Ok(File {
        path,
        records,
        blob: Blob::new(data, p.strings),
    })
}

struct Parser<'a> {
    src: &'a [u8],
    at: usize,
    strings: Vec<Box<[u8]>>,
    known: HashMap<&'a [u8], u32>,
}

impl<'a> Parser<'a> {
    fn error(&self, what: &str) -> String {
        let line = 1 + self.src[..self.at.min(self.src.len())]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        format!("line {line}: {what}")
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.at).copied()
    }

    /// Past blanks and line comments.
    fn blank(&mut self) -> R<()> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.at += 1,
                Some(b'-') if self.src[self.at..].starts_with(b"--") => {
                    if self.src[self.at..].starts_with(b"--[[") {
                        return Err(self.error("a block comment"));
                    }
                    while !matches!(self.peek(), None | Some(b'\n' | b'\r')) {
                        self.at += 1;
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn expect(&mut self, c: u8) -> R<()> {
        self.blank()?;
        if self.peek() != Some(c) {
            return Err(self.error(&format!("no `{}`", c as char)));
        }
        self.at += 1;
        Ok(())
    }

    /// Past the table's `}`, if that is next.
    fn closes(&mut self) -> R<bool> {
        self.blank()?;
        let ends = self.peek() == Some(b'}');
        self.at += usize::from(ends);
        Ok(ends)
    }

    /// Past the `,` or `;` an entry needs unless it is the last.
    fn separator(&mut self) -> R<()> {
        self.blank()?;
        match self.peek() {
            Some(b',' | b';') => {
                self.at += 1;
                Ok(())
            }
            Some(b'}') => Ok(()),
            _ => Err(self.error("not a constant")),
        }
    }

    fn name(&mut self) -> R<Vec<u8>> {
        self.blank()?;
        let word = self.word();
        if word.is_empty() || word[0].is_ascii_digit() {
            return Err(self.error("no name"));
        }
        Ok(word.to_vec())
    }

    fn word(&mut self) -> &'a [u8] {
        let from = self.at;
        while matches!(self.peek(), Some(b) if b.is_ascii_alphanumeric() || b == b'_') {
            self.at += 1;
        }
        &self.src[from..self.at]
    }

    fn string(&mut self) -> R<&'a [u8]> {
        let quote = self.peek();
        if !matches!(quote, Some(b'"' | b'\'')) {
            return Err(self.error("no string"));
        }
        self.at += 1;
        let from = self.at;
        loop {
            match self.peek() {
                q if q == quote => break,
                None | Some(b'\\' | b'\n' | b'\r' | 0) => {
                    return Err(self.error("a string that is not plain"))
                }
                _ => self.at += 1,
            }
        }
        self.at += 1;
        Ok(&self.src[from..self.at - 1])
    }

    /// Past a decimal of at most nine digits, four of them places: its digits and its places.
    /// `None`, and nothing passed, for any other number.
    fn decimal(&mut self) -> Option<(i32, usize)> {
        let rest = &self.src[self.at..];
        let minus = rest.first() == Some(&b'-');
        let (mut m, mut digits, mut point) = (0i32, 0, None);
        let mut i = usize::from(minus);
        loop {
            match rest.get(i) {
                Some(c @ b'0'..=b'9') if digits < 9 => {
                    m = m * 10 + i32::from(c - b'0');
                    digits += 1;
                }
                Some(b'.') if point.is_none() => point = Some(digits),
                Some(b' ' | b',' | b';' | b'}' | b']' | b'\t' | b'\r' | b'\n') => break,
                _ => return None,
            }
            i += 1;
        }
        let places = digits - point.unwrap_or(digits);
        if digits == 0 || places > PLACES || (minus && m == 0) {
            return None;
        }
        self.at += i;
        Some((if minus { -m } else { m }, places))
    }

    /// A decimal numeral, read as the client's Lua reads it (`strtod`, `0x741e39`).
    fn number(&mut self) -> R<f64> {
        let minus = self.peek() == Some(b'-');
        self.at += usize::from(minus);
        if minus {
            self.blank()?;
        }
        let from = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9' | b'.')) {
            self.at += 1;
        }
        if self.at > from && matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            self.at += usize::from(matches!(self.peek(), Some(b'+' | b'-')));
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
        }
        let text = &self.src[from..self.at];
        let read = mlua::benilla_lua::strtod::strtod(text);
        let more = matches!(self.peek(), Some(b) if b.is_ascii_alphanumeric() || b == b'_');
        if text.is_empty() || read.end != text.len() || read.erange || more {
            return Err(self.error("not a constant"));
        }
        // 0 and -0 are one constant in Lua, the first the file has.
        if minus && read.value == 0.0 {
            return Err(self.error("a negative zero"));
        }
        Ok(if minus { -read.value } else { read.value })
    }

    fn scalar(&mut self) -> R<Scalar> {
        match self.peek() {
            Some(b'"' | b'\'') => {
                let s = self.string()?;
                let next = self.strings.len() as u32;
                let i = *self.known.entry(s).or_insert(next);
                if i == next {
                    self.strings.push(s.into());
                }
                Ok(Scalar::Str(i))
            }
            Some(b't' | b'f') => match self.word() {
                b"true" => Ok(Scalar::Bool(true)),
                b"false" => Ok(Scalar::Bool(false)),
                _ => Err(self.error("not a constant")),
            },
            _ => self.number().map(Scalar::Num),
        }
    }

    fn put(&mut self, out: &mut Vec<u8>) -> R<()> {
        match self.decimal() {
            Some((m, places)) => put_decimal(out, m, places),
            None => {
                let s = self.scalar()?;
                put_scalar(out, s);
            }
        }
        Ok(())
    }

    fn value(&mut self, out: &mut Vec<u8>, depth: usize) -> R<()> {
        self.blank()?;
        if self.peek() != Some(b'{') {
            return self.put(out);
        }
        if depth >= MAX_DEPTH {
            return Err(self.error("tables nested too deep"));
        }
        self.at += 1;
        let (mut nh, mut keyed, mut na, mut listed) = (0, Vec::new(), 0, Vec::new());
        while !self.closes()? {
            if self.peek() == Some(b'[') {
                self.at += 1;
                self.blank()?;
                self.put(&mut keyed)?;
                self.expect(b']')?;
                self.expect(b'=')?;
                self.value(&mut keyed, depth + 1)?;
                nh += 1;
            } else {
                self.value(&mut listed, depth + 1)?;
                na += 1;
            }
            self.separator()?;
        }
        // A constructor stores listed values 32 at a time, between the keyed ones around them.
        if nh > 0 && na > 0 {
            return Err(self.error("keyed and listed values in one table"));
        }
        put_table(out, nh, &keyed, na, &listed);
        Ok(())
    }
}
