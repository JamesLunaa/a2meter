//! Capture side: packets → TCP streams → game messages.
//! [`GameStreams`] is fed parsed packets (from a file now, from Npcap live in M3) and emits
//! decoded server→client messages of every flow that turns out to carry game traffic.

pub mod live;
pub mod npcap;
pub mod offline;
pub mod packet;
pub mod procnet;
pub mod tcp;

use std::collections::HashMap;
use std::net::SocketAddr;

use a2proto::{Framer, Message};
pub use packet::Packet;
use tcp::{Chunk, Reassembler};

/// A flow counts as game traffic after this many v1 messages decode cleanly.
const CONFIRM_AFTER: usize = 3;
/// Stop considering a flow if this many messages decode without confirming it.
const GIVE_UP_AFTER: usize = 2_000;

#[derive(Debug, Clone, Default)]
pub struct FlowStats {
    pub client: Option<SocketAddr>,
    pub server: Option<SocketAddr>,
    pub frames: u64,
    pub messages: u64,
    pub v1_messages: u64,
    pub malformed: u64,
    pub bad_frames: u64,
    pub skipped_bytes: u64,
    pub gaps: u64,
    pub game: bool,
}

struct Flow {
    server: SocketAddr,
    s2c: Reassembler,
    framer: Framer,
    held: Vec<(i64, Message)>,
    ignored: bool,
    stats: FlowStats,
}

#[derive(Default)]
pub struct GameStreams {
    flows: HashMap<(SocketAddr, SocketAddr), Flow>,
}

fn is_local(addr: &SocketAddr) -> bool {
    match addr.ip() {
        std::net::IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        std::net::IpAddr::V6(ip) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
    }
}

impl GameStreams {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one TCP packet; appends decoded game messages (with arrival time) to `out`.
    pub fn push(&mut self, p: &Packet, out: &mut Vec<(i64, Message)>) {
        let key = if p.src <= p.dst {
            (p.src, p.dst)
        } else {
            (p.dst, p.src)
        };
        let flow = self.flows.entry(key).or_insert_with(|| {
            // the SYN sender is the client; otherwise the LAN side; otherwise the higher port
            let client = if p.syn && !p.ack {
                p.src
            } else if is_local(&p.src) != is_local(&p.dst) {
                if is_local(&p.src) { p.src } else { p.dst }
            } else if p.src.port() > p.dst.port() {
                p.src
            } else {
                p.dst
            };
            let server = if client == p.src { p.dst } else { p.src };
            Flow {
                server,
                s2c: Reassembler::new(),
                framer: Framer::new(),
                held: Vec::new(),
                ignored: false,
                stats: FlowStats {
                    client: Some(client),
                    server: Some(server),
                    ..FlowStats::default()
                },
            }
        });
        if flow.ignored || p.src != flow.server {
            return;
        }
        for chunk in flow.s2c.push(p.ts_ms, p.seq, p.syn, p.payload) {
            match chunk {
                Chunk::Gap => {
                    flow.stats.gaps += 1;
                    flow.framer.reset();
                }
                Chunk::Data(ts, bytes) => {
                    for frame in flow.framer.push(&bytes) {
                        flow.on_frame(ts, &frame, out);
                    }
                }
            }
        }
        flow.stats.skipped_bytes = flow.framer.skipped;
    }

    /// Per-flow statistics (for diagnostics output).
    pub fn stats(&self) -> Vec<FlowStats> {
        let mut v: Vec<FlowStats> = self.flows.values().map(|f| f.stats.clone()).collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.messages));
        v
    }
}

impl Flow {
    fn on_frame(&mut self, ts: i64, frame: &[u8], out: &mut Vec<(i64, Message)>) {
        self.stats.frames += 1;
        let mut msgs = Vec::new();
        if a2proto::decode(frame, &mut msgs).is_err() {
            self.stats.bad_frames += 1;
            return;
        }
        for msg in msgs {
            self.stats.messages += 1;
            match msg {
                Message::Malformed { .. } => self.stats.malformed += 1,
                Message::Other { .. } => {}
                _ => self.stats.v1_messages += 1,
            }
            if self.stats.game {
                out.push((ts, msg));
            } else {
                self.held.push((ts, msg));
            }
        }
        if !self.stats.game && self.stats.v1_messages as usize >= CONFIRM_AFTER {
            self.stats.game = true;
            out.append(&mut self.held);
        } else if !self.stats.game && self.stats.messages as usize >= GIVE_UP_AFTER {
            self.ignored = true;
            self.held.clear();
        }
    }
}

/// Milliseconds since the epoch of a captured packet (`timeval` fields are 32-bit on Windows).
#[allow(clippy::useless_conversion)] // a no-op on Linux, a widening on Windows
pub(crate) fn timestamp_ms(h: &pcap::PacketHeader) -> i64 {
    i64::from(h.ts.tv_sec) * 1000 + i64::from(h.ts.tv_usec) / 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_side_rules() {
        let lan: SocketAddr = "192.168.1.10:50000".parse().unwrap();
        let wan: SocketAddr = "203.0.113.7:7777".parse().unwrap();
        let mut g = GameStreams::new();
        let mut out = Vec::new();
        // first packet seen is server → client, no SYN: LAN side is the client
        g.push(
            &Packet {
                ts_ms: 0,
                src: wan,
                dst: lan,
                seq: 1,
                syn: false,
                ack: true,
                payload: b"",
            },
            &mut out,
        );
        let s = &g.stats()[0];
        assert_eq!((s.client, s.server), (Some(lan), Some(wan)));
    }
}
