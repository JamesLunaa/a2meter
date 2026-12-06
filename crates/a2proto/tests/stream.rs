mod common;

use a2proto::frame::{ENVELOPE_OPCODE, encode};
use a2proto::messages::opcode;
use a2proto::{DecodeError, Framer, Message, decode};
use common::{Body, damage_body};

fn damage_frame(amount: u64) -> Vec<u8> {
    encode(
        opcode::DAMAGE,
        None,
        &damage_body(5, 0x0004, 6, 0, |b| b, Some(amount), |b| b.u16(0)),
    )
}

fn points_frame(hp: i64) -> Vec<u8> {
    encode(
        opcode::POINTS,
        Some(0xF1),
        &Body::new().var(5).u8(0x02).var(1).u8(0).i64(hp).build(),
    )
}

fn envelope(inner: &[u8], declared: Option<u32>) -> Vec<u8> {
    let mut body = declared
        .unwrap_or(inner.len() as u32)
        .to_le_bytes()
        .to_vec();
    body.extend(lz4_flex::block::compress(inner));
    encode(ENVELOPE_OPCODE, None, &body)
}

fn decoded(frame: &[u8]) -> Result<Vec<Message>, DecodeError> {
    let mut out = Vec::new();
    decode(frame, &mut out).map(|_| out)
}

#[test]
fn plain_frames() {
    let msgs = decoded(&damage_frame(77)).unwrap();
    assert!(matches!(&msgs[..], [Message::Damage(d)] if d.amount == Some(77)));
    let msgs = decoded(&points_frame(1234)).unwrap();
    assert!(matches!(&msgs[..], [Message::Points(p)] if p.hp == Some(1234)));
    assert_eq!(
        decoded(&encode(0x1234, None, &[1, 2])).unwrap(),
        vec![Message::Other { opcode: 0x1234 }]
    );
    assert_eq!(
        decoded(&encode(opcode::DAMAGE, None, &[1])).unwrap(),
        vec![Message::Malformed {
            opcode: opcode::DAMAGE
        }]
    );
    assert_eq!(decoded(&[9, 1, 2]), Err(DecodeError::BadHeader));
}

#[test]
fn envelope_expands() {
    let mut inner = damage_frame(10);
    inner.extend(points_frame(500));
    inner.extend(damage_frame(20));
    let msgs = decoded(&envelope(&inner, None)).unwrap();
    assert_eq!(msgs.len(), 3);
    assert!(matches!(&msgs[1], Message::Points(p) if p.hp == Some(500)));
    assert!(matches!(&msgs[2], Message::Damage(d) if d.amount == Some(20)));
}

#[test]
fn bad_envelopes() {
    let inner = damage_frame(10);
    assert_eq!(
        decoded(&envelope(&inner, Some(inner.len() as u32 + 1))).unwrap_err(),
        DecodeError::BadEnvelope("size mismatch")
    );
    let mut garbage_inner = inner.clone();
    garbage_inner.push(0);
    assert_eq!(
        decoded(&envelope(&garbage_inner, None)).unwrap_err(),
        DecodeError::BadEnvelope("inner framing")
    );
    let nested = envelope(&envelope(&inner, None), None);
    assert_eq!(
        decoded(&nested).unwrap_err(),
        DecodeError::BadEnvelope("nested envelope")
    );
    let corrupt = encode(ENVELOPE_OPCODE, None, &[10, 0, 0, 0, 0xFF, 0xFF, 0xFF]);
    assert_eq!(
        decoded(&corrupt).unwrap_err(),
        DecodeError::BadEnvelope("lz4 failed")
    );
    let empty = encode(ENVELOPE_OPCODE, None, &[10, 0, 0, 0]);
    assert_eq!(
        decoded(&empty).unwrap_err(),
        DecodeError::BadEnvelope("size invalid")
    );
}

#[test]
fn stream_end_to_end() {
    let mut inner = Vec::new();
    for i in 0..50 {
        inner.extend(damage_frame(i));
    }
    let mut stream = points_frame(9000);
    stream.extend(envelope(&inner, None));
    stream.extend(damage_frame(1000));

    let mut framer = Framer::new();
    let mut msgs = Vec::new();
    for chunk in stream.chunks(13) {
        for frame in framer.push(chunk) {
            decode(&frame, &mut msgs).unwrap();
        }
    }
    let total: u64 = msgs
        .iter()
        .filter_map(|m| {
            if let Message::Damage(d) = m {
                d.amount
            } else {
                None
            }
        })
        .sum();
    assert_eq!(msgs.len(), 52);
    assert_eq!(total, (0..50).sum::<u64>() + 1000);
    assert_eq!(framer.skipped, 0);
}
