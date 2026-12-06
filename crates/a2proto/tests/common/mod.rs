//! Builds message bodies field by field, mirroring docs/PROTOCOL.md notation.
#![allow(dead_code)]

use a2proto::varint;

#[derive(Default)]
pub struct Body {
    buf: Vec<u8>,
    bool_at: usize,
    bool_bit: u8,
}

impl Body {
    pub fn new() -> Self {
        Self {
            bool_bit: 8,
            ..Self::default()
        }
    }
    pub fn u8(mut self, v: u8) -> Self {
        self.buf.push(v);
        self
    }
    pub fn u16(mut self, v: u16) -> Self {
        self.buf.extend(v.to_le_bytes());
        self
    }
    pub fn u32(mut self, v: u32) -> Self {
        self.buf.extend(v.to_le_bytes());
        self
    }
    pub fn i32(mut self, v: i32) -> Self {
        self.buf.extend(v.to_le_bytes());
        self
    }
    pub fn i64(mut self, v: i64) -> Self {
        self.buf.extend(v.to_le_bytes());
        self
    }
    pub fn var(mut self, v: u64) -> Self {
        varint::write(&mut self.buf, v);
        self
    }
    /// Packed bools: start a new byte when the current one is full.
    pub fn bools(mut self, bits: &[bool]) -> Self {
        for &b in bits {
            if self.bool_bit == 8 {
                self.buf.push(0);
                self.bool_at = self.buf.len() - 1;
                self.bool_bit = 0;
            }
            if b {
                self.buf[self.bool_at] |= 1 << self.bool_bit;
            }
            self.bool_bit += 1;
        }
        self
    }
    pub fn string(self, s: &[u8]) -> Self {
        let mut me = self.var(s.len() as u64);
        me.buf.extend_from_slice(s);
        me
    }
    pub fn raw(mut self, bytes: &[u8]) -> Self {
        self.buf.extend_from_slice(bytes);
        self
    }
    pub fn build(self) -> Vec<u8> {
        self.buf
    }
}

/// `0x0438` body with the common fields; `extra` writes the mask-dependent middle part.
pub fn damage_body(
    target: u64,
    mask: u16,
    source: u64,
    hit_type: u8,
    mid: impl FnOnce(Body) -> Body,
    amount: Option<u64>,
    tail: impl FnOnce(Body) -> Body,
) -> Vec<u8> {
    let b = Body::new()
        .var(target)
        .u16(mask)
        .var(source)
        .u32(10_010_000)
        .u8(1);
    let b = if mask & 1 != 0 { b.u32(0) } else { b };
    let b = mid(b.u8(hit_type)).u32(5001).u32(42).var(0);
    let b = match amount {
        Some(a) => b.var(a),
        None => b,
    };
    tail(b).build()
}
