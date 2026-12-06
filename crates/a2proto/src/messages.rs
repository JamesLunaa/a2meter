//! Decoders for the v1 messages. Layouts and field meanings: docs/PROTOCOL.md.
//! Every decoder returns `None` unless the body parses and is consumed exactly.

use crate::varint;
use crate::wire::Reader;

pub mod opcode {
    pub const DAMAGE: u16 = 0x0438;
    pub const TICK: u16 = 0x0538;
    pub const POINTS: u16 = 0x008D;
    pub const DEATH: u16 = 0x048D;
    pub const COMBAT_TOGGLE: u16 = 0x218D;
    pub const OWN_IDENTITY: u16 = 0x3336;
    pub const OTHER_IDENTITY: u16 = 0x4536;
    pub const NPC_SPAWN: u16 = 0x4136;
    pub const NPC_DESPAWN: u16 = 0x4236;
    pub const EFFECTS: u16 = 0x2A38;
    pub const EFFECT: u16 = 0x2B38;
    pub const PARTY_LIST: u16 = 0x0092;
    pub const PARTY_MEMBER_ADDED: u16 = 0x0D92;
}

/// Special bits of a [`Damage`] event.
pub mod special {
    pub const BLOCK: u16 = 0x01;
    pub const PARRY: u16 = 0x02;
    pub const PERFECT: u16 = 0x04;
    pub const DOUBLE: u16 = 0x08;
    pub const PERFECT_BLOCK: u16 = 0x40;
}

/// Hit type value meaning a critical hit.
pub const HIT_CRITICAL: u8 = 3;
/// Hit type value of an avoided attack (when there is no damage field).
pub const HIT_AVOIDED: u8 = 1;
/// Position values.
pub const POSITION_BACK: u8 = 1;
pub const POSITION_FRONT: u8 = 2;

/// `0x0438`: a direct hit, heal or avoided attack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Damage {
    pub target: u32,
    pub source: u32,
    pub mask: u16,
    pub skill_code: u32,
    pub action_uid: u8,
    pub hit_type: u8,
    /// Bits 0–7 as read from the wire (see [`special`]).
    pub special: u16,
    pub position: u8,
    pub restoration_hp: u64,
    pub skill_effect_id: u32,
    pub sequence: u32,
    pub amount: Option<u64>,
    pub additional_hits: Vec<u64>,
    pub loop_value: u16,
    pub drain_heal: u64,
    pub regen_heal: u64,
}

/// What a [`Damage`] event means for the meter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Has an amount, or was blocked/parried.
    Hit,
    /// The target evaded.
    Evaded,
    /// Carries nothing the meter uses.
    Nothing,
}

impl Damage {
    pub fn outcome(&self) -> Outcome {
        if self.amount.is_some() || self.special & 0x13 != 0 {
            Outcome::Hit
        } else if self.hit_type == HIT_AVOIDED {
            Outcome::Evaded
        } else {
            Outcome::Nothing
        }
    }

    /// Damage dealt. The additional hits are already part of it (the target's HP drops by
    /// the main amount only), so they're never added on top.
    pub fn total(&self) -> u64 {
        self.amount.unwrap_or(0)
    }

    pub fn is_critical(&self) -> bool {
        self.hit_type == HIT_CRITICAL
    }

    pub fn is_back(&self) -> bool {
        self.position == POSITION_BACK
    }

    pub fn has(&self, bit: u16) -> bool {
        self.special & bit != 0
    }
}

pub fn damage(body: &[u8]) -> Option<Damage> {
    let mut r = Reader::new(body);
    let target = r.id();
    let mask = r.u16();
    if mask & 0xC000 != 0 {
        return None;
    }
    let source = r.id();
    let skill_code = r.u32();
    let action_uid = r.u8();
    if mask & 0x0001 != 0 {
        r.u32();
    }
    let hit_type = r.u8();
    let (mut special, mut restoration_hp, mut position) = (0u16, 0, 0);
    if mask & 0x0002 != 0 {
        for bit in 0..6 {
            if r.bool() {
                special |= 1 << bit;
            }
        }
        restoration_hp = r.v64();
        if r.bool() {
            special |= 0x40;
        }
        position = r.u8();
    }
    let skill_effect_id = r.u32();
    let sequence = r.u32();
    r.v32();
    let amount = (mask & 0x0004 != 0).then(|| r.v64());
    if mask & 0x0008 != 0 {
        r.u32();
    }
    if mask & 0x0010 != 0 && r.bool() {
        special |= 0x80;
    }
    let mut additional_hits = Vec::new();
    if mask & 0x0020 != 0 {
        let n = r.count(1);
        additional_hits = (0..n).map(|_| r.v64()).collect();
    }
    if mask & 0x0040 != 0 {
        let n = r.count(4);
        r.skip(n * 4);
    }
    if mask & 0x0080 != 0 {
        r.u8();
    }
    if mask & 0x0100 != 0 {
        let n = r.count(4);
        r.skip(n * 4);
    }
    let loop_value = r.u16();
    let drain_heal = if mask & 0x0200 != 0 { r.v64() } else { 0 };
    let regen_heal = if mask & 0x0400 != 0 { r.v64() } else { 0 };
    if mask & 0x0800 != 0 {
        r.u32();
    }
    if mask & 0x1000 != 0 {
        r.bool();
    }
    if mask & 0x2000 != 0 {
        r.u32();
    }
    r.finish()?;
    (target > 0 && source > 0).then_some(Damage {
        target,
        source,
        mask,
        skill_code,
        action_uid,
        hit_type,
        special,
        position,
        restoration_hp,
        skill_effect_id,
        sequence,
        amount,
        additional_hits,
        loop_value,
        drain_heal,
        regen_heal,
    })
}

/// `0x0538`: a periodic effect tick (damage or heal over time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tick {
    pub target: u32,
    pub source: u32,
    pub mode: u8,
    pub switch_value: u32,
    pub effect_id: u32,
    pub remaining: Option<u64>,
    pub amount: Option<u64>,
    pub skill_code: Option<u32>,
    pub real_source: Option<u32>,
    pub reflection_skill: Option<u32>,
}

impl Tick {
    /// Amount of this tick: the tick field, else the remaining-amount field.
    pub fn value(&self) -> u64 {
        self.amount.or(self.remaining).unwrap_or(0)
    }

    /// Mode 1 or any mode with the amount bit.
    pub fn is_amount_mode(&self) -> bool {
        self.mode == 1 || self.mode & 0x02 != 0
    }

    /// Modes 0x30/0x38: an attempt with no amount.
    pub fn is_attempt(&self) -> bool {
        matches!(self.mode, 0x30 | 0x38)
    }

    /// Who gets credit: the real source for summons (mode 0x30), else the source.
    pub fn attacker(&self) -> u32 {
        match self.real_source {
            Some(id) if self.mode == 0x30 && id > 0 => id,
            _ => self.source,
        }
    }
}

pub fn tick(body: &[u8]) -> Option<Tick> {
    let mut r = Reader::new(body);
    let target = r.id();
    let mode = r.u8();
    if mode & 0x80 != 0 {
        return None;
    }
    let source = r.id();
    let switch_value = r.id();
    let effect_id = r.u32();
    let remaining = (mode & 0x01 != 0).then(|| r.v64());
    let amount = (mode & 0x02 != 0).then(|| r.v64());
    if mode & 0x04 != 0 {
        let n = r.count(4);
        r.skip(n * 4);
    }
    let skill_code = (mode & 0x08 != 0).then(|| r.u32());
    let real_source = (mode & 0x10 != 0).then(|| r.id());
    if mode & 0x20 != 0 {
        r.u32();
    }
    let reflection_skill = (mode & 0x40 != 0).then(|| r.u32());
    r.finish()?;
    (target > 0 && source > 0).then_some(Tick {
        target,
        source,
        mode,
        switch_value,
        effect_id,
        remaining,
        amount,
        skill_code,
        real_source,
        reflection_skill,
    })
}

/// `0x008D`: resource points of one actor. Only the values present in the message are set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Points {
    pub actor: u32,
    pub hp: Option<i64>,
    pub max_hp: Option<i64>,
    pub mp: Option<i32>,
    pub max_mp: Option<i32>,
    pub sp: Option<i32>,
    pub max_sp: Option<i32>,
    pub rage: Option<i32>,
    pub max_rage: Option<i32>,
}

pub fn points(body: &[u8]) -> Option<Points> {
    let mut r = Reader::new(body);
    let mut p = Points {
        actor: r.id(),
        ..Points::default()
    };
    let mask = r.u8();
    if mask & !0x03 != 0 {
        return None;
    }
    if mask & 0x01 != 0 {
        for _ in 0..r.count(5) {
            let kind = r.u8();
            let value = r.i32();
            match kind {
                1 => p.mp = Some(value),
                2 => p.rage = Some(value),
                3 => p.sp = Some(value),
                8 => p.max_mp = Some(value),
                9 => p.max_rage = Some(value),
                10 => p.max_sp = Some(value),
                _ => {}
            }
        }
    }
    if mask & 0x02 != 0 {
        for _ in 0..r.count(9) {
            let kind = r.u8();
            let value = r.i64();
            match kind {
                0 => p.hp = Some(value),
                7 => p.max_hp = Some(value),
                _ => {}
            }
        }
    }
    r.finish()?;
    (p.actor > 0).then_some(p)
}

/// `0x048D`: an actor died.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Death {
    pub dead: u32,
    pub killer: u32,
    pub server_id: u16,
    pub name: String,
}

pub fn death(body: &[u8]) -> Option<Death> {
    let mut r = Reader::new(body);
    let dead = r.id();
    r.u32();
    let killer = r.id();
    let server_id = r.u16();
    let name = String::from_utf8_lossy(r.string_bytes()).into_owned();
    r.string_bytes();
    r.u16();
    r.v32();
    r.u32();
    r.u8();
    r.u8();
    r.finish()?;
    (dead > 0).then_some(Death {
        dead,
        killer,
        server_id,
        name,
    })
}

/// `0x218D`: combat started or ended for a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatToggle {
    pub target: u32,
    pub ended: bool,
    pub enrage_at_ms: Option<i64>,
}

pub fn combat_toggle(body: &[u8]) -> Option<CombatToggle> {
    let mut r = Reader::new(body);
    let target = r.id();
    let mask = r.u8();
    if mask & !0x01 != 0 {
        return None;
    }
    let state = r.u8();
    let enrage_at_ms = (mask & 0x01 != 0).then(|| r.i64());
    r.finish()?;
    (target > 0).then_some(CombatToggle {
        target,
        ended: state & 0x01 == 0,
        enrage_at_ms,
    })
}

/// `0x3336` / `0x4536`: an actor's nickname (and, for your own character, server and class).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub actor: u32,
    pub nickname: String,
    pub server_id: Option<u16>,
    pub class_id: Option<u32>,
}

const NAME_SCAN: usize = 10;
const MAX_NAME: usize = 72;

/// Finds `marker, varint length (1–72), UTF-8 nickname` within the first bytes of `rest`.
/// Returns the nickname and the offset just after it.
fn scan_nickname(rest: &[u8], markers: &[u8]) -> Option<(String, usize)> {
    let marker = rest
        .iter()
        .take(NAME_SCAN)
        .position(|b| markers.contains(b))?;
    let start = marker + 1;
    let (len, used) = varint::read_u32(&rest[start..])?;
    let len = len as usize;
    if !(1..=MAX_NAME).contains(&len) {
        return None;
    }
    let name_at = start + used;
    let name = std::str::from_utf8(rest.get(name_at..name_at + len)?).ok()?;
    valid_nickname(name).then(|| (name.to_owned(), name_at + len))
}

fn valid_nickname(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(char::is_control)
        && !name.chars().all(|c| c.is_ascii_digit())
}

fn read_id(body: &[u8], at: &mut usize) -> Option<u32> {
    let (v, n) = varint::read_u32(body.get(*at..)?)?;
    *at += n;
    Some(v)
}

pub fn other_identity(body: &[u8]) -> Option<Identity> {
    let mut at = 0;
    let actor = read_id(body, &mut at)?;
    read_id(body, &mut at)?;
    read_id(body, &mut at)?;
    if actor == 0 || body.len().saturating_sub(at) <= 2 {
        return None;
    }
    let (nickname, _) = scan_nickname(&body[at..], &[0x07, 0x37])?;
    Some(Identity {
        actor,
        nickname,
        server_id: None,
        class_id: None,
    })
}

pub fn own_identity(body: &[u8]) -> Option<Identity> {
    let mut at = 0;
    let actor = read_id(body, &mut at)?;
    if actor == 0 {
        return None;
    }
    let (nickname, end) = scan_nickname(&body[at..], &[0x07, 0x0F, 0x37])?;
    let tail = &body[at + end..];
    let server_id = tail.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let class_id = tail
        .get(2..6)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    Some(Identity {
        actor,
        nickname,
        server_id,
        class_id,
    })
}
