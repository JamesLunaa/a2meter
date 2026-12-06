//! NPC spawn/despawn, effects and party decoders, on hand-made bodies.

mod common;

use a2proto::{Message, decode, effects, frame, npc, party};
use common::Body;

/// Descriptor with no optional parts.
fn descriptor(b: Body, code: i32) -> Body {
    b.u8(0).i32(code)
}

/// State with no optional parts.
fn state(b: Body, hp: u64, max_hp: u64) -> Body {
    b.u16(0)
        .raw(&[0; 18])
        .u8(0)
        .var(hp)
        .var(max_hp)
        .raw(&[0; 24 + 28])
}

fn effect(b: Body, instance: u64, caster: Option<u64>, removing: bool) -> Body {
    let flags = u8::from(caster.is_some());
    let b = b.u8(flags).var(instance).i32(700).i64(30_000).i64(0);
    let b = match caster {
        Some(c) => b.var(c),
        None => b,
    };
    b.u8(1).bools(&[removing])
}

fn spawn_body(mask: u16, code: i32, hp: u64, tail: impl FnOnce(Body) -> Body) -> Vec<u8> {
    let b = Body::new().var(39_815).u16(mask);
    let b = state(descriptor(b, code), hp, 119_700);
    let b = effect(b.var(1), 9, Some(13_545), false); // one effect on the NPC
    tail(b).build()
}

#[test]
fn spawn_with_owner_and_enrage() {
    let body = spawn_body(0x10 | 0x4000, 2_400_032, 119_700, |b| {
        b.u32(13_545) // owner
            .var(0) // count × 6
            .i32(0)
            .var(0) // count × 4
            .i64(1_765_000_000_000)
    });
    let s = npc::spawn(&body).expect("parses");
    assert_eq!(
        (s.actor, s.mob_code, s.hp, s.max_hp),
        (39_815, 2_400_032, 119_700, 119_700)
    );
    assert_eq!(s.owner, Some(13_545));
    assert_eq!(s.enrage_at_ms, Some(1_765_000_000_000));
}

#[test]
fn spawn_rejects_bad_values() {
    let plain = |b: Body| b.var(0).i32(0).var(0);
    assert!(npc::spawn(&spawn_body(0, 2_400_032, 119_700, plain)).is_some());
    assert!(
        npc::spawn(&spawn_body(0, 1_000, 119_700, plain)).is_none(),
        "not a mob code"
    );
    assert!(
        npc::spawn(&spawn_body(0, 2_400_032, 200_000, plain)).is_none(),
        "hp > max"
    );
    let mut long = spawn_body(0, 2_400_032, 119_700, plain);
    long.push(0);
    assert!(npc::spawn(&long).is_none(), "trailing byte");
}

#[test]
fn spawn_with_stagger_state() {
    let body = spawn_body(0x200, 2_400_032, 5, |b| {
        b.var(0)
            .i32(0)
            .u8(0x01) // stagger flags
            .u8(2) // state
            .i32(10)
            .bools(&[false, true])
            .var(0)
    });
    assert_eq!(npc::spawn(&body).map(|s| s.hp), Some(5));
}

#[test]
fn despawn() {
    assert_eq!(
        npc::despawn(&Body::new().var(7).u8(0).u8(3).build()),
        Some(7)
    );
    assert_eq!(
        npc::despawn(&Body::new().var(7).u8(1).u8(3).u32(9).build()),
        Some(7)
    );
    assert_eq!(npc::despawn(&Body::new().var(7).u8(2).u8(3).build()), None);
}

#[test]
fn effect_list_and_single() {
    // three effects: bools packed across them
    let b = Body::new().var(13_545).var(3);
    let b = effect(b, 1, Some(13_545), false);
    let b = effect(b, 2, None, false);
    let b = effect(b, 3, Some(20), true);
    let list = effects::list(&b.build()).expect("list");
    assert!(!list.single);
    assert_eq!(
        list.effects
            .iter()
            .map(|e| (e.instance, e.caster, e.removing))
            .collect::<Vec<_>>(),
        vec![
            (1, Some(13_545), false),
            (2, None, false),
            (3, Some(20), true)
        ]
    );

    let one = effects::single(
        &effect(Body::new().var(5), 8, Some(6), false)
            .bools(&[true])
            .build(),
    )
    .expect("single");
    assert!(one.single);
    assert_eq!((one.target, one.effects[0].instance), (5, 8));
}

fn member(b: Body, slot: u8, actor: i32, name: &[u8]) -> Body {
    b.u8(0)
        .u8(slot)
        .i32(actor)
        .u16(2_509)
        .u16(0)
        .string(b"")
        .i64(1)
        .string(name)
        .i32(7)
        .var(900)
        .var(1_000)
        .raw(&[0; 24])
        .i64(0)
        .u32(0)
        .raw(&[0; 12])
        .bools(&[true, false, false])
        .raw(&[0; 12])
        .i64(0)
        .u8(0)
}

#[test]
fn party_list() {
    let b = Body::new().u8(0).i64(0).i64(0).u32(0).raw(&[0; 4]).var(3);
    let b = member(b, 1, 13_545, b"JJamess");
    let b = member(b, 2, 0, b"Faraway");
    let b = member(b, 9, 77, b"BadSlot"); // read, then skipped
    let members = party::list(&b.u8(0).build()).expect("list");
    assert_eq!(
        members
            .iter()
            .map(|m| (m.slot, m.actor, m.nickname.as_str(), m.online))
            .collect::<Vec<_>>(),
        vec![(1, 13_545, "JJamess", true), (2, 0, "Faraway", true)]
    );
    assert_eq!(
        (members[0].hp, members[0].max_hp, members[0].class_id),
        (900, 1_000, 7)
    );
}

#[test]
fn party_member_added_through_decode() {
    let body = member(Body::new(), 3, 42, b"Newbie").build();
    let mut out = Vec::new();
    decode(&frame::encode(0x0D92, None, &body), &mut out).unwrap();
    match &out[..] {
        [Message::PartyMemberAdded(m)] => assert_eq!((m.slot, m.actor), (3, 42)),
        other => panic!("{other:?}"),
    }
}
