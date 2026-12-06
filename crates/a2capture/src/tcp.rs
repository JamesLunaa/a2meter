//! One direction of a TCP connection, rebuilt in sequence order.

use std::collections::BTreeMap;

/// Give up waiting for a missing segment after this much buffered data...
const MAX_PENDING_BYTES: usize = 4 << 20;
/// ...or this long.
const GAP_TIMEOUT_MS: i64 = 3_000;
/// Unwrapped positions start here so they never go negative.
const BASE: u64 = 1 << 40;

#[derive(Debug, PartialEq, Eq)]
pub enum Chunk {
    /// In-order bytes, with the arrival time of the packet that completed them.
    Data(i64, Vec<u8>),
    /// Bytes were lost before the next chunk; framing must restart.
    Gap,
}

#[derive(Default)]
pub struct Reassembler {
    /// Next expected sequence number and its unwrapped position.
    next: Option<(u32, u64)>,
    pending: BTreeMap<u64, Vec<u8>>,
    pending_bytes: usize,
    gap_since: Option<i64>,
}

impl Reassembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one segment. `syn` marks the segment carrying the initial sequence number.
    pub fn push(&mut self, ts: i64, seq: u32, syn: bool, payload: &[u8]) -> Vec<Chunk> {
        if syn {
            self.reset_to(seq.wrapping_add(1));
        }
        if payload.is_empty() {
            return self.drain(ts);
        }
        let (next_seq, next_pos) = *self.next.get_or_insert((seq, BASE));
        let start = (next_pos as i64 + i64::from(seq.wrapping_sub(next_seq) as i32)) as u64;
        let end = start + payload.len() as u64;
        if end > next_pos {
            let keep = self
                .pending
                .get(&start)
                .is_none_or(|old| old.len() < payload.len());
            if keep {
                if let Some(old) = self.pending.insert(start, payload.to_vec()) {
                    self.pending_bytes -= old.len();
                }
                self.pending_bytes += payload.len();
            }
        }
        self.drain(ts)
    }

    fn reset_to(&mut self, seq: u32) {
        self.next = Some((seq, BASE));
        self.pending.clear();
        self.pending_bytes = 0;
        self.gap_since = None;
    }

    fn drain(&mut self, ts: i64) -> Vec<Chunk> {
        let mut out = Vec::new();
        let Some((mut next_seq, mut next_pos)) = self.next else {
            return out;
        };
        while let Some((&start, _)) = self.pending.first_key_value() {
            if start > next_pos {
                let since = *self.gap_since.get_or_insert(ts);
                if self.pending_bytes <= MAX_PENDING_BYTES && ts - since < GAP_TIMEOUT_MS {
                    break;
                }
                out.push(Chunk::Gap);
                next_seq = next_seq.wrapping_add((start - next_pos) as u32);
                next_pos = start;
            }
            let data = self.pending.remove(&start).unwrap_or_default();
            self.pending_bytes -= data.len();
            let end = start + data.len() as u64;
            if end > next_pos {
                let fresh = data[(next_pos - start) as usize..].to_vec();
                next_seq = next_seq.wrapping_add(fresh.len() as u32);
                next_pos = end;
                out.push(Chunk::Data(ts, fresh));
            }
            self.gap_since = None;
        }
        self.next = Some((next_seq, next_pos));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(chunks: Vec<Chunk>) -> Vec<u8> {
        chunks
            .into_iter()
            .flat_map(|c| match c {
                Chunk::Data(_, d) => d,
                Chunk::Gap => b"|".to_vec(),
            })
            .collect()
    }

    #[test]
    fn in_order_retransmit_and_overlap() {
        let mut r = Reassembler::new();
        assert!(r.push(0, 99, true, b"").is_empty());
        assert_eq!(data(r.push(1, 100, false, b"abc")), b"abc");
        assert!(r.push(2, 100, false, b"abc").is_empty());
        assert_eq!(data(r.push(3, 101, false, b"bcdef")), b"def");
    }

    #[test]
    fn out_of_order_waits_for_missing_bytes() {
        let mut r = Reassembler::new();
        r.push(0, 99, true, b"");
        assert!(r.push(1, 103, false, b"def").is_empty());
        assert_eq!(data(r.push(2, 100, false, b"abc")), b"abcdef");
    }

    #[test]
    fn gap_times_out() {
        let mut r = Reassembler::new();
        r.push(0, 99, true, b"");
        r.push(1, 100, false, b"ab");
        assert!(r.push(2, 110, false, b"xy").is_empty());
        assert_eq!(data(r.push(5_000, 112, false, b"z")), b"|xyz");
    }

    #[test]
    fn wraparound_and_mid_stream_start() {
        let mut r = Reassembler::new();
        assert_eq!(data(r.push(0, u32::MAX - 1, false, b"ab")), b"ab");
        assert_eq!(data(r.push(1, 0, false, b"cd")), b"cd");
        // an older retransmit from before the first seen segment is ignored
        assert!(r.push(2, u32::MAX - 3, false, b"zz").is_empty());
    }
}
