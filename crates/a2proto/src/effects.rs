//! Effects (buffs and debuffs) on an actor: `0x2A38` (full list) and `0x2B38` (one
//! change). Layouts: docs/PROTOCOL.md.

use crate::wire::Reader;

/// Smallest possible effect, in bytes (for bounding counts).
pub(crate) const MIN_EFFECT: usize = 23;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effect {
    /// Identifies one application of the effect; a refresh keeps it.
    pub instance: u32,
    pub code: i32,
    pub duration_ms: i64,
    pub expires_at_ms: i64,
    pub caster: Option<u32>,
    pub level: u8,
    pub source_skill: Option<u32>,
    pub removing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effects {
    pub target: u32,
    /// `true` for `0x2B38` (a single effect changed), `false` for the full list.
    pub single: bool,
    pub effects: Vec<Effect>,
}

pub(crate) fn effect(r: &mut Reader) -> Option<Effect> {
    let flags = r.u8();
    if flags & 0xE0 != 0 {
        return None;
    }
    let instance = r.id();
    let code = r.i32();
    let duration_ms = r.i64();
    let expires_at_ms = r.i64();
    let caster = (flags & 0x01 != 0).then(|| r.id());
    let level = r.u8();
    let source_skill = (flags & 0x02 != 0).then(|| r.u32());
    let removing = r.bool();
    if flags & 0x04 != 0 {
        r.v32();
    }
    if flags & 0x08 != 0 {
        r.i32();
    }
    if flags & 0x10 != 0 {
        r.skip(12);
    }
    Some(Effect {
        instance,
        code,
        duration_ms,
        expires_at_ms,
        caster: caster.filter(|&c| c > 0),
        level,
        source_skill,
        removing,
    })
}

/// `0x2A38`: every effect on a target.
pub fn list(body: &[u8]) -> Option<Effects> {
    let mut r = Reader::new(body);
    let target = r.id();
    let effects = (0..r.count(MIN_EFFECT))
        .map(|_| effect(&mut r))
        .collect::<Option<Vec<_>>>()?;
    r.finish()?;
    (target > 0).then_some(Effects {
        target,
        single: false,
        effects,
    })
}

/// `0x2B38`: one effect on a target changed.
pub fn single(body: &[u8]) -> Option<Effects> {
    let mut r = Reader::new(body);
    let target = r.id();
    let e = effect(&mut r)?;
    r.bool();
    r.finish()?;
    (target > 0).then_some(Effects {
        target,
        single: true,
        effects: vec![e],
    })
}
