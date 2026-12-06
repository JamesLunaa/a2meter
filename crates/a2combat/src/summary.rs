//! Read-only views of an encounter (what the UI and CLI show).

use serde::{Deserialize, Serialize};

use crate::{Encounter, Engine};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EncounterSummary {
    pub id: u64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_s: f64,
    pub finished: bool,
    pub main_target: Option<String>,
    pub total_damage: u64,
    pub players: Vec<PlayerRow>,
    pub deaths: Vec<DeathRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayerRow {
    pub id: u32,
    pub name: String,
    pub is_self: bool,
    pub damage: u64,
    pub dps: f64,
    /// Share of the party's damage, 0–1.
    pub share: f64,
    /// Time from this player's first to last action.
    pub active_s: f64,
    pub hits: u64,
    pub attempts: u64,
    pub critical_rate: f64,
    pub back_rate: f64,
    pub perfect_rate: f64,
    pub double_rate: f64,
    pub block_rate: f64,
    pub parry_rate: f64,
    pub evade_rate: f64,
    pub heal_raw: u64,
    pub heal_effective: u64,
    pub overheal: u64,
    pub hps: f64,
    pub heals_given: Vec<HealTarget>,
    pub damage_taken: u64,
    pub deaths: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HealTarget {
    pub id: u32,
    pub name: String,
    pub effective: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeathRecord {
    pub at_ms: i64,
    pub actor: u32,
    pub name: String,
    pub killer: Option<u32>,
    pub killer_name: Option<String>,
    pub last_hits: Vec<HitRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HitRecord {
    pub at_ms: i64,
    pub source: u32,
    pub source_name: String,
    pub amount: u64,
}

fn rate(n: u64, of: u64) -> f64 {
    if of == 0 { 0.0 } else { n as f64 / of as f64 }
}

pub(crate) fn build(engine: &Engine, enc: &Encounter, finished: bool) -> EncounterSummary {
    // at least one second, so a single hit doesn't produce absurd DPS
    let duration_s = ((enc.last_ms - enc.start_ms) as f64 / 1000.0).max(1.0);
    let total_damage: u64 = enc.stats.values().map(|s| s.damage).sum();
    let mut players: Vec<PlayerRow> = enc
        .stats
        .iter()
        .map(|(&id, s)| {
            let mut heals_given: Vec<HealTarget> = s
                .heals_given
                .iter()
                .filter(|(_, v)| **v > 0)
                .map(|(&t, &v)| HealTarget {
                    id: t,
                    name: engine.name(t),
                    effective: v,
                })
                .collect();
            heals_given.sort_by(|a, b| b.effective.cmp(&a.effective).then(a.id.cmp(&b.id)));
            PlayerRow {
                id,
                name: engine.name(id),
                is_self: engine.self_id() == Some(id),
                damage: s.damage,
                dps: s.damage as f64 / duration_s,
                share: rate(s.damage, total_damage),
                active_s: s.first_ms.map_or(0.0, |f| (s.last_ms - f) as f64 / 1000.0),
                hits: s.hits,
                attempts: s.attempts,
                critical_rate: rate(s.critical, s.hits),
                back_rate: rate(s.back, s.hits),
                perfect_rate: rate(s.perfect, s.hits),
                double_rate: rate(s.double, s.hits),
                block_rate: rate(s.blocked, s.attempts),
                parry_rate: rate(s.parried, s.attempts),
                evade_rate: rate(s.evaded, s.attempts),
                heal_raw: s.heal_raw,
                heal_effective: s.heal_effective,
                overheal: s.heal_raw - s.heal_effective,
                hps: s.heal_effective as f64 / duration_s,
                heals_given,
                damage_taken: s.damage_taken,
                deaths: s.deaths,
            }
        })
        .collect();
    players.sort_by(|a, b| {
        b.damage
            .cmp(&a.damage)
            .then(b.heal_effective.cmp(&a.heal_effective))
            .then(a.id.cmp(&b.id))
    });
    let main_target = enc
        .enemy_damage
        .iter()
        .max_by_key(|(id, v)| (**v, std::cmp::Reverse(**id)))
        .map(|(&id, _)| engine.name(id));
    EncounterSummary {
        id: enc.id,
        start_ms: enc.start_ms,
        end_ms: enc.last_ms,
        duration_s,
        finished,
        main_target,
        total_damage,
        players,
        deaths: enc.deaths.clone(),
    }
}
