//! Aion 2 game protocol (see docs/PROTOCOL.md): framing, LZ4 envelopes and the
//! message decoders the meter needs. Pure functions, no I/O.

pub mod effects;
pub mod frame;
pub mod messages;
pub mod npc;
pub mod party;
pub mod varint;
pub mod wire;

pub use effects::{Effect, Effects};
pub use frame::{Framer, Header};
pub use messages::{CombatToggle, Damage, Death, Identity, Outcome, Points, Tick};
pub use npc::NpcSpawn;
pub use party::PartyMember;

use messages::opcode;

/// Largest uncompressed size accepted for an LZ4 envelope.
pub const MAX_ENVELOPE: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Damage(Damage),
    Tick(Tick),
    Points(Points),
    Death(Death),
    CombatToggle(CombatToggle),
    OwnIdentity(Identity),
    OtherIdentity(Identity),
    NpcSpawn(NpcSpawn),
    /// An NPC left view.
    NpcDespawn {
        actor: u32,
    },
    Effects(Effects),
    /// The whole party (members that aren't nearby have actor 0).
    PartyList(Vec<PartyMember>),
    PartyMemberAdded(PartyMember),
    /// A known opcode whose body didn't match the expected layout.
    Malformed {
        opcode: u16,
    },
    /// Any other opcode.
    Other {
        opcode: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    BadHeader,
    BadEnvelope(&'static str),
}

/// Decodes one frame into messages, appending to `out`. An LZ4 envelope expands into
/// the messages it carries.
pub fn decode(frame: &[u8], out: &mut Vec<Message>) -> Result<(), DecodeError> {
    let header = frame::header(frame).ok_or(DecodeError::BadHeader)?;
    let body = &frame[header.body..];
    if header.opcode == frame::ENVELOPE_OPCODE {
        return decode_envelope(body, out);
    }
    out.push(decode_body(header.opcode, body));
    Ok(())
}

fn decode_body(op: u16, body: &[u8]) -> Message {
    let parsed = match op {
        opcode::DAMAGE => messages::damage(body).map(Message::Damage),
        opcode::TICK => messages::tick(body).map(Message::Tick),
        opcode::POINTS => messages::points(body).map(Message::Points),
        opcode::DEATH => messages::death(body).map(Message::Death),
        opcode::COMBAT_TOGGLE => messages::combat_toggle(body).map(Message::CombatToggle),
        opcode::OWN_IDENTITY => messages::own_identity(body).map(Message::OwnIdentity),
        opcode::OTHER_IDENTITY => messages::other_identity(body).map(Message::OtherIdentity),
        opcode::NPC_SPAWN => npc::spawn(body).map(Message::NpcSpawn),
        opcode::NPC_DESPAWN => npc::despawn(body).map(|actor| Message::NpcDespawn { actor }),
        opcode::EFFECTS => effects::list(body).map(Message::Effects),
        opcode::EFFECT => effects::single(body).map(Message::Effects),
        opcode::PARTY_LIST => party::list(body).map(Message::PartyList),
        opcode::PARTY_MEMBER_ADDED => party::added(body).map(Message::PartyMemberAdded),
        _ => return Message::Other { opcode: op },
    };
    parsed.unwrap_or(Message::Malformed { opcode: op })
}

/// `[u32 LE uncompressed size][raw LZ4 block]` holding complete frames back to back.
fn decode_envelope(body: &[u8], out: &mut Vec<Message>) -> Result<(), DecodeError> {
    let size: [u8; 4] = body
        .get(..4)
        .and_then(|b| b.try_into().ok())
        .ok_or(DecodeError::BadEnvelope("size missing"))?;
    let size = u32::from_le_bytes(size) as usize;
    if size == 0 || size > MAX_ENVELOPE || body.len() == 4 {
        return Err(DecodeError::BadEnvelope("size invalid"));
    }
    let inner = lz4_flex::block::decompress(&body[4..], size)
        .map_err(|_| DecodeError::BadEnvelope("lz4 failed"))?;
    if inner.len() != size {
        return Err(DecodeError::BadEnvelope("size mismatch"));
    }

    // Validate every inner frame before emitting any.
    let mut frames = Vec::new();
    let mut at = 0;
    while at < inner.len() {
        let rest = &inner[at..];
        let frame::Probe::Frame(total) = frame::probe(rest) else {
            return Err(DecodeError::BadEnvelope("inner framing"));
        };
        if total > rest.len() {
            return Err(DecodeError::BadEnvelope("inner framing"));
        }
        let header =
            frame::header(&rest[..total]).ok_or(DecodeError::BadEnvelope("inner header"))?;
        if header.opcode == frame::ENVELOPE_OPCODE {
            return Err(DecodeError::BadEnvelope("nested envelope"));
        }
        frames.push((header, at, total));
        at += total;
    }
    for (header, start, total) in frames {
        out.push(decode_body(
            header.opcode,
            &inner[start + header.body..start + total],
        ));
    }
    Ok(())
}
