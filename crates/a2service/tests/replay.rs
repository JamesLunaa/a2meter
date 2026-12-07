//! The service plays a recording and publishes the finished fight.

use std::io::Write;
use std::time::{Duration, Instant};

use a2proto::frame::encode;
use a2proto::messages::opcode;
use a2proto::varint;
use a2service::{Options, Service, Source, State};
use etherparse::PacketBuilder;

fn damage(source: u64, target: u64, amount: u64) -> Vec<u8> {
    let mut b = Vec::new();
    varint::write(&mut b, target);
    b.extend(4u16.to_le_bytes());
    varint::write(&mut b, source);
    b.extend([0; 4]);
    b.extend([0, 0]);
    b.extend([0; 8]);
    varint::write(&mut b, 0);
    varint::write(&mut b, amount);
    b.extend([0, 0]);
    encode(opcode::DAMAGE, None, &b)
}

fn write_pcap(path: &std::path::Path, payloads: &[Vec<u8>]) {
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(&0xa1b2_c3d4u32.to_le_bytes()).unwrap();
    f.write_all(&[2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    f.write_all(&65_535u32.to_le_bytes()).unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    let mut seq = 1000u32;
    for (i, p) in payloads.iter().enumerate() {
        let mut frame = Vec::new();
        PacketBuilder::ethernet2([2; 6], [4; 6])
            .ipv4([203, 0, 113, 7], [192, 168, 1, 10], 64)
            .tcp(7777, 50_001, seq, 65_535)
            .write(&mut frame, p)
            .unwrap();
        seq = seq.wrapping_add(p.len() as u32);
        f.write_all(&(1_765_000_000u32 + i as u32).to_le_bytes())
            .unwrap();
        f.write_all(&0u32.to_le_bytes()).unwrap();
        f.write_all(&(frame.len() as u32).to_le_bytes()).unwrap();
        f.write_all(&(frame.len() as u32).to_le_bytes()).unwrap();
        f.write_all(&frame).unwrap();
    }
}

#[test]
fn replays_a_recording() {
    let dir = std::env::temp_dir().join(format!("a2service-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fight.pcap");
    write_pcap(
        &path,
        &[
            damage(1, 100, 10),
            damage(1, 100, 20),
            damage(2, 100, 5),
            damage(1, 100, 7),
        ],
    );

    let (tx, rx) = std::sync::mpsc::channel();
    let service = Service::start(Options {
        source: Source::Replay { path, speed: 0.0 },
        idle_timeout_s: 10,
        keep_finished: 10,
        on_finished: Some(tx),
        npc_names: Default::default(),
        bosses: Default::default(),
        boss_only: false,
        counting: true,
    });
    let started = Instant::now();
    let snap = loop {
        let s = service.snapshot();
        if s.status.state == State::Finished || started.elapsed() > Duration::from_secs(5) {
            break s;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(snap.status.state, State::Finished);
    assert_eq!(snap.status.game_connections, 1);
    assert_eq!(snap.finished.len(), 1);
    assert_eq!(snap.finished[0].total_damage, 42);
    assert!(snap.current.is_none());
    let sent: Vec<_> = rx.try_iter().collect();
    assert_eq!(sent, snap.finished, "each finished fight is sent once");
}
