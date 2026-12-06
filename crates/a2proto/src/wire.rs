//! Field reader for message bodies: little-endian fixed-width integers, varints,
//! length-prefixed strings and packed bools (see docs/PROTOCOL.md, "Notation").

use crate::varint;

/// Reads fields front to back. Any failure is sticky: later reads return zero values and
/// [`Reader::finish`] returns `None`, so decoders can read a whole layout and check once.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    failed: bool,
    bool_byte: u8,
    bool_bit: u8,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            failed: false,
            bool_byte: 0,
            bool_bit: 8,
        }
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    /// `Some(())` if nothing failed and every byte was consumed.
    pub fn finish(&self) -> Option<()> {
        (!self.failed && self.pos == self.data.len()).then_some(())
    }

    fn fail(&mut self) {
        self.failed = true;
    }

    fn take(&mut self, n: usize) -> &'a [u8] {
        if self.failed || n > self.remaining() {
            self.fail();
            return &[];
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        s
    }

    fn fixed<const N: usize>(&mut self) -> [u8; N] {
        self.take(N).try_into().unwrap_or([0; N])
    }

    pub fn skip(&mut self, n: usize) {
        self.take(n);
    }

    pub fn u8(&mut self) -> u8 {
        self.fixed::<1>()[0]
    }

    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.fixed())
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.fixed())
    }

    pub fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.fixed())
    }

    pub fn i64(&mut self) -> i64 {
        i64::from_le_bytes(self.fixed())
    }

    fn var(&mut self, bits: u32) -> u64 {
        if self.failed {
            return 0;
        }
        match varint::read(&self.data[self.pos..], bits) {
            Some((v, n)) => {
                self.pos += n;
                v
            }
            None => {
                self.fail();
                0
            }
        }
    }

    pub fn v32(&mut self) -> u32 {
        self.var(32) as u32
    }

    /// 64-bit varint that must fit in an `i64`.
    pub fn v64(&mut self) -> u64 {
        let v = self.var(64);
        if v > i64::MAX as u64 {
            self.fail();
            return 0;
        }
        v
    }

    /// Entity id: a 32-bit varint that must fit in an `i32`.
    pub fn id(&mut self) -> u32 {
        let v = self.v32();
        if v > i32::MAX as u32 {
            self.fail();
            return 0;
        }
        v
    }

    /// Element count, rejected if `count * min_bytes` can't fit in what's left.
    pub fn count(&mut self, min_bytes: usize) -> usize {
        let n = self.v32() as usize;
        if n > self.remaining() / min_bytes.max(1) {
            self.fail();
            return 0;
        }
        n
    }

    /// Packed bool: reads a fresh byte when the previous one is used up, otherwise the
    /// next bit of the last bool byte, even if other fields were read in between.
    pub fn bool(&mut self) -> bool {
        if self.bool_bit == 8 {
            self.bool_byte = self.u8();
            self.bool_bit = 0;
        }
        let set = self.bool_byte & (1 << self.bool_bit) != 0;
        self.bool_bit += 1;
        set
    }

    /// Varint length + bytes; a trailing NUL is dropped.
    pub fn string_bytes(&mut self) -> &'a [u8] {
        let n = self.count(1);
        let s = self.take(n);
        s.strip_suffix(&[0]).unwrap_or(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_and_varints() {
        let data = [0x34, 0x12, 0xAC, 0x02, 0x78, 0x56, 0x34, 0x12, 0x07];
        let mut r = Reader::new(&data);
        assert_eq!(r.u16(), 0x1234);
        assert_eq!(r.v32(), 300);
        assert_eq!(r.u32(), 0x1234_5678);
        assert_eq!(r.u8(), 7);
        assert_eq!(r.finish(), Some(()));
    }

    #[test]
    fn failure_is_sticky_and_leftovers_fail() {
        let mut r = Reader::new(&[1, 2, 3]);
        r.u32();
        assert_eq!(r.u8(), 0);
        assert_eq!(r.finish(), None);
        let mut r = Reader::new(&[1, 2]);
        r.u8();
        assert_eq!(r.finish(), None);
    }

    #[test]
    fn bools_continue_across_other_fields() {
        // bool byte 0b1000_0101, then a varint, then two more bools from the same byte
        let data = [0b1000_0101, 0x05];
        let mut r = Reader::new(&data);
        assert!(r.bool());
        assert!(!r.bool());
        assert!(r.bool());
        assert_eq!(r.v32(), 5);
        for _ in 3..7 {
            assert!(!r.bool());
        }
        assert!(r.bool()); // bit 7
        assert_eq!(r.finish(), Some(()));
    }

    #[test]
    fn count_and_id_limits() {
        let mut r = Reader::new(&[0x03, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(r.count(4), 0); // 3 * 4 > 7 remaining
        assert_eq!(r.finish(), None);
        let mut r = Reader::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
        assert_eq!(r.id(), 0); // u32::MAX > i32::MAX
        assert_eq!(r.finish(), None);
    }

    #[test]
    fn strings_drop_trailing_nul() {
        let mut r = Reader::new(&[0x04, b'a', b'b', b'c', 0]);
        assert_eq!(r.string_bytes(), b"abc");
        assert_eq!(r.finish(), Some(()));
    }
}
