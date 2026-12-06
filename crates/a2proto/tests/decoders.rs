mod common;

use a2proto::messages::{self, Outcome, special};
use common::{Body, damage_body};

#[test]
fn damage_critical_back_attack() {
    // mask: 0x2 (specials + position), 0x4 (amount)
    let body = damage_body(
        0x1234,
        0x0006,
        77,
        3,
        |b| b.bools(&[false; 6]).var(0).bools(&[false]).u8(1),
        Some(12_345),
        |b| b.u16(0),
    );
    let d = messages::damage(&body).expect("parses");
    assert_eq!((d.target, d.source, d.amount), (0x1234, 77, Some(12_345)));
    assert_eq!(d.skill_code, 10_010_000);
    assert_eq!((d.skill_effect_id, d.sequence), (5001, 42));
    assert!(d.is_critical() && d.is_back());
    assert_eq!(d.outcome(), Outcome::Hit);
    assert_eq!(d.total(), 12_345);
}

#[test]
fn damage_blocked_without_amount_is_a_hit() {
    let body = damage_body(
        5,
        0x0002,
        6,
        0,
        |b| {
            b.bools(&[true, false, false, false, false, false])
                .var(0)
                .bools(&[false])
                .u8(2)
        },
        None,
        |b| b.u16(0),
    );
    let d = messages::damage(&body).unwrap();
    assert!(d.has(special::BLOCK) && !d.has(special::PARRY));
    assert_eq!(d.position, 2);
    assert_eq!(d.outcome(), Outcome::Hit);
    assert_eq!(d.amount, None);
}

#[test]
fn damage_evade_and_nothing() {
    let evade = damage_body(5, 0, 6, 1, |b| b, None, |b| b.u16(0));
    assert_eq!(messages::damage(&evade).unwrap().outcome(), Outcome::Evaded);
    let nothing = damage_body(5, 0, 6, 0, |b| b, None, |b| b.u16(0));
    assert_eq!(
        messages::damage(&nothing).unwrap().outcome(),
        Outcome::Nothing
    );
}

#[test]
fn damage_bools_share_one_byte_across_fields() {
    // mask 0x2 | 0x10: six bools, varint, 7th bool (bit 6), position, ..., field-14 bool (bit 7)
    let body = damage_body(
        5,
        0x0016,
        6,
        0,
        |b| {
            b.bools(&[false, false, true, false, false, false])
                .var(300)
                .bools(&[true])
                .u8(0)
        },
        Some(10),
        |b| b.bools(&[true]).u16(0),
    );
    let d = messages::damage(&body).unwrap();
    assert!(d.has(special::PERFECT));
    assert!(d.has(special::PERFECT_BLOCK));
    assert!(d.has(0x80));
    assert_eq!(d.restoration_hp, 300);
}

#[test]
fn damage_additional_hits_and_heals() {
    let body = damage_body(
        5,
        0x0624,
        6,
        0,
        |b| b,
        Some(100),
        |b| b.var(2).var(50).var(25).u16(9).var(30).var(7),
    );
    let d = messages::damage(&body).unwrap();
    assert_eq!(d.additional_hits, vec![50, 25]);
    assert_eq!(d.total(), 100);
    assert_eq!((d.loop_value, d.drain_heal, d.regen_heal), (9, 30, 7));
}

#[test]
fn damage_every_optional_field() {
    let mask = 0x3FFF;
    let body = damage_body(
        5,
        mask,
        6,
        3,
        |b| b.bools(&[false; 6]).var(0).bools(&[false]).u8(1),
        Some(999),
        |b| {
            b.u32(0) // 0x8
                .bools(&[false]) // 0x10 (continues the bool byte)
                .var(1)
                .var(11) // 0x20 one extra hit
                .var(2)
                .raw(&[0; 8]) // 0x40
                .u8(0) // 0x80
                .var(1)
                .raw(&[0; 4]) // 0x100
                .u16(0)
                .var(1) // 0x200
                .var(2) // 0x400
                .u32(0) // 0x800
                .bools(&[true]) // 0x1000: a fresh byte (previous one has 8 bits used)
                .u32(0) // 0x2000
        },
    );
    let d = messages::damage(&body).expect("all optional fields");
    assert_eq!((d.total(), d.additional_hits.clone()), (999, vec![11]));
    assert_eq!((d.drain_heal, d.regen_heal), (1, 2));
}

#[test]
fn damage_rejects_bad_input() {
    let ok = damage_body(5, 0x0004, 6, 0, |b| b, Some(1), |b| b.u16(0));
    assert!(messages::damage(&ok).is_some());
    let mut trailing = ok.clone();
    trailing.push(0);
    assert!(messages::damage(&trailing).is_none());
    assert!(messages::damage(&ok[..ok.len() - 1]).is_none());
    let high_mask = damage_body(5, 0x4004, 6, 0, |b| b, Some(1), |b| b.u16(0));
    assert!(messages::damage(&high_mask).is_none());
    let no_target = damage_body(0, 0x0004, 6, 0, |b| b, Some(1), |b| b.u16(0));
    assert!(messages::damage(&no_target).is_none());
}

#[test]
fn ticks() {
    let dmg = Body::new()
        .var(5)
        .u8(0x0A)
        .var(6)
        .var(0)
        .u32(77)
        .var(500)
        .u32(123)
        .build();
    let t = messages::tick(&dmg).unwrap();
    assert!(t.is_amount_mode() && !t.is_attempt());
    assert_eq!((t.value(), t.skill_code, t.attacker()), (500, Some(123), 6));

    let remaining = Body::new()
        .var(5)
        .u8(0x01)
        .var(6)
        .var(0)
        .u32(77)
        .var(300)
        .build();
    assert_eq!(messages::tick(&remaining).unwrap().value(), 300);

    let summon = Body::new()
        .var(5)
        .u8(0x30)
        .var(6)
        .var(0)
        .u32(77)
        .var(999)
        .u32(0)
        .build();
    let t = messages::tick(&summon).unwrap();
    assert!(t.is_attempt());
    assert_eq!(t.attacker(), 999);

    let bad = Body::new().var(5).u8(0x80).var(6).var(0).u32(77).build();
    assert!(messages::tick(&bad).is_none());
}

#[test]
fn points() {
    let body = Body::new()
        .var(42)
        .u8(0x03)
        .var(2)
        .u8(1)
        .i32(100)
        .u8(8)
        .i32(200)
        .var(2)
        .u8(0)
        .i64(5000)
        .u8(7)
        .i64(9000)
        .build();
    let p = messages::points(&body).unwrap();
    assert_eq!(
        (p.actor, p.hp, p.max_hp, p.mp, p.max_mp),
        (42, Some(5000), Some(9000), Some(100), Some(200))
    );
    let hp_only = Body::new().var(42).u8(0x02).var(1).u8(0).i64(0).build();
    assert_eq!(messages::points(&hp_only).unwrap().hp, Some(0));
    let bad_mask = Body::new().var(42).u8(0x04).build();
    assert!(messages::points(&bad_mask).is_none());
}

#[test]
fn death() {
    let body = Body::new()
        .var(100)
        .u32(0)
        .var(200)
        .u16(1001)
        .string(b"Killer\0")
        .string(b"")
        .u16(0)
        .var(0)
        .u32(0)
        .u8(0)
        .u8(0)
        .build();
    let d = messages::death(&body).unwrap();
    assert_eq!(
        (d.dead, d.killer, d.server_id, d.name.as_str()),
        (100, 200, 1001, "Killer")
    );
    let mut trailing = body.clone();
    trailing.push(1);
    assert!(messages::death(&trailing).is_none());
}

#[test]
fn combat_toggle() {
    let end = Body::new()
        .var(9)
        .u8(0x01)
        .u8(0)
        .i64(1_765_000_000_000)
        .build();
    let t = messages::combat_toggle(&end).unwrap();
    assert!(t.ended);
    assert_eq!(t.enrage_at_ms, Some(1_765_000_000_000));
    let start = Body::new().var(9).u8(0).u8(1).build();
    assert!(!messages::combat_toggle(&start).unwrap().ended);
}

#[test]
fn identities() {
    let other = Body::new()
        .var(555)
        .var(1)
        .var(2)
        .u8(0)
        .u8(0x07)
        .string("Bob".as_bytes())
        .raw(&[1, 2, 3])
        .build();
    let id = messages::other_identity(&other).unwrap();
    assert_eq!((id.actor, id.nickname.as_str()), (555, "Bob"));

    let own = Body::new()
        .var(42)
        .u8(0x0F)
        .string("하늘".as_bytes())
        .u16(1001)
        .u32(7)
        .build();
    let id = messages::own_identity(&own).unwrap();
    assert_eq!(
        (id.actor, id.nickname.as_str(), id.server_id, id.class_id),
        (42, "하늘", Some(1001), Some(7))
    );

    let digits = Body::new()
        .var(555)
        .var(1)
        .var(2)
        .u8(0x37)
        .string(b"12345")
        .raw(&[0; 3])
        .build();
    assert!(messages::other_identity(&digits).is_none());
    let no_marker = Body::new().var(555).var(1).var(2).raw(&[0; 12]).build();
    assert!(messages::other_identity(&no_marker).is_none());
}
