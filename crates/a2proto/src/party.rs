//! Party list (`0x0092`) and party member added (`0x0D92`). Layouts: docs/PROTOCOL.md.

use crate::wire::Reader;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyMember {
    /// 1–6.
    pub slot: u8,
    /// 0 when the member isn't nearby.
    pub actor: u32,
    pub server_id: u16,
    pub nickname: String,
    pub class_id: i32,
    pub hp: u64,
    pub max_hp: u64,
    pub online: bool,
}

const MAX_MEMBERS: usize = 6;
const MAX_NAME: usize = 72;

/// Reads one member. `None` if the layout breaks; `Some(None)` if it reads fine but the
/// values aren't a real member (skipped without rejecting the list).
fn member(r: &mut Reader) -> Option<Option<PartyMember>> {
    let m = r.u8();
    if m & 0xF8 != 0 {
        return None;
    }
    let slot = r.u8();
    let actor = r.i32();
    let server_id = r.u16();
    r.u16();
    r.string_bytes();
    r.i64(); // member id
    let name = r.string_bytes();
    let class_id = r.i32();
    let hp = r.v64();
    let max_hp = r.v64();
    r.skip(24);
    r.i64();
    r.u32();
    r.skip(12);
    let online = r.bool();
    if m & 0x01 != 0 {
        r.string_bytes();
    }
    if m & 0x02 != 0 {
        r.u32();
    }
    r.skip(12);
    r.bool();
    r.bool();
    if m & 0x04 != 0 {
        for _ in 0..r.count(6) {
            let f = r.u8();
            if f & !0x01 != 0 {
                return None;
            }
            r.u32();
            r.u8();
            if f & 0x01 != 0 {
                r.v32();
            }
        }
    }
    r.i64();
    r.u8();

    let nickname = std::str::from_utf8(name)
        .unwrap_or("")
        .trim_end_matches('\0');
    let valid = (1..=6).contains(&slot)
        && actor >= 0
        && (1..=MAX_NAME).contains(&nickname.len())
        && !nickname.chars().any(char::is_control);
    Some(valid.then(|| PartyMember {
        slot,
        actor: actor as u32,
        server_id,
        nickname: nickname.to_owned(),
        class_id,
        hp,
        max_hp,
        online,
    }))
}

/// `0x0092`: the whole party.
pub fn list(body: &[u8]) -> Option<Vec<PartyMember>> {
    let mut r = Reader::new(body);
    let p = r.u8();
    if p & 0xE0 != 0 {
        return None;
    }
    r.i64();
    r.i64();
    r.u32();
    r.skip(4);
    if p & 0x01 != 0 {
        let f = r.u8();
        if f & !0x01 != 0 {
            return None;
        }
        r.u32();
        if f & 0x01 != 0 {
            r.u32();
        }
        r.u32();
    }
    if p & 0x02 != 0 {
        for _ in 0..r.count(7) {
            let f = r.u8();
            if f & !0x01 != 0 {
                return None;
            }
            r.u8();
            r.u32();
            r.string_bytes();
            if f & 0x01 != 0 {
                r.u32();
            }
        }
    }
    if p & 0x04 != 0 {
        for _ in 0..r.count(17) {
            r.skip(17);
            r.bool();
        }
    }
    if p & 0x08 != 0 {
        for _ in 0..r.count(24) {
            r.u8();
            r.v32();
            r.string_bytes();
            r.u32();
            r.string_bytes();
            r.i64();
            r.u32();
            r.skip(4);
        }
    }
    let n = r.count(1);
    if n > MAX_MEMBERS {
        return None;
    }
    let members = (0..n)
        .map(|_| member(&mut r))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    if p & 0x10 != 0 {
        for _ in 0..r.count(35) {
            let f = r.u8();
            if f & !0x01 != 0 {
                return None;
            }
            r.u8();
            r.string_bytes();
            r.u32();
            r.skip(12);
            r.i64();
            r.i64();
            if f & 0x01 != 0 {
                let k = r.count(8);
                r.skip(k * 8);
            }
        }
    }
    r.u8();
    r.finish()?;
    Some(members)
}

/// `0x0D92`: one member joined.
pub fn added(body: &[u8]) -> Option<PartyMember> {
    let mut r = Reader::new(body);
    let m = member(&mut r)?;
    r.finish()?;
    m
}
