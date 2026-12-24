//! One data file's records, each encoded in a few bytes and built as a Lua table on request.

use mlua::benilla_lua::heap::Heap;
use mlua::benilla_lua::Value;

const FALSE: u8 = 0;
const TRUE: u8 = 1;
const DOUBLE: u8 = 2;
const STRING: u8 = 3;
const TABLE: u8 = 4;
/// `DECIMAL + n`: a whole number over `10^n`, as a zigzag varint.
const DECIMAL: u8 = 5;
const TENS: [f64; 5] = [1.0, 10.0, 100.0, 1000.0, 10000.0];

/// A constant other than a table.
#[derive(Clone, Copy, Debug)]
pub enum Scalar {
    Bool(bool),
    Num(f64),
    /// An index into [`Blob::strings`].
    Str(u32),
}

/// The records by id, in id order.
#[derive(Debug, Default)]
pub struct Blob {
    index: Vec<(i32, u32)>,
    data: Vec<u8>,
    strings: Vec<Box<[u8]>>,
}

impl Blob {
    /// `records` in file order: of two with one id the later stands, as in a constructor.
    pub fn new(mut records: Vec<(i32, u32)>, mut data: Vec<u8>, strings: Vec<Box<[u8]>>) -> Blob {
        records.sort_by_key(|&(id, _)| id);
        let mut index: Vec<(i32, u32)> = Vec::with_capacity(records.len());
        for r in records {
            match index.last_mut() {
                Some(last) if last.0 == r.0 => *last = r,
                _ => index.push(r),
            }
        }
        index.shrink_to_fit();
        data.shrink_to_fit();
        Blob {
            index,
            data,
            strings,
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.index.iter().map(|&(id, _)| id)
    }

    pub fn bytes(&self) -> usize {
        self.index.capacity() * 8
            + self.data.capacity()
            + self.strings.iter().map(|s| s.len() + 16).sum::<usize>()
    }

    pub fn find(&self, id: i32) -> Option<usize> {
        let i = self.index.binary_search_by_key(&id, |&(id, _)| id).ok()?;
        Some(self.index[i].1 as usize)
    }

    /// Whether the value at `at` is the string `s`.
    pub fn is_string(&self, at: usize, s: &[u8]) -> bool {
        self.data[at] == STRING && {
            let mut at = at + 1;
            &*self.strings[self.varint(&mut at) as usize] == s
        }
    }

    /// The value at `at`, its tables laid out as a constructor in the file would lay them out.
    pub fn build(&self, heap: &mut Heap, mut at: usize) -> Value {
        self.value(heap, &mut at)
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

    /// Whether the record at `at` has a table under `field` that holds `key`.
    pub fn has(&self, mut at: usize, field: &[u8], key: f64) -> bool {
        let at = &mut at;
        if self.data[*at] != TABLE {
            return false;
        }
        *at += 1;
        let (nh, na) = (self.varint(at), self.varint(at));
        let _ = na;
        let mut found = false;
        for _ in 0..nh {
            let ours =
                matches!(self.scalar(at), Scalar::Str(s) if &*self.strings[s as usize] == field);
            if !ours || self.data[*at] != TABLE {
                self.skip(at);
                // A later entry of one name replaces the earlier.
                found &= !ours;
                continue;
            }
            *at += 1;
            let (nh, na) = (self.varint(at), self.varint(at));
            found = key.fract() == 0.0 && key >= 1.0 && key <= f64::from(na);
            for _ in 0..nh {
                found |= matches!(self.scalar(at), Scalar::Num(n) if n == key);
                self.skip(at);
            }
            for _ in 0..na {
                self.skip(at);
            }
        }
        found
    }

    fn skip(&self, at: &mut usize) {
        if self.data[*at] != TABLE {
            self.scalar(at);
            return;
        }
        *at += 1;
        let (nh, na) = (self.varint(at), self.varint(at));
        for _ in 0..u64::from(nh) * 2 + u64::from(na) {
            self.skip(at);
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

pub fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn put_scalar(out: &mut Vec<u8>, s: Scalar) {
    match s {
        Scalar::Bool(b) => out.push(if b { TRUE } else { FALSE }),
        Scalar::Str(i) => {
            out.push(STRING);
            put_varint(out, i);
        }
        Scalar::Num(n) => {
            for (i, ten) in TENS.iter().enumerate() {
                let m = (n * ten).round();
                if m.abs() < f64::from(1 << 30)
                    && (f64::from(m as i32) / ten).to_bits() == n.to_bits()
                {
                    out.push(DECIMAL + i as u8);
                    let m = m as i32;
                    return put_varint(out, ((m << 1) ^ (m >> 31)) as u32);
                }
            }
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
