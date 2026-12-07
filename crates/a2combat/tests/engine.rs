use std::collections::HashMap;

use a2combat::{Config, EncounterSummary, Engine, PlayerRow};
use a2proto::messages::special;
use a2proto::{
    CombatToggle, Damage, Death, Effect, Effects, Identity, Message, NpcSpawn, PartyMember, Points,
    Tick,
};

const ME: u32 = 1;
const ALLY: u32 = 2;
const HEALER: u32 = 3;
const MOB: u32 = 100;

fn hit(
    source: u32,
    target: u32,
    amount: Option<u64>,
    hit_type: u8,
    position: u8,
    special: u16,
) -> Message {
    Message::Damage(Damage {
        target,
        source,
        mask: 0,
        skill_code: 0,
        action_uid: 0,
        hit_type,
        special,
        position,
        restoration_hp: 0,
        skill_effect_id: 0,
        sequence: 0,
        amount,
        additional_hits: Vec::new(),
        loop_value: 0,
        drain_heal: 0,
        regen_heal: 0,
    })
}

fn dmg(source: u32, target: u32, amount: u64) -> Message {
    hit(source, target, Some(amount), 0, 0, 0)
}

fn hp(actor: u32, hp: i64) -> Message {
    Message::Points(Points {
        actor,
        hp: Some(hp),
        ..Points::default()
    })
}

fn me(engine: &mut Engine) {
    engine.handle(
        0,
        &Message::OwnIdentity(Identity {
            actor: ME,
            nickname: "Me".into(),
            server_id: None,
            class_id: None,
        }),
    );
}

fn player(engine: &mut Engine, id: u32, name: &str) {
    engine.handle(
        0,
        &Message::OtherIdentity(Identity {
            actor: id,
            nickname: name.into(),
            server_id: None,
            class_id: None,
        }),
    );
}

fn row<'a>(s: &'a EncounterSummary, name: &str) -> &'a PlayerRow {
    s.players
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no row {name}: {:?}", s.players))
}

fn finish(mut engine: Engine) -> Vec<EncounterSummary> {
    engine.close();
    engine.finished().to_vec()
}

#[test]
fn damage_share_and_hit_rates() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    player(&mut e, ALLY, "Ally");
    e.handle(1_000, &hit(ME, MOB, Some(1_000), 3, 0, 0)); // crit
    e.handle(2_000, &hit(ALLY, MOB, Some(500), 0, 1, special::PERFECT)); // back + perfect
    e.handle(3_000, &hit(ME, MOB, None, 1, 0, 0)); // evaded
    e.handle(5_000, &hit(ME, MOB, Some(0), 0, 0, special::BLOCK)); // blocked, no damage
    let s = &finish(e)[0];

    assert_eq!(s.total_damage, 1_500);
    assert_eq!(s.duration_s, 4.0);
    assert_eq!(s.main_target.as_deref(), Some("#100"));
    let m = row(s, "Me");
    assert!(m.is_self);
    assert_eq!((m.damage, m.hits, m.attempts), (1_000, 2, 3));
    assert!((m.share - 2.0 / 3.0).abs() < 1e-9);
    assert_eq!(m.dps, 250.0);
    assert_eq!((m.critical_rate, m.evade_rate), (0.5, 1.0 / 3.0));
    assert!((m.block_rate - 1.0 / 3.0).abs() < 1e-9);
    let a = row(s, "Ally");
    assert_eq!((a.back_rate, a.perfect_rate), (1.0, 1.0));
    assert_eq!(s.players[0].name, "Me"); // sorted by damage
}

#[test]
fn additional_hits_are_not_added_to_damage() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    let mut multi = hit(ME, MOB, Some(6_094), 3, 0, 0);
    if let Message::Damage(d) = &mut multi {
        d.additional_hits = vec![135, 135, 135];
    }
    e.handle(1_000, &multi);
    let s = &finish(e)[0];
    assert_eq!((s.total_damage, row(s, "Me").hits), (6_094, 1));
}

#[test]
fn idle_timeout_splits_encounters() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 10));
    e.handle(5_000, &dmg(ME, MOB, 10));
    e.handle(30_000, &dmg(ME, 101, 7));
    assert_eq!(e.finished().len(), 1);
    assert_eq!(e.current().unwrap().total_damage, 7);
    let all = finish(e);
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].total_damage, all[0].duration_s), (20, 5.0));
    assert!(all[0].finished);
}

#[test]
fn effective_healing_from_hp_changes() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &hp(ME, 1_000));
    e.handle(100, &dmg(ME, MOB, 50)); // start combat, MOB is an enemy
    e.handle(200, &dmg(MOB, ME, 300));
    e.handle(300, &hp(ME, 700));
    e.handle(400, &dmg(HEALER, ME, 500)); // unknown source → heal candidate
    e.handle(500, &hp(ME, 1_000)); // +300 → 300 effective, 200 overheal
    let s = e.current().unwrap();
    let h = row(&s, "#3");
    assert_eq!((h.heal_raw, h.heal_effective, h.overheal), (500, 300, 200));
    assert_eq!(h.heals_given[0].name, "Me");
    assert_eq!(h.heals_given[0].effective, 300);
    assert_eq!(row(&s, "Me").damage_taken, 300);
}

#[test]
fn heal_with_damage_in_between_and_hp_first() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 1));
    e.handle(0, &hp(ME, 500));
    // healer heals 400 while the mob hits for 200: HP 500 → 700, effective 400
    e.handle(100, &dmg(HEALER, ME, 400));
    e.handle(150, &dmg(MOB, ME, 200));
    e.handle(200, &hp(ME, 700));
    // HP update arrives before the heal event
    e.handle(1_000, &hp(ME, 800));
    e.handle(1_100, &dmg(HEALER, ME, 150));
    let s = e.current().unwrap();
    let h = row(&s, "#3");
    assert_eq!((h.heal_raw, h.heal_effective), (550, 500));
}

#[test]
fn heal_on_full_hp_is_overheal() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 1));
    e.handle(0, &hp(ME, 1_000));
    e.handle(100, &dmg(HEALER, ME, 200)); // unknown source → candidate
    e.handle(150, &hp(ME, 1_100)); // +100: 100 effective, and the healer becomes an ally
    e.handle(200, &dmg(HEALER, ME, 300)); // no HP update follows
    e.handle(5_000, &dmg(ME, MOB, 1)); // time passes, candidate expires
    let s = e.current().unwrap();
    let h = row(&s, "#3");
    assert_eq!((h.heal_raw, h.heal_effective), (500, 100));
}

#[test]
fn unknown_source_lowering_hp_is_an_enemy() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 1));
    e.handle(0, &hp(ME, 1_000));
    e.handle(100, &dmg(200, ME, 150)); // add from another mob nobody hit yet
    e.handle(200, &hp(ME, 850));
    let s = e.current().unwrap();
    assert_eq!(row(&s, "Me").damage_taken, 150);
    assert!(s.players.iter().all(|p| p.id != 200));
}

#[test]
fn deaths_with_killer_and_last_hits() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 1));
    e.handle(100, &dmg(MOB, ME, 40));
    e.handle(200, &dmg(MOB, ME, 60));
    e.handle(300, &hp(ME, 0));
    e.handle(
        400,
        &Message::Death(Death {
            dead: ME,
            killer: MOB,
            server_id: 1,
            name: "Big Boss".into(),
        }),
    );
    let s = e.current().unwrap();
    assert_eq!(s.deaths.len(), 1);
    let d = &s.deaths[0];
    assert_eq!(
        (d.name.as_str(), d.killer, d.killer_name.as_deref()),
        ("Me", Some(MOB), Some("Big Boss"))
    );
    assert_eq!(
        d.last_hits.iter().map(|h| h.amount).collect::<Vec<_>>(),
        vec![40, 60]
    );
    assert_eq!(row(&s, "Me").deaths, 1);
    // enemy deaths are not listed; the main target dying ends the fight
    e.handle(
        500,
        &Message::Death(Death {
            dead: MOB,
            killer: ME,
            server_id: 1,
            name: String::new(),
        }),
    );
    assert!(e.current().is_none());
    assert_eq!(e.finished()[0].deaths.len(), 1);
}

#[test]
fn ticks_and_summons() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    let tick = |source, target, mode, amount, real| {
        Message::Tick(Tick {
            target,
            source,
            mode,
            switch_value: 0,
            effect_id: 1,
            remaining: None,
            amount,
            skill_code: None,
            real_source: real,
            reflection_skill: None,
        })
    };
    e.handle(0, &dmg(ME, MOB, 100));
    e.handle(100, &tick(ME, MOB, 0x02, Some(25), None));
    e.handle(200, &tick(ME, MOB, 0x38, None, None)); // attempt: ignored
    e.handle(300, &tick(555, MOB, 0x30, Some(10), Some(ME))); // attempt mode → ignored too
    e.handle(400, &tick(555, MOB, 0x12, Some(40), Some(ME))); // summon tick: source 555 hits our enemy
    let s = e.current().unwrap();
    assert_eq!(row(&s, "Me").damage, 125);
    assert_eq!(row(&s, "#555").damage, 40);
}

#[test]
fn combat_end_for_main_target_closes() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 100));
    e.handle(100, &dmg(ME, 101, 5));
    e.handle(
        200,
        &Message::CombatToggle(CombatToggle {
            target: 101,
            ended: true,
            enrage_at_ms: None,
        }),
    );
    assert!(e.current().is_some());
    e.handle(
        300,
        &Message::CombatToggle(CombatToggle {
            target: MOB,
            ended: true,
            enrage_at_ms: None,
        }),
    );
    assert!(e.current().is_none());
    assert_eq!(e.finished().len(), 1);
}

#[test]
fn without_own_identity_first_attacker_is_seeded() {
    let mut e = Engine::new(Config::default());
    e.handle(0, &dmg(7, MOB, 100));
    e.handle(100, &dmg(8, MOB, 50)); // hits the same enemy → ally
    let s = e.current().unwrap();
    assert_eq!(s.players.len(), 2);
    assert_eq!(s.total_damage, 150);
}

#[test]
fn player_healing_a_full_hp_target_stays_an_ally() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    player(&mut e, HEALER, "Healer");
    e.handle(0, &dmg(ME, MOB, 1));
    e.handle(0, &hp(ME, 1_000));
    e.handle(100, &dmg(HEALER, ME, 300));
    e.handle(150, &hp(ME, 1_000)); // full HP: no change
    e.handle(200, &dmg(MOB, ME, 100));
    e.handle(250, &hp(ME, 900));
    e.handle(300, &dmg(HEALER, ME, 300));
    e.handle(350, &hp(ME, 1_000)); // +100
    let s = e.current().unwrap();
    let h = row(&s, "Healer");
    assert_eq!(
        (h.heal_raw, h.heal_effective, h.damage_taken),
        (600, 100, 0)
    );
    assert_eq!(row(&s, "Me").damage_taken, 100);
}

#[test]
fn unknown_source_damage_is_not_counted_twice() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &dmg(ME, MOB, 1));
    e.handle(0, &hp(ME, 1_000));
    e.handle(100, &dmg(200, ME, 150));
    e.handle(200, &hp(ME, 850));
    e.handle(300, &dmg(HEALER, ME, 100));
    e.handle(400, &hp(ME, 950)); // the earlier 150 must not be added back again
    let s = e.current().unwrap();
    assert_eq!(row(&s, "#3").heal_effective, 100);
    assert_eq!(row(&s, "Me").damage_taken, 150);
}

fn spawn(actor: u32, mob_code: u32, owner: Option<u32>) -> Message {
    Message::NpcSpawn(NpcSpawn {
        actor,
        mob_code,
        hp: 1_000,
        max_hp: 1_000,
        owner,
        enrage_at_ms: None,
    })
}

fn party_member(slot: u8, actor: u32, name: &str) -> PartyMember {
    PartyMember {
        slot,
        actor,
        server_id: 1,
        nickname: name.into(),
        class_id: 1,
        hp: 100,
        max_hp: 100,
        online: true,
    }
}

fn buff(target: u32, instance: u32, caster: u32, duration_ms: i64, single: bool) -> Message {
    Message::Effects(Effects {
        target,
        single,
        effects: vec![Effect {
            instance,
            code: 1,
            duration_ms,
            expires_at_ms: 0,
            caster: Some(caster),
            level: 1,
            source_skill: None,
            removing: false,
        }],
    })
}

#[test]
fn npcs_are_named_by_mob_code() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &spawn(MOB, 2_400_032, None));
    e.handle(10, &dmg(ME, MOB, 50));
    let s = e.current().unwrap();
    assert_eq!(s.main_target.as_deref(), Some("NPC 2400032"));
    assert_eq!((s.main_target_code, s.pvp), (Some(2_400_032), false));

    e.set_npc_names([(2_400_032, "Training Scarecrow".to_owned())].into());
    assert_eq!(
        e.current().unwrap().main_target.as_deref(),
        Some("Training Scarecrow")
    );

    e.close();
    e.set_npc_names(Default::default());
    assert_eq!(
        e.finished()[0].main_target.as_deref(),
        Some("NPC 2400032"),
        "finished fights follow renames"
    );
}

#[test]
fn summon_damage_counts_for_its_owner() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &spawn(500, 2_100_000, Some(ME)));
    e.handle(10, &dmg(ME, MOB, 100));
    e.handle(20, &dmg(500, MOB, 30));
    let s = finish(e);
    assert_eq!(s[0].players.len(), 1);
    assert_eq!(row(&s[0], "Me").damage, 130);
}

#[test]
fn party_members_are_listed_and_never_enemies() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(
        0,
        &Message::PartyList(vec![
            party_member(1, ME, "Me"),
            party_member(2, ALLY, "Ally"),
            party_member(3, 0, "Faraway"),
        ]),
    );
    e.handle(10, &dmg(ME, MOB, 100));
    // a stranger hits the same mob: kept, but not in the party
    e.handle(20, &dmg(77, MOB, 10));
    let s = finish(e);
    let ally = row(&s[0], "Ally");
    assert!(ally.in_party && ally.damage == 0, "{ally:?}");
    assert!(row(&s[0], "Me").in_party);
    assert!(!row(&s[0], "#77").in_party);
    assert!(s[0].players.iter().all(|p| p.name != "Faraway"));
}

#[test]
fn buffs_given_count_new_buffs_on_other_allies() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &Message::PartyList(vec![party_member(2, ALLY, "Ally")]));
    e.handle(10, &dmg(ME, MOB, 100));
    e.handle(20, &buff(ALLY, 1, ME, 30_000, false)); // new
    e.handle(30, &buff(ALLY, 1, ME, 30_000, false)); // same instance in the next full list
    e.handle(40, &buff(ALLY, 2, ME, 30_000, true)); // another one
    e.handle(50, &buff(ALLY, 3, ME, -1, true)); // permanent aura: not counted
    e.handle(60, &buff(ME, 4, ME, 30_000, true)); // on yourself: not counted
    e.handle(70, &buff(MOB, 5, ME, 30_000, true)); // debuff on the enemy: not counted
    let s = finish(e);
    let me = row(&s[0], "Me");
    assert_eq!(me.buffs_given, 2);
    assert_eq!(me.buffs_given_to[0].name, "Ally");
    assert_eq!(s[0].end_ms, 10, "buffs don't extend the fight");
}

#[test]
fn an_npc_hit_by_another_npc_stays_an_enemy() {
    // a boss hitting its own add used to make the add an "ally", turning the party's
    // damage on it into overheal
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &spawn(MOB, 2_300_310, None));
    e.handle(0, &spawn(101, 2_300_311, None));
    e.handle(10, &dmg(MOB, 101, 500));
    e.handle(20, &dmg(ME, 101, 1_000));
    e.handle(30, &hp(101, 9_000));
    e.handle(40, &dmg(ME, 101, 1_000));
    let s = finish(e);
    assert_eq!(s[0].players.len(), 1, "{:?}", s[0].players);
    let me = row(&s[0], "Me");
    assert_eq!((me.damage, me.overheal), (2_000, 0));
    assert_eq!(s[0].main_target.as_deref(), Some("NPC 2300311"));
}

#[test]
fn party_is_matched_by_name_after_a_zone_change() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    // list sent before the zone change, with old ids (yours included)
    e.handle(
        0,
        &Message::PartyList(vec![party_member(1, ME, "Me"), party_member(2, 0, "Ally")]),
    );
    let new_me = 50;
    e.handle(
        100,
        &Message::OwnIdentity(Identity {
            actor: new_me,
            nickname: "Me".into(),
            server_id: None,
            class_id: None,
        }),
    );
    player(&mut e, 60, "Ally");
    e.handle(200, &spawn(MOB, 2_300_310, None));
    e.handle(210, &dmg(new_me, MOB, 100));
    let s = finish(e);
    let names: Vec<&str> = s[0].players.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Me", "Ally"],
        "one row for you, the ally by name"
    );
    assert!(row(&s[0], "Ally").in_party);
}

#[test]
fn a_missed_own_identity_is_recovered_from_the_party_list() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    // the zone changed but its identity message was never seen: you fight under a new id
    let new_me = 50;
    e.handle(200, &spawn(MOB, 2_300_310, None));
    e.handle(210, &dmg(new_me, MOB, 100));
    e.handle(
        220,
        &Message::PartyList(vec![
            party_member(1, new_me, "Me"),
            party_member(2, 0, "Ally"),
        ]),
    );
    assert_eq!(e.self_id(), Some(new_me));
    let s = finish(e);
    let you = row(&s[0], "Me");
    assert!(you.is_self);
    assert_eq!(you.damage, 100);
}

#[test]
fn a_party_list_with_an_idle_id_of_yours_does_not_move_you() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(200, &spawn(MOB, 2_300_310, None));
    e.handle(210, &dmg(ME, MOB, 100));
    // an id of yours that isn't fighting (e.g. a list from another zone)
    e.handle(220, &Message::PartyList(vec![party_member(1, 50, "Me")]));
    assert_eq!(e.self_id(), Some(ME));
}

#[test]
fn a_summon_acting_before_its_spawn_moves_to_its_owner() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &spawn(MOB, 2_300_310, None));
    e.handle(10, &dmg(ME, MOB, 100));
    e.handle(20, &dmg(500, MOB, 30)); // unknown actor so far
    e.handle(30, &spawn(500, 2_920_740, Some(ME)));
    e.handle(40, &dmg(500, MOB, 20));
    let s = finish(e);
    assert_eq!(s[0].players.len(), 1, "{:?}", s[0].players);
    assert_eq!(row(&s[0], "Me").damage, 150);
}

#[test]
fn summon_deaths_are_not_listed() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &spawn(MOB, 2_300_310, None));
    e.handle(0, &spawn(500, 2_920_650, Some(ME)));
    e.handle(10, &dmg(ME, MOB, 100));
    e.handle(20, &dmg(MOB, 500, 50));
    e.handle(
        30,
        &Message::Death(Death {
            dead: 500,
            killer: MOB,
            server_id: 0,
            name: String::new(),
        }),
    );
    assert!(finish(e)[0].deaths.is_empty());
}

#[test]
fn paused_counting_ignores_combat_but_follows_names() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    e.handle(0, &spawn(MOB, 2_300_310, None));
    e.handle(10, &dmg(ME, MOB, 100));
    e.set_counting(false);
    assert!(e.current().is_none(), "pausing ends the fight");
    assert_eq!(e.finished().len(), 1);

    e.handle(20, &dmg(ME, MOB, 999)); // not counted
    e.handle(30, &Message::PartyList(vec![party_member(2, 0, "Ally")]));
    player(&mut e, ALLY, "Ally"); // learned while paused
    e.handle(40, &spawn(101, 2_300_311, None));
    assert!(e.current().is_none());

    e.set_counting(true);
    e.handle(50, &dmg(ALLY, 101, 70));
    let s = finish(e);
    assert_eq!(s.len(), 2);
    assert_eq!(s[1].main_target.as_deref(), Some("NPC 2300311"));
    assert!(row(&s[1], "Ally").in_party);
    assert_eq!(s[1].total_damage, 70);
}

// ---- edge cases ----

const BOSS: u32 = 300;
const ADD: u32 = 301;

fn toggle(target: u32, ended: bool) -> Message {
    Message::CombatToggle(CombatToggle {
        target,
        ended,
        enrage_at_ms: None,
    })
}

fn death(dead: u32, killer: u32) -> Message {
    Message::Death(Death {
        dead,
        killer,
        server_id: 0,
        name: String::new(),
    })
}

fn boss_fight() -> Engine {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    player(&mut e, ALLY, "Ally");
    e.handle(0, &spawn(BOSS, 2_300_311, None));
    e.handle(0, &spawn(ADD, 2_300_306, None));
    e.handle(0, &toggle(BOSS, false));
    e
}

#[test]
fn switching_to_an_add_keeps_one_fight_labeled_by_the_boss() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(2_000, &dmg(ME, ADD, 800)); // swap to the add
    e.handle(3_000, &dmg(ALLY, ADD, 700));
    e.handle(4_000, &death(ADD, ME)); // the add dies: the fight goes on
    e.handle(4_000, &toggle(ADD, true));
    e.handle(5_000, &dmg(ME, BOSS, 5_000));
    let s = finish(e);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].main_target.as_deref(), Some("NPC 2300311"));
    assert_eq!(s[0].total_damage, 11_500);
}

#[test]
fn the_boss_dying_ends_the_fight() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(2_000, &death(BOSS, ME));
    assert!(e.current().is_none());
    e.handle(3_000, &dmg(ME, ADD, 10)); // next pull
    assert_eq!(finish(e).len(), 2);
}

#[test]
fn a_quiet_boss_phase_does_not_split_the_fight() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.tick(30_000); // 29 s untargetable phase, boss still in combat
    assert!(e.current().is_some());
    e.handle(31_000, &dmg(ME, BOSS, 5_000));
    e.handle(32_000, &toggle(BOSS, true)); // combat over
    let s = finish(e);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].duration_s, 30.0, "first to last hit");
}

#[test]
fn a_boss_that_left_combat_does_not_hold_the_fight() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(1_500, &toggle(ADD, true)); // not the main target: nothing happens
    assert!(e.current().is_some());
    e.handle(2_000, &toggle(BOSS, true)); // reset / leash
    assert!(e.current().is_none());
}

#[test]
fn hold_is_capped() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.tick(62_000); // past the 60 s hold
    assert!(e.current().is_none());
}

#[test]
fn dying_mid_fight_is_recorded_and_the_fight_goes_on() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(2_000, &hp(ME, 20_000));
    e.handle(3_000, &dmg(BOSS, ME, 20_000));
    e.handle(3_000, &hp(ME, 0));
    e.handle(3_100, &death(ME, BOSS));
    e.handle(5_000, &dmg(ALLY, BOSS, 3_000)); // the party keeps fighting
    e.handle(9_000, &hp(ME, 15_000)); // resurrected
    e.handle(10_000, &dmg(ME, BOSS, 1_000));
    e.handle(11_000, &dmg(BOSS, ME, 15_000));
    e.handle(11_000, &hp(ME, 0)); // dead again, later: a second death
    let s = finish(e);
    assert_eq!(s.len(), 1);
    let me = row(&s[0], "Me");
    assert_eq!((me.deaths, me.damage, me.damage_taken), (2, 6_000, 35_000));
    assert_eq!(s[0].deaths.len(), 2);
    assert_eq!(s[0].deaths[0].killer_name.as_deref(), Some("NPC 2300311"));
}

#[test]
fn a_wipe_ends_the_fight_after_the_timeout() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(1_500, &dmg(ALLY, BOSS, 5_000));
    e.handle(2_000, &hp(ME, 0));
    e.handle(2_000, &hp(ALLY, 0));
    e.handle(2_500, &toggle(BOSS, true)); // the boss resets after the wipe
    e.tick(20_000);
    let s = finish(e);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].deaths.len(), 2);
}

#[test]
fn leaving_the_zone_mid_fight_ends_it() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(
        2_000,
        &Message::OwnIdentity(Identity {
            actor: 999,
            nickname: "Me".into(),
            server_id: None,
            class_id: None,
        }),
    );
    assert!(e.current().is_none());
    assert_eq!(e.finished()[0].total_damage, 5_000);
}

#[test]
fn damage_is_also_split_per_target() {
    let mut e = boss_fight();
    e.handle(1_000, &hit(ME, BOSS, Some(4_000), 3, 0, 0)); // crit
    e.handle(2_000, &dmg(ME, ADD, 500));
    e.handle(3_000, &dmg(ALLY, ADD, 1_500));
    e.handle(4_000, &dmg(600, BOSS, 200)); // a summon, owner not known yet
    e.handle(4_500, &spawn(600, 2_920_740, Some(ALLY)));
    e.handle(11_000, &dmg(ME, BOSS, 4_000));
    let s = finish(e);
    let t = &s[0].targets;
    assert_eq!(
        t.iter()
            .map(|t| (t.name.as_str(), t.damage))
            .collect::<Vec<_>>(),
        vec![("NPC 2300311", 8_200), ("NPC 2300306", 2_000)]
    );
    let boss = &t[0];
    assert_eq!(boss.mob_code, Some(2_300_311));
    assert_eq!(boss.duration_s, 10.0, "first to last hit on the boss");
    let me = &boss.players[0];
    assert_eq!((me.id, me.damage, me.dps), (ME, 8_000, 800.0));
    assert_eq!((me.hits, me.critical_rate), (2, 0.5));
    let ally = boss.players.iter().find(|p| p.id == ALLY).unwrap();
    assert_eq!(
        ally.damage, 200,
        "the summon's early hit moved to its owner"
    );
    assert_eq!(t[1].players[0].id, ALLY);
}

#[test]
fn hits_after_the_boss_died_do_not_start_a_new_fight() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(ME, BOSS, 5_000));
    e.handle(2_000, &death(BOSS, 0));
    e.handle(2_200, &dmg(ALLY, BOSS, 3_672)); // in flight
    assert!(e.current().is_none());
    e.handle(3_000, &spawn(BOSS, 2_300_311, None)); // same id spawned again: counts
    e.handle(3_100, &dmg(ME, BOSS, 10));
    assert_eq!(finish(e).len(), 2);
}

#[test]
fn a_fight_where_nothing_was_dealt_is_not_kept() {
    let mut e = boss_fight();
    e.handle(1_000, &dmg(BOSS, ALLY, 1_415)); // one stray hit taken, nothing else
    e.handle(1_000, &hp(ALLY, 5_000));
    assert!(finish(e).is_empty());
}

fn spawn_hp(actor: u32, mob_code: u32, max_hp: u64) -> Message {
    Message::NpcSpawn(NpcSpawn {
        actor,
        mob_code,
        hp: max_hp,
        max_hp,
        owner: None,
        enrage_at_ms: None,
    })
}

#[test]
fn bosses_by_code_or_by_hp() {
    let mut e = Engine::new(Config::default());
    e.handle(0, &spawn_hp(BOSS, 2_300_812, 9_860_000));
    e.handle(0, &spawn_hp(MOB, 2_300_301, 1_140_000));
    e.handle(0, &spawn_hp(301, 2_300_999, 20_000));
    assert!(e.is_boss(BOSS), "big HP");
    assert!(!e.is_boss(MOB));
    e.set_bosses(HashMap::from([(2_300_812, false), (2_300_999, true)]));
    assert!(!e.is_boss(BOSS), "a known code wins over HP");
    assert!(e.is_boss(301));
}

#[test]
fn boss_only_ignores_other_npcs() {
    let mut e = Engine::new(Config::default());
    e.set_boss_only(true);
    me(&mut e);
    e.handle(0, &spawn_hp(BOSS, 2_300_812, 9_860_000));
    e.handle(0, &spawn_hp(MOB, 2_300_301, 1_140_000));
    // trash alone never makes a fight
    e.handle(100, &dmg(ME, MOB, 500));
    e.handle(200, &dmg(MOB, ME, 50));
    assert!(e.current().is_none());
    // inside a boss fight, trash damage dealt is ignored but its hits on you count
    e.handle(1_000, &dmg(ME, BOSS, 1_000));
    e.handle(1_100, &dmg(ME, MOB, 500));
    e.handle(1_200, &dmg(MOB, ME, 50));
    let s = finish(e);
    assert_eq!(s.len(), 1);
    let me_row = row(&s[0], "Me");
    assert_eq!(me_row.damage, 1_000);
    assert_eq!(me_row.damage_taken, 50);
    assert!(s[0].main_target_boss);
    assert_eq!(s[0].targets.len(), 1);
}

fn skill_hit(source: u32, target: u32, amount: u64, skill_code: u32) -> Message {
    match dmg(source, target, amount) {
        Message::Damage(d) => Message::Damage(Damage { skill_code, ..d }),
        _ => unreachable!(),
    }
}

/// You (class 17) with a party member of class 16; returns the engine.
fn party_of_two() -> Engine {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    player(&mut e, ALLY, "Ally");
    e.handle(
        0,
        &Message::PartyList(vec![
            party_member(1, ME, "Me"),
            party_member(2, ALLY, "Ally"),
        ]),
    );
    e.handle(0, &spawn(MOB, 2_300_310, None));
    e.handle(10, &skill_hit(ME, MOB, 100, 17_000_001));
    e.handle(20, &skill_hit(ALLY, MOB, 100, 16_000_001));
    e
}

#[test]
fn an_ownerless_summon_goes_to_the_party_member_of_its_class() {
    let mut e = party_of_two();
    e.handle(30, &skill_hit(500, MOB, 40, 16_130_004));
    e.handle(40, &skill_hit(500, MOB, 60, 16_110_004));
    let s = finish(e);
    assert_eq!(row(&s[0], "Ally").damage, 200);
    assert!(s[0].players.iter().all(|p| p.name != "#500"));
}

#[test]
fn an_unknown_actor_acting_on_itself_is_a_player_not_a_summon() {
    let mut e = party_of_two();
    e.handle(30, &skill_hit(600, 600, 0, 16_000_002)); // a self-buff
    e.handle(40, &skill_hit(600, MOB, 70, 16_000_001));
    let s = finish(e);
    assert_eq!(row(&s[0], "Ally").damage, 100);
    assert_eq!(row(&s[0], "#600").damage, 70);
}

#[test]
fn a_summon_of_a_shared_class_is_left_alone() {
    let mut e = party_of_two();
    player(&mut e, HEALER, "Other");
    e.handle(
        0,
        &Message::PartyMemberAdded(party_member(3, HEALER, "Other")),
    );
    e.handle(25, &skill_hit(HEALER, MOB, 100, 16_000_003));
    e.handle(30, &skill_hit(500, MOB, 40, 16_130_004));
    let s = finish(e);
    assert_eq!(row(&s[0], "#500").damage, 40);
}

#[test]
fn other_players_fights_are_not_kept() {
    let mut e = Engine::new(Config::default());
    me(&mut e);
    player(&mut e, 70, "Stranger");
    e.handle(0, &spawn(MOB, 2_300_310, None));
    e.handle(10, &dmg(70, MOB, 500));
    assert!(e.current().is_none(), "not shown live either");
    e.close();
    e.handle(20_000, &dmg(ME, MOB, 100));
    let s = finish(e);
    assert_eq!(s.len(), 1);
    assert_eq!(row(&s[0], "Me").damage, 100);
}
