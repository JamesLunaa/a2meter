//! NPC spawn (`0x4136`) and despawn (`0x4236`). Layouts: docs/PROTOCOL.md.

use crate::effects;
use crate::wire::Reader;

/// `0x4136`: an NPC (monster, boss, summon, pet) came into view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcSpawn {
    pub actor: u32,
    /// Stable across spawns, unlike the actor id.
    pub mob_code: u32,
    pub hp: u64,
    pub max_hp: u64,
    /// The player (or NPC) that owns this one, for summons and pets.
    pub owner: Option<u32>,
    pub enrage_at_ms: Option<i64>,
}

const MOB_CODES: std::ops::RangeInclusive<i32> = 2_000_000..=2_999_999;

/// Descriptor: returns the mob code.
fn descriptor(r: &mut Reader) -> Option<i32> {
    let flags = r.u8();
    if flags & 0xE0 != 0 {
        return None;
    }
    if flags & 0x01 != 0 {
        r.string_bytes();
    }
    let code = r.i32();
    if flags & 0x02 != 0 {
        r.u8();
    }
    if flags & 0x04 != 0 {
        r.u8();
    }
    if flags & 0x08 != 0 {
        r.skip(5);
    }
    if flags & 0x10 != 0 {
        r.u8();
    }
    Some(code)
}

/// State: returns (HP, max HP).
fn state(r: &mut Reader) -> (u64, u64) {
    let t = r.u16();
    r.skip(18);
    for (bit, n) in [
        (0x01, 12),
        (0x02, 4),
        (0x04, 2),
        (0x08, 12),
        (0x10, 12),
        (0x20, 4),
    ] {
        if t & bit != 0 {
            r.skip(n);
        }
    }
    r.u8();
    let hp = r.v64();
    let max_hp = r.v64();
    r.skip(6 * 4 + 28);
    for (bit, n) in [(0x40, 1), (0x80, 4), (0x100, 1), (0x200, 1)] {
        if t & bit != 0 {
            r.skip(n);
        }
    }
    if t & 0x400 != 0 {
        r.v32();
    }
    for (bit, n) in [
        (0x800, 4),
        (0x1000, 4),
        (0x2000, 1),
        (0x4000, 4),
        (0x8000, 4),
    ] {
        if t & bit != 0 {
            r.skip(n);
        }
    }
    (hp, max_hp)
}

fn stagger(r: &mut Reader) -> Option<()> {
    let flags = r.u8();
    if flags & 0xC0 != 0 || r.u8() > 4 {
        return None;
    }
    for (bit, n) in [(0x01, 4), (0x02, 4), (0x04, 4), (0x08, 8), (0x10, 8)] {
        if flags & bit != 0 {
            r.skip(n);
        }
    }
    r.bool();
    if flags & 0x20 != 0 {
        r.i64();
    }
    r.bool();
    Some(())
}

pub fn spawn(body: &[u8]) -> Option<NpcSpawn> {
    let mut r = Reader::new(body);
    let actor = r.id();
    let s = r.u16();
    let mob_code = descriptor(&mut r)?;
    let (hp, max_hp) = state(&mut r);
    for _ in 0..r.count(effects::MIN_EFFECT) {
        effects::effect(&mut r)?;
    }
    for bit in [0x01, 0x02, 0x04] {
        if s & bit != 0 {
            r.u8();
        }
    }
    if s & 0x08 != 0 {
        r.bool();
    }
    let owner = (s & 0x10 != 0).then(|| r.u32());
    if s & 0x20 != 0 {
        descriptor(&mut r)?;
    }
    if s & 0x40 != 0 {
        r.i64();
        r.string_bytes();
        r.u16();
        r.u8();
        r.i32();
        r.i64();
        r.u16();
        r.string_bytes();
    }
    let n = r.count(6);
    r.skip(n * 6);
    r.i32();
    if s & 0x80 != 0 {
        r.i64();
    }
    if s & 0x100 != 0 {
        r.i32();
    }
    if s & 0x200 != 0 {
        stagger(&mut r)?;
    }
    for (bit, n) in [(0x400, 9), (0x800, 8), (0x1000, 4), (0x2000, 4)] {
        if s & bit != 0 {
            r.skip(n);
        }
    }
    let n = r.count(4);
    r.skip(n * 4);
    let enrage_at_ms = (s & 0x4000 != 0).then(|| r.i64());
    if s & 0x8000 != 0 {
        r.u32();
    }
    r.finish()?;

    let owner = owner.filter(|&o| o != 0);
    let valid = actor > 0
        && MOB_CODES.contains(&mob_code)
        && hp <= max_hp
        && owner.is_none_or(|o| o != actor && o <= i32::MAX as u32);
    valid.then_some(NpcSpawn {
        actor,
        mob_code: mob_code as u32,
        hp,
        max_hp,
        owner,
        enrage_at_ms,
    })
}

/// `0x4236`: an NPC left view (died, despawned or out of range). Returns its actor id.
pub fn despawn(body: &[u8]) -> Option<u32> {
    let mut r = Reader::new(body);
    let actor = r.id();
    let flags = r.u8();
    if flags & !0x01 != 0 {
        return None;
    }
    r.u8(); // reason
    if flags & 0x01 != 0 {
        r.u32();
    }
    r.finish()?;
    (actor > 0).then_some(actor)
}
