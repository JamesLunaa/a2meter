//! End to end: a pcap file with game frames over TCP → messages → combat engine.

use std::io::Write;
use std::path::Path;

use a2capture::offline::replay;
use a2combat::{Config, Engine};
use a2proto::frame::{ENVELOPE_OPCODE, encode};
use a2proto::messages::opcode;
use a2proto::varint;
use etherparse::PacketBuilder;

const CLIENT: ([u8; 4], u16) = ([192, 168, 1, 10], 50_001);
const SERVER: ([u8; 4], u16) = ([203, 0, 113, 7], 7_777);

fn v(out: &mut Vec<u8>, x: u64) {
    varint::write(out, x);
}

/// `0x0438` with only an amount (mask 0x0004).
fn damage(source: u64, target: u64, amount: u64) -> Vec<u8> {
    let mut b = Vec::new();
    v(&mut b, target);
    b.extend(4u16.to_le_bytes());
    v(&mut b, source);
    b.extend(0u32.to_le_bytes());
    b.push(0); // action uid
    b.push(0); // hit type
    b.extend(0u32.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    v(&mut b, 0);
    v(&mut b, amount);
    b.extend(0u16.to_le_bytes());
    encode(opcode::DAMAGE, None, &b)
}

fn own_identity(actor: u64, name: &str) -> Vec<u8> {
    let mut b = Vec::new();
    v(&mut b, actor);
    b.push(0x0F);
    v(&mut b, name.len() as u64);
    b.extend(name.as_bytes());
    encode(opcode::OWN_IDENTITY, None, &b)
}

fn envelope(inner: &[u8]) -> Vec<u8> {
    let mut body = (inner.len() as u32).to_le_bytes().to_vec();
    body.extend(lz4_flex::block::compress(inner));
    encode(ENVELOPE_OPCODE, None, &body)
}

fn tcp(from_server: bool, seq: u32, syn: bool, payload: &[u8]) -> Vec<u8> {
    let (src, dst) = if from_server {
        (SERVER, CLIENT)
    } else {
        (CLIENT, SERVER)
    };
    let mut b = PacketBuilder::ethernet2([2; 6], [4; 6])
        .ipv4(src.0, dst.0, 64)
        .tcp(src.1, dst.1, seq, 65_535);
    if syn {
        b = b.syn();
    }
    let mut out = Vec::new();
    b.write(&mut out, payload).unwrap();
    out
}

/// Classic pcap file: global header + records (microsecond timestamps, Ethernet).
fn write_pcap(path: &Path, packets: &[(i64, Vec<u8>)]) {
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(&0xa1b2_c3d4u32.to_le_bytes()).unwrap();
    f.write_all(&[2, 0, 4, 0]).unwrap();
    f.write_all(&[0; 8]).unwrap();
    f.write_all(&65_535u32.to_le_bytes()).unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    for (ms, data) in packets {
        f.write_all(&((ms / 1000) as u32).to_le_bytes()).unwrap();
        f.write_all(&(((ms % 1000) * 1000) as u32).to_le_bytes())
            .unwrap();
        f.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        f.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        f.write_all(data).unwrap();
    }
}

#[test]
fn replay_pcap_into_engine() {
    let t0 = 1_765_000_000_000i64;
    let mut stream = own_identity(1, "Me");
    stream.extend(damage(1, 100, 1_000));
    let mut inner = Vec::new();
    for _ in 0..10 {
        inner.extend(damage(1, 100, 50));
    }
    inner.extend(damage(2, 100, 700)); // another player on the same mob
    stream.extend(envelope(&inner));
    stream.extend(damage(1, 100, 250));

    // server SYN-ACK isn't needed: client SYN, then server data split into small segments,
    // delivered with one segment out of order and one retransmitted
    let isn = 4_000_000_000u32; // wraps around during the stream
    let segments: Vec<(u32, &[u8])> = stream
        .chunks(12)
        .scan(isn.wrapping_add(1), |seq, c| {
            let s = *seq;
            *seq = seq.wrapping_add(c.len() as u32);
            Some((s, c))
        })
        .collect();
    let mut packets = vec![
        (t0, tcp(false, 1, true, b"")),
        (t0 + 1, tcp(true, isn, true, b"")),
    ];
    let mut order: Vec<usize> = (0..segments.len()).collect();
    order.swap(2, 3);
    order.insert(5, 4);
    for (i, idx) in order.into_iter().enumerate() {
        let (seq, data) = segments[idx];
        packets.push((t0 + 10 + i as i64 * 100, tcp(true, seq, false, data)));
    }
    // noise: an unrelated flow carrying random bytes
    packets.push((t0 + 5, {
        let mut out = Vec::new();
        PacketBuilder::ethernet2([2; 6], [4; 6])
            .ipv4([192, 168, 1, 10], [8, 8, 8, 8], 64)
            .tcp(50_002, 9_000, 1, 1000)
            .write(&mut out, &[0x41; 300])
            .unwrap();
        out
    }));

    let dir = std::env::temp_dir().join(format!("a2capture-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("game.pcap");
    write_pcap(&path, &packets);

    let mut engine = Engine::new(Config::default());
    let stats = replay(&path, |at, msg| engine.handle(at, msg)).unwrap();
    engine.close();
    std::fs::remove_dir_all(&dir).ok();

    let game: Vec<_> = stats.flows.iter().filter(|f| f.game).collect();
    assert_eq!(game.len(), 1);
    assert_eq!(game[0].gaps, 0);
    assert_eq!(game[0].skipped_bytes, 0);
    let s = &engine.finished()[0];
    assert_eq!(s.total_damage, 1_000 + 500 + 700 + 250);
    let me = s.players.iter().find(|p| p.name == "Me").unwrap();
    assert_eq!(me.damage, 1_750);
    assert!(me.is_self);
}
