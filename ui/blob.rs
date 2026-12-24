//! Records encoded in a few bytes each and built as Lua tables on request.

use mlua::benilla_lua::heap::Heap;
use mlua::benilla_lua::Value;

const FALSE: u8 = 0;
const TRUE: u8 = 1;
const DOUBLE: u8 = 2;
const STRING: u8 = 3;
const TABLE: u8 = 4;
/// `DECIMAL + n`: a whole number over `10^n`, as a zigzag varint; `n` is at most [`PLACES`].
const DECIMAL: u8 = 5;
pub const PLACES: usize = 4;
const TENS: [f64; PLACES + 1] = [1.0, 10.0, 100.0, 1000.0, 10000.0];

/// A constant other than a table.
#[derive(Clone, Copy, Debug)]
pub enum Scalar {
    Bool(bool),
    Num(f64),
    /// An index into [`Blob::strings`].
    Str(u32),
}

/// The numbers [`Blob::has`] looks for.
pub struct Keys {
    all: Vec<f64>,
    /// Those a [`DECIMAL`] without places can hold, as it holds them.
    whole: Vec<u32>,
}

impl Keys {
    pub fn new(mut all: Vec<f64>) -> Keys {
        all.retain(|k| !k.is_nan());
        // No -0, which equals 0 and sorts before it.
        all.iter_mut().for_each(|k| *k += 0.0);
        all.sort_by(f64::total_cmp);
        all.dedup();
        let mut whole: Vec<u32> = all
            .iter()
            .filter(|k| f64::from(**k as i32) == **k)
            .map(|k| zigzag(*k as i32))
            .collect();
        whole.sort_unstable();
        Keys { all, whole }
    }

    pub fn all(&self) -> &[f64] {
        &self.all
    }
}

/// One data file's records, by the place each starts at.
#[derive(Debug)]
pub struct Blob {
    data: Vec<u8>,
    strings: Vec<Box<[u8]>>,
}

impl Blob {
    pub fn new(mut data: Vec<u8>, strings: Vec<Box<[u8]>>) -> Blob {
        data.shrink_to_fit();
        Blob { data, strings }
    }

    pub fn bytes(&self) -> usize {
        self.data.capacity() + self.strings.iter().map(|s| s.len() + 16).sum::<usize>()
    }

    /// The string `s` as the records name it, if any does.
    pub fn string(&self, s: &[u8]) -> Option<u32> {
        self.strings
            .iter()
            .position(|t| **t == *s)
            .map(|i| i as u32)
    }

    /// Whether the value at `at` is the string `s`.
    pub fn is_string(&self, at: usize, s: &[u8]) -> bool {
        self.data[at] == STRING && {
            let mut at = at + 1;
            &*self.strings[self.varint(&mut at) as usize] == s
        }
    }

    /// The value at `at`, its tables laid out as a constructor in the file would lay them out,
    /// and the bytes it takes here.
    pub fn build(&self, heap: &mut Heap, at: usize) -> (Value, usize) {
        let mut end = at;
        let v = self.value(heap, &mut end);
        (v, end - at)
    }

    fn value(&self, heap: &mut Heap, at: &mut usize) -> Value {
        if self.data[*at] != TABLE {
            return match self.scalar(at) {
                Scalar::Bool(b) => Value::Bool(b),
                Scalar::Num(n) => Value::Num(n),
                Scalar::Str(s) => heap.str_value(&self.strings[s as usize]),
            };
        }
        *at += 1;
        let (nh, na) = (self.varint(at) as usize, self.varint(at) as usize);
        // `OP_NEWTABLE` is told of the listed values alone: 5.0 counts no `[key] =` entry.
        let t = heap.new_table(array_hint(na), 0);
        for _ in 0..nh {
            let k = self.value(heap, at);
            let v = self.value(heap, at);
            // The reader admits no nil or NaN key.
            let _ = heap.table_mut(t).set(k, v);
        }
        for i in 1..=na {
            let v = self.value(heap, at);
            let _ = heap.table_mut(t).set(Value::Num(i as f64), v);
        }
        Value::Table(t)
    }

    /// Whether the record at `at` has a table under the string `field` that holds one of `keys`.
    pub fn has(&self, mut at: usize, field: u32, keys: &Keys) -> bool {
        let at = &mut at;
        if self.data[*at] != TABLE {
            return false;
        }
        *at += 1;
        let (nh, _) = (self.varint(at), self.varint(at));
        let mut found = false;
        for _ in 0..nh {
            let ours = matches!(self.scalar(at), Scalar::Str(s) if s == field);
            if !ours || self.data[*at] != TABLE {
                self.skip(at);
                // A later entry of one name replaces the earlier.
                found &= !ours;
                continue;
            }
            *at += 1;
            let (nh, na) = (self.varint(at), self.varint(at));
            found = keys
                .all
                .iter()
                .any(|k| k.fract() == 0.0 && *k >= 1.0 && *k <= f64::from(na));
            for _ in 0..nh {
                if self.data[*at] == DECIMAL {
                    *at += 1;
                    found |= keys.whole.binary_search(&self.varint(at)).is_ok();
                } else if let Scalar::Num(n) = self.scalar(at) {
                    found |= keys.all.binary_search_by(|k| k.total_cmp(&n)).is_ok();
                }
                self.skip(at);
            }
            for _ in 0..na {
                self.skip(at);
            }
        }
        found
    }

    fn skip(&self, at: &mut usize) {
        let tag = self.data[*at];
        *at += 1;
        match tag {
            FALSE | TRUE => {}
            DOUBLE => *at += 8,
            TABLE => {
                let (nh, na) = (self.varint(at), self.varint(at));
                for _ in 0..u64::from(nh) * 2 + u64::from(na) {
                    self.skip(at);
                }
            }
            _ => {
                while self.data[*at] & 0x80 != 0 {
                    *at += 1;
                }
                *at += 1;
            }
        }
    }

    fn scalar(&self, at: &mut usize) -> Scalar {
        let tag = self.data[*at];
        *at += 1;
        match tag {
            FALSE => Scalar::Bool(false),
            TRUE => Scalar::Bool(true),
            DOUBLE => {
                let b: [u8; 8] = self.data[*at..*at + 8].try_into().expect("eight bytes");
                *at += 8;
                Scalar::Num(f64::from_le_bytes(b))
            }
            STRING => Scalar::Str(self.varint(at)),
            _ => {
                let z = self.varint(at);
                let m = (z >> 1) as i32 ^ -((z & 1) as i32);
                Scalar::Num(f64::from(m) / TENS[usize::from(tag - DECIMAL)])
            }
        }
    }

    fn varint(&self, at: &mut usize) -> u32 {
        let (mut v, mut shift) = (0u32, 0);
        loop {
            let b = self.data[*at];
            *at += 1;
            v |= u32::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return v;
            }
            shift += 7;
        }
    }
}

/// `OP_NEWTABLE`'s array size, which 5.0 passes as a floating point byte (`0x6fd53c`).
fn array_hint(n: usize) -> usize {
    let (mut x, mut m) = (n, 0);
    while x >= 8 {
        x = (x + 1) >> 1;
        m += 1;
    }
    x << m
}

fn zigzag(m: i32) -> u32 {
    ((m << 1) ^ (m >> 31)) as u32
}

pub fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// `m / 10^places`, a decimal as the file writes it: at most nine digits, four of them places.
/// Both are exact in a double, so their quotient is the number nearest the decimal.
pub fn put_decimal(out: &mut Vec<u8>, m: i32, places: usize) {
    out.push(DECIMAL + places as u8);
    put_varint(out, zigzag(m));
}

pub fn put_scalar(out: &mut Vec<u8>, s: Scalar) {
    match s {
        Scalar::Bool(b) => out.push(if b { TRUE } else { FALSE }),
        Scalar::Str(i) => {
            out.push(STRING);
            put_varint(out, i);
        }
        Scalar::Num(n) => {
            out.push(DOUBLE);
            out.extend_from_slice(&n.to_le_bytes());
        }
    }
}

/// A table of `keyed` pairs or of `listed` values, encoded already.
pub fn put_table(out: &mut Vec<u8>, nh: u32, keyed: &[u8], na: u32, listed: &[u8]) {
    out.push(TABLE);
    put_varint(out, nh);
    put_varint(out, na);
    out.extend_from_slice(keyed);
    out.extend_from_slice(listed);
}
