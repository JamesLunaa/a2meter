//! Message framing: `[length varint][flag byte?][opcode u16 BE][body]`.
//! The length value is the number of bytes after the length field + 4
//! (equivalently: total size = value + bytes used by the varint − 4).

use crate::varint;

pub const MAX_FRAME: usize = 65_535;
/// Opcode bytes of an LZ4 envelope.
pub const ENVELOPE_OPCODE: u16 = 0xFFFF;

/// Result of looking for a frame at the start of a buffer.
#[derive(Debug, PartialEq, Eq)]
pub enum Probe {
    /// A complete or partial frame of this total size starts here.
    Frame(usize),
    /// Not enough bytes yet to tell.
    NeedMore,
    /// The bytes here can't start a frame.
    Invalid,
}

/// Checks whether a frame starts at `buf[0]`.
pub fn probe(buf: &[u8]) -> Probe {
    let Some((value, used)) = varint::read_u32(buf) else {
        // a 32-bit varint is at most 5 bytes
        return if buf.len() < 5 && buf.iter().all(|b| b & 0x80 != 0) {
            Probe::NeedMore
        } else {
            Probe::Invalid
        };
    };
    let total = i64::from(value) + used as i64 - 4;
    if value == 0 || total < used as i64 + 2 || total > MAX_FRAME as i64 {
        return Probe::Invalid;
    }
    Probe::Frame(total as usize)
}

/// Builds a frame (used by tests and replay fixtures).
pub fn encode(opcode: u16, flag: Option<u8>, body: &[u8]) -> Vec<u8> {
    let after = usize::from(flag.is_some()) + 2 + body.len();
    let mut out = Vec::with_capacity(after + 3);
    varint::write(&mut out, after as u64 + 4);
    out.extend(flag);
    out.extend_from_slice(&opcode.to_be_bytes());
    out.extend_from_slice(body);
    out
}

/// Header of one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub opcode: u16,
    pub flag: Option<u8>,
    /// Offset of the body inside the frame.
    pub body: usize,
}

/// Parses the header of a complete frame. The length must match `frame.len()`.
pub fn header(frame: &[u8]) -> Option<Header> {
    let (value, used) = varint::read_u32(frame)?;
    if i64::from(value) + used as i64 - 4 != frame.len() as i64 {
        return None;
    }
    let first = *frame.get(used)?;
    let second = frame.get(used + 1).copied();
    let flag = ((0xF0..=0xFE).contains(&first) && !(first == 0xF8 && second == Some(0x4E)))
        .then_some(first);
    let at = used + usize::from(flag.is_some());
    let opcode = u16::from_be_bytes([*frame.get(at)?, *frame.get(at + 1)?]);
    Some(Header {
        opcode,
        flag,
        body: at + 2,
    })
}

/// Splits one direction of a reassembled TCP stream into frames.
#[derive(Default)]
pub struct Framer {
    buf: Vec<u8>,
    start: usize,
    /// Bytes thrown away while resynchronizing.
    pub skipped: u64,
}

impl Framer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds stream bytes and returns every complete frame now available.
    pub fn push(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            let pending = &self.buf[self.start..];
            if pending.is_empty() {
                break;
            }
            match probe(pending) {
                Probe::NeedMore => break,
                Probe::Invalid => {
                    self.start += 1;
                    self.skipped += 1;
                }
                Probe::Frame(total) if total <= pending.len() => {
                    frames.push(pending[..total].to_vec());
                    self.start += total;
                }
                Probe::Frame(_) => break,
            }
        }
        if self.start > 0 && self.start * 2 >= self.buf.len() {
            self.buf.drain(..self.start);
            self.start = 0;
        }
        frames
    }

    /// Drops buffered bytes (after a TCP gap, the next bytes start somewhere unknown).
    pub fn reset(&mut self) {
        self.buf.clear();
        self.start = 0;
    }

    pub fn buffered(&self) -> usize {
        self.buf.len() - self.start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(opcode: u16, body: &[u8]) -> Vec<u8> {
        encode(opcode, None, body)
    }

    #[test]
    fn length_rule() {
        let f = frame(0x0438, &[1, 2, 3]);
        // 5 bytes after the length field → length value 9; total = 9 + 1 − 4 = 6
        assert_eq!(f.len(), 6);
        assert_eq!(f[0], 9);
        assert_eq!(probe(&f), Probe::Frame(6));
        assert_eq!(
            header(&f),
            Some(Header {
                opcode: 0x0438,
                flag: None,
                body: 3
            })
        );
    }

    #[test]
    fn two_byte_length() {
        let f = frame(0x0538, &[0xAA; 200]);
        assert_eq!(f.len(), 204);
        assert_eq!(probe(&f), Probe::Frame(204));
        assert_eq!(header(&f).unwrap().body, 4);
    }

    #[test]
    fn flag_byte_and_f84e_exception() {
        // [len][F3][04 38][body]
        let f = encode(0x0438, Some(0xF3), &[0x01]);
        assert_eq!(f, [8, 0xF3, 0x04, 0x38, 0x01]);
        assert_eq!(
            header(&f),
            Some(Header {
                opcode: 0x0438,
                flag: Some(0xF3),
                body: 4
            })
        );
        // F8 4E is an opcode, not a flag
        let f = [7, 0xF8, 0x4E, 0x01];
        assert_eq!(
            header(&f),
            Some(Header {
                opcode: 0xF84E,
                flag: None,
                body: 3
            })
        );
        // header length must match the frame
        assert_eq!(header(&[8, 0x04, 0x38, 0x01]), None);
    }

    #[test]
    fn invalid_lengths() {
        assert_eq!(probe(&[0x00, 1, 2]), Probe::Invalid);
        assert_eq!(probe(&[0x05, 1, 2]), Probe::Invalid); // total 2 < header
        assert_eq!(probe(&[0x80, 0x80]), Probe::NeedMore);
        assert_eq!(probe(&[0xFF, 0xFF, 0x7F]), Probe::Invalid); // > 65535
    }

    #[test]
    fn framer_handles_splits_batches_and_garbage() {
        let a = frame(0x0438, &[1, 2, 3]);
        let b = frame(0x008D, &[9; 300]);
        let mut stream = vec![0x00, 0x00]; // garbage before the first frame
        stream.extend(&a);
        stream.extend(&b);
        stream.extend(&a);

        let mut framer = Framer::new();
        let mut got = Vec::new();
        for chunk in stream.chunks(7) {
            got.extend(framer.push(chunk));
        }
        assert_eq!(got, vec![a.clone(), b, a]);
        assert_eq!(framer.skipped, 2);
        assert_eq!(framer.buffered(), 0);
    }

    #[test]
    fn framer_reset_drops_partial() {
        let a = frame(0x0438, &[1, 2, 3]);
        let mut framer = Framer::new();
        assert!(framer.push(&a[..3]).is_empty());
        framer.reset();
        assert_eq!(framer.push(&a), vec![a]);
    }
}
