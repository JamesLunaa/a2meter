//! Reading pcap/pcapng files (raw-traffic recordings).

use std::ops::ControlFlow;
use std::path::Path;

use a2proto::Message;

use crate::{FlowStats, GameStreams, packet};

#[derive(Debug, Default)]
pub struct ReplayStats {
    pub packets: u64,
    pub tcp_packets: u64,
    pub flows: Vec<FlowStats>,
}

/// Reads a capture file and calls `on_message` for every game message, in arrival order.
pub fn replay(
    path: &Path,
    mut on_message: impl FnMut(i64, &Message),
) -> Result<ReplayStats, pcap::Error> {
    replay_until(path, |ts, msg| {
        on_message(ts, msg);
        ControlFlow::Continue(())
    })
}

/// Like [`replay`], but stops as soon as `on_message` returns `Break`.
pub fn replay_until(
    path: &Path,
    mut on_message: impl FnMut(i64, &Message) -> ControlFlow<()>,
) -> Result<ReplayStats, pcap::Error> {
    let mut cap = pcap::Capture::from_file(path)?;
    let link = cap.get_datalink().0;
    let mut streams = GameStreams::new();
    let mut stats = ReplayStats::default();
    let mut out = Vec::new();
    loop {
        let pkt = match cap.next_packet() {
            Ok(pkt) => pkt,
            Err(pcap::Error::NoMorePackets) => break,
            Err(e) => return Err(e),
        };
        stats.packets += 1;
        let ts_ms = crate::timestamp_ms(pkt.header);
        let Some(p) = packet::parse(link, pkt.data, ts_ms) else {
            continue;
        };
        stats.tcp_packets += 1;
        streams.push(&p, &mut out);
        for (ts, msg) in out.drain(..) {
            if on_message(ts, &msg).is_break() {
                stats.flows = streams.stats();
                return Ok(stats);
            }
        }
    }
    stats.flows = streams.stats();
    Ok(stats)
}
