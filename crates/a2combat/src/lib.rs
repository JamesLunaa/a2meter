//! Combat engine. Feed it decoded messages in time order with [`Engine::handle`]; read the
//! live encounter with [`Engine::current`] and finished ones with [`Engine::finished`].
//!
//! Rules (see ARCHITECTURE.md):
//! - NPCs (seen spawning) are enemies unless a player owns them; players and their summons
//!   hitting NPCs are allies. NPCs fighting NPCs are ignored.
//! - Between players, or for actors of unknown kind: allies are you, plus actors that hit
//!   the same enemies as you, plus actors whose amounts raise an ally's HP (healers).
//!   Enemies are actors that allies damage or that lower an ally's HP.
//! - A new own identity means a new zone: actor ids change, so classification starts over.
//! - While counting is paused, nothing is counted (no fights start), but names, party, NPC
//!   spawns and HP are still followed so fights after resuming are labeled correctly.
//! - Amounts from a non-enemy to an ally are heal candidates. The target's next HP update
//!   decides: HP gained (plus damage taken meanwhile) is credited as effective healing, capped
//!   at the amount. Without any HP change the heal was all overheal.
//! - An encounter starts at the first damage between allies and enemies and ends after an idle
//!   timeout, or when its main target (the enemy that took the most damage) dies or leaves
//!   combat. While the main target is still in combat (e.g. an untargetable boss phase), the
//!   idle timeout is stretched up to `combat_hold_ms`.
//! - Party members (from the party list, matched by name since actor ids change per zone)
//!   are always allies and are listed in every encounter.
//! - Summons and pets act for their owner (from the NPC spawn). An actor with no name and no
//!   spawn using a class skill is the summon of the one party member of that class (if it
//!   never acts on itself: players self-buff, summons don't).
//! - Fights you and your party have no part in (other players fighting nearby) aren't shown
//!   or kept, once you are known.
//! - NPCs are named by mob code: a known name, else "NPC <code>".
//! - Bosses: by mob code when known, else an NPC spawning with at least `boss_hp`. In
//!   boss-only mode, hits on other NPCs are ignored, and their hits on players and players'
//!   deaths count only inside a boss fight.
//! - Buffs given: new effects a player casts on another ally player during an encounter
//!   (permanent auras excluded).

mod summary;

use std::collections::{HashMap, HashSet, VecDeque};

use a2proto::{Damage, Effects, Message, Outcome, PartyMember};
pub use summary::{
    BuffTarget, DeathRecord, EncounterSummary, HealTarget, HitRecord, PlayerRow, TargetPlayer,
    TargetSummary,
};

#[derive(Debug, Clone)]
pub struct Config {
    /// Encounter ends after this long without combat events.
    pub idle_timeout_ms: i64,
    /// How far apart a heal event and the HP update confirming it may be.
    pub heal_window_ms: i64,
    /// Hits kept per actor for "what killed them".
    pub recent_hits: usize,
    /// Longest quiet stretch kept in one encounter while its main target is still in combat.
    pub combat_hold_ms: i64,
    /// An NPC spawning with at least this much HP is taken for a boss, unless its mob code
    /// says otherwise (see [`Engine::set_bosses`]).
    pub boss_hp: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            idle_timeout_ms: 10_000,
            heal_window_ms: 1_500,
            recent_hits: 5,
            combat_hold_ms: 60_000,
            boss_hp: 4_000_000,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Actor {
    name: Option<String>,
    player: bool,
    mob_code: Option<u32>,
    owner: Option<u32>,
    max_hp: u64,
}

/// Per-ally stats inside one encounter.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stats {
    pub damage: u64,
    pub first_ms: Option<i64>,
    pub last_ms: i64,
    pub attempts: u64,
    pub hits: u64,
    pub critical: u64,
    pub back: u64,
    pub perfect: u64,
    pub double: u64,
    pub blocked: u64,
    pub parried: u64,
    pub evaded: u64,
    pub heal_raw: u64,
    pub heal_effective: u64,
    pub heals_given: HashMap<u32, u64>,
    pub buffs_given: HashMap<u32, u64>,
    pub damage_taken: u64,
    pub deaths: u64,
}

impl Stats {
    fn touch(&mut self, at: i64) {
        self.first_ms.get_or_insert(at);
        self.last_ms = self.last_ms.max(at);
    }

    /// Adds another actor's stats to these (a summon's, once its owner is known).
    fn absorb(&mut self, o: Stats) {
        if let Some(f) = o.first_ms {
            self.touch(f);
            self.last_ms = self.last_ms.max(o.last_ms);
        }
        self.damage += o.damage;
        self.attempts += o.attempts;
        self.hits += o.hits;
        self.critical += o.critical;
        self.back += o.back;
        self.perfect += o.perfect;
        self.double += o.double;
        self.blocked += o.blocked;
        self.parried += o.parried;
        self.evaded += o.evaded;
        self.heal_raw += o.heal_raw;
        self.heal_effective += o.heal_effective;
        for (k, v) in o.heals_given {
            *self.heals_given.entry(k).or_default() += v;
        }
        for (k, v) in o.buffs_given {
            *self.buffs_given.entry(k).or_default() += v;
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Encounter {
    pub id: u64,
    pub start_ms: i64,
    pub last_ms: i64,
    pub stats: HashMap<u32, Stats>,
    pub enemy_damage: HashMap<u32, u64>,
    /// Damage stats per enemy, then per player (for "damage vs one target").
    pub per_target: HashMap<u32, HashMap<u32, Stats>>,
    pub deaths: Vec<DeathRecord>,
}

impl Encounter {
    fn vs(&mut self, target: u32, source: u32, at: i64) -> &mut Stats {
        let s = self
            .per_target
            .entry(target)
            .or_default()
            .entry(source)
            .or_default();
        s.touch(at);
        s
    }
}

/// Counts one landed hit (shared by the fight-wide and per-target stats).
/// The class a skill belongs to: class skills have 8-digit codes whose first two digits
/// name the class (e.g. 16130004 → 16). *(likely: each player's class skills share them)*
fn skill_class(skill_code: u32) -> Option<u32> {
    (10_000_000..100_000_000)
        .contains(&skill_code)
        .then_some(skill_code / 1_000_000)
}

fn count_hit(s: &mut Stats, amount: u64, hit: Option<&Damage>) {
    s.damage += amount;
    if let Some(d) = hit {
        s.attempts += 1;
        s.hits += 1;
        s.critical += u64::from(d.is_critical());
        s.back += u64::from(d.is_back());
        s.perfect += u64::from(d.has(a2proto::messages::special::PERFECT));
        s.double += u64::from(d.has(a2proto::messages::special::DOUBLE));
        s.blocked += u64::from(d.has(a2proto::messages::special::BLOCK));
        s.parried += u64::from(d.has(a2proto::messages::special::PARRY));
    }
}

#[derive(Debug, Clone)]
struct PendingHeal {
    source: u32,
    amount: u64,
    at: i64,
}

#[derive(Debug, Clone, Copy)]
struct HpRise {
    amount: u64,
    at: i64,
}

pub struct Engine {
    cfg: Config,
    actors: HashMap<u32, Actor>,
    self_id: Option<u32>,
    allies: HashSet<u32>,
    enemies: HashSet<u32>,
    hp: HashMap<u32, i64>,
    dead: HashSet<u32>,
    /// Damage an actor took since its last HP update (added back when measuring heals).
    damage_since_hp: HashMap<u32, u64>,
    pending_heals: HashMap<u32, Vec<PendingHeal>>,
    unclaimed_rise: HashMap<u32, HpRise>,
    recent_hits: HashMap<u32, VecDeque<HitRecord>>,
    /// Party member nicknames, from the latest party list.
    party: HashSet<String>,
    self_name: Option<String>,
    /// NPC names by mob code.
    npc_names: HashMap<u32, String>,
    /// Mob codes known to be (true) or not be (false) bosses.
    bosses: HashMap<u32, bool>,
    /// Class skill families each player was seen using (see [`skill_class`]).
    classes: HashMap<u32, HashSet<u32>>,
    /// Unknown actors given to an owner by their class skills (see `learn_skill`).
    guessed_summons: HashSet<u32>,
    /// Unknown actors seen acting on themselves: players do (self-buffs), summons don't.
    self_acting: HashSet<u32>,
    /// Only fights against bosses are counted.
    boss_only: bool,
    /// Effect instances currently on each actor (to spot new buffs).
    effects: HashMap<u32, HashSet<u32>>,
    /// NPCs the game says are in combat (combat start without an end yet).
    in_combat: HashSet<u32>,
    /// NPCs that died (hits landing after the death message are ignored).
    dead_npcs: HashSet<u32>,
    current: Option<Encounter>,
    finished: Vec<EncounterSummary>,
    next_id: u64,
    counting: bool,
}

impl Engine {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            actors: HashMap::new(),
            self_id: None,
            allies: HashSet::new(),
            enemies: HashSet::new(),
            hp: HashMap::new(),
            dead: HashSet::new(),
            damage_since_hp: HashMap::new(),
            pending_heals: HashMap::new(),
            unclaimed_rise: HashMap::new(),
            recent_hits: HashMap::new(),
            party: HashSet::new(),
            self_name: None,
            npc_names: HashMap::new(),
            bosses: HashMap::new(),
            classes: HashMap::new(),
            guessed_summons: HashSet::new(),
            self_acting: HashSet::new(),
            boss_only: false,
            effects: HashMap::new(),
            in_combat: HashSet::new(),
            dead_npcs: HashSet::new(),
            current: None,
            finished: Vec::new(),
            next_id: 1,
            counting: true,
        }
    }

    pub fn self_id(&self) -> Option<u32> {
        self.self_id
    }

    pub fn name(&self, id: u32) -> String {
        let Some(a) = self.actors.get(&id) else {
            return format!("#{id}");
        };
        if let Some(name) = &a.name {
            return name.clone();
        }
        match a.mob_code {
            Some(code) => self
                .npc_names
                .get(&code)
                .cloned()
                .unwrap_or_else(|| format!("NPC {code}")),
            None => format!("#{id}"),
        }
    }

    /// The mob code of an NPC, if its spawn was seen.
    pub fn mob_code(&self, id: u32) -> Option<u32> {
        self.actors.get(&id).and_then(|a| a.mob_code)
    }

    /// Whether `id` is in your party (or is you).
    pub fn in_party(&self, id: u32) -> bool {
        self.self_id == Some(id)
            || self.actors.get(&id).is_some_and(|a| {
                a.player && a.name.as_ref().is_some_and(|n| self.party.contains(n))
            })
    }

    /// Party members seen in this zone (actor ids).
    pub(crate) fn party_members(&self) -> impl Iterator<Item = u32> + '_ {
        self.actors
            .keys()
            .copied()
            .filter(|&id| self.self_id != Some(id) && self.in_party(id))
    }

    /// An NPC no player owns (a boss's summon counts as an NPC, a player's doesn't).
    fn is_npc(&self, id: u32) -> bool {
        let owner = self.owner_of(id);
        self.actors
            .get(&owner)
            .is_some_and(|a| a.mob_code.is_some() && !a.player)
    }

    pub fn is_player(&self, id: u32) -> bool {
        self.actors.get(&id).is_some_and(|a| a.player)
    }

    /// Replaces the user-given NPC names (mob code → name), relabeling finished fights too.
    pub fn set_npc_names(&mut self, names: HashMap<u32, String>) {
        let label = |code: u32| {
            names
                .get(&code)
                .cloned()
                .unwrap_or_else(|| format!("NPC {code}"))
        };
        for f in &mut self.finished {
            if let Some(code) = f.main_target_code {
                f.main_target = Some(label(code));
            }
            for t in &mut f.targets {
                if let Some(code) = t.mob_code {
                    t.name = label(code);
                }
            }
        }
        self.npc_names = names;
    }

    /// Sets which mob codes are (or aren't) bosses; other NPCs are judged by their HP.
    pub fn set_bosses(&mut self, bosses: HashMap<u32, bool>) {
        self.bosses = bosses;
    }

    pub fn boss_only(&self) -> bool {
        self.boss_only
    }

    /// Counts only fights against bosses: hits on other NPCs are ignored, and nothing but a
    /// boss starts a fight.
    pub fn set_boss_only(&mut self, on: bool) {
        self.boss_only = on;
    }

    /// Whether an NPC is a boss: by its mob code if known, else by its HP at spawn.
    pub fn is_boss(&self, id: u32) -> bool {
        let Some(a) = self.actors.get(&id) else {
            return false;
        };
        let Some(code) = a.mob_code else {
            return false;
        };
        self.bosses
            .get(&code)
            .copied()
            .unwrap_or(a.max_hp >= self.cfg.boss_hp)
    }

    /// In boss-only mode, an NPC that isn't a boss.
    fn ignored(&self, npc: u32) -> bool {
        self.boss_only && self.is_npc(npc) && !self.is_boss(npc)
    }

    /// The player (or NPC) a summon ultimately belongs to; the actor itself otherwise.
    fn owner_of(&self, id: u32) -> u32 {
        let mut id = id;
        for _ in 0..4 {
            match self.actors.get(&id).and_then(|a| a.owner) {
                Some(owner) if owner != id => id = owner,
                _ => break,
            }
        }
        id
    }

    /// Whether fights are being counted (see [`Engine::set_counting`]).
    pub fn counting(&self) -> bool {
        self.counting
    }

    /// Pauses or resumes counting. Pausing ends the running fight.
    pub fn set_counting(&mut self, on: bool) {
        if !on {
            self.close();
        }
        self.counting = on;
    }

    /// Finished encounters, oldest first.
    pub fn finished(&self) -> &[EncounterSummary] {
        &self.finished
    }

    /// The running encounter, if any.
    pub fn current(&self) -> Option<EncounterSummary> {
        self.current
            .as_ref()
            .filter(|e| self.involved(e))
            .map(|e| summary::build(self, e, false))
    }

    /// Whether you or your party took part (other players' fights nearby aren't kept). Until
    /// you are known, every fight counts.
    fn involved(&self, enc: &Encounter) -> bool {
        self.self_id.is_none()
            || enc.stats.iter().any(|(&id, s)| {
                self.in_party(id)
                    && (s.damage > 0
                        || s.attempts > 0
                        || s.damage_taken > 0
                        || s.heal_raw > 0
                        || s.deaths > 0)
            })
    }

    /// Closes the running encounter if it has been idle long enough (call periodically when live).
    pub fn tick(&mut self, now_ms: i64) {
        self.expire_heals(now_ms);
        let Some(enc) = self.current.as_ref() else {
            return;
        };
        let quiet = now_ms - enc.last_ms;
        let held = self
            .main_target()
            .is_some_and(|m| self.in_combat.contains(&m));
        let limit = if held {
            self.cfg.combat_hold_ms.max(self.cfg.idle_timeout_ms)
        } else {
            self.cfg.idle_timeout_ms
        };
        if quiet > limit {
            self.close();
        }
    }

    /// The enemy that took the most damage in the running encounter.
    fn main_target(&self) -> Option<u32> {
        self.current.as_ref().and_then(|e| {
            e.enemy_damage
                .iter()
                .max_by_key(|(id, v)| (**v, std::cmp::Reverse(**id)))
                .map(|(k, _)| *k)
        })
    }

    /// Ends the running encounter now (e.g. on a reset hotkey or at the end of a replay).
    pub fn close(&mut self) {
        let now = self.current.as_ref().map(|e| e.last_ms);
        if let Some(now) = now {
            self.expire_heals(now + self.cfg.heal_window_ms + 1);
        }
        // a fight where nobody dealt damage and nobody died (e.g. a stray hit taken, or
        // healing after a fight) isn't kept, nor one you and your party had no part in
        if let Some(enc) = self.current.take()
            && (enc.stats.values().any(|s| s.damage > 0) || !enc.deaths.is_empty())
            && self.involved(&enc)
        {
            let s = summary::build(self, &enc, true);
            self.finished.push(s);
        }
        self.enemies.clear();
    }

    pub fn handle(&mut self, at: i64, msg: &Message) {
        self.tick(at);
        if !self.counting {
            match msg {
                Message::Damage(_) | Message::Tick(_) => return,
                Message::Death(d) => {
                    self.in_combat.remove(&d.dead);
                    return;
                }
                Message::CombatToggle(t) => {
                    if t.ended {
                        self.in_combat.remove(&t.target);
                    } else if self.is_npc(t.target) {
                        self.in_combat.insert(t.target);
                    }
                    return;
                }
                Message::Points(p) => {
                    if let Some(hp) = p.hp {
                        self.hp.insert(p.actor, hp);
                    }
                    return;
                }
                _ => {} // names, party, spawns, effects (no fight, so nothing is counted)
            }
        }
        match msg {
            Message::OwnIdentity(id) => {
                if self.self_id.is_some_and(|old| old != id.actor) {
                    self.new_zone();
                }
                self.set_self(id.actor, &id.nickname);
            }
            Message::OtherIdentity(id) => {
                self.set_name(id.actor, &id.nickname, true);
                if self.in_party(id.actor) {
                    self.allies.insert(id.actor);
                    self.enemies.remove(&id.actor);
                }
            }
            Message::Points(p) => {
                if let Some(hp) = p.hp {
                    self.on_hp(at, p.actor, hp);
                }
            }
            Message::Damage(d) => self.on_damage(at, d),
            Message::Tick(t) => {
                if !t.is_attempt() && t.is_amount_mode() && t.value() > 0 {
                    let attacker = self.owner_of(t.attacker());
                    self.on_amount(at, attacker, t.target, t.value(), None);
                }
            }
            Message::NpcSpawn(s) => {
                let a = self.actors.entry(s.actor).or_default();
                *a = Actor {
                    mob_code: Some(s.mob_code),
                    owner: s.owner,
                    max_hp: s.max_hp,
                    ..Actor::default()
                };
                self.hp.insert(s.actor, s.hp as i64);
                self.dead_npcs.remove(&s.actor);
                // a summon can act before its spawn arrives: move what it did to its owner
                self.move_to_owner(s.actor);
                // summons act through their owner; other NPCs are never allies
                self.allies.remove(&s.actor);
            }
            Message::NpcDespawn { actor } => {
                if self.actors.get(actor).is_some_and(|a| a.mob_code.is_some()) {
                    // keep the code for naming, forget the owner (ids get reused)
                    if let Some(a) = self.actors.get_mut(actor) {
                        a.owner = None;
                    }
                }
                self.effects.remove(actor);
                self.in_combat.remove(actor);
            }
            Message::PartyList(members) => self.on_party(members, true),
            Message::PartyMemberAdded(m) => self.on_party(std::slice::from_ref(m), false),
            Message::Effects(e) => self.on_effects(at, e),
            Message::Death(d) => {
                let killer = (d.killer > 0).then_some(d.killer);
                if killer
                    .is_some_and(|k| self.actors.get(&k).and_then(|a| a.name.as_ref()).is_none())
                    && !d.name.is_empty()
                {
                    self.set_name(d.killer, &d.name, false);
                }
                self.on_death(at, d.dead, killer);
                self.in_combat.remove(&d.dead);
                if self.is_npc(d.dead) {
                    self.dead_npcs.insert(d.dead);
                }
                if self.main_target() == Some(d.dead) {
                    self.close(); // the boss died
                }
            }
            Message::CombatToggle(t) => {
                if t.ended {
                    self.in_combat.remove(&t.target);
                    if self.main_target() == Some(t.target) {
                        self.close();
                    }
                } else if self.is_npc(t.target) {
                    self.in_combat.insert(t.target);
                }
            }
            Message::Malformed { .. } | Message::Other { .. } => {}
        }
    }

    /// Moves what a summon did so far (before its owner was known) to its owner.
    fn move_to_owner(&mut self, summon: u32) {
        let owner = self.owner_of(summon);
        if owner == summon {
            return;
        }
        let Some(enc) = self.current.as_mut() else {
            return;
        };
        if let Some(early) = enc.stats.remove(&summon) {
            enc.stats.entry(owner).or_default().absorb(early);
        }
        for players in enc.per_target.values_mut() {
            if let Some(early) = players.remove(&summon) {
                players.entry(owner).or_default().absorb(early);
            }
        }
    }

    /// Learns which class skills each player uses, and gives an unknown actor (no name, no
    /// spawn) using a class skill to the one party member, or you, of that class: some
    /// summons arrive without a spawn naming their owner. Several of that class: left alone.
    /// An unknown actor that acts on itself is a player whose name was missed, never a summon
    /// (an earlier guess is dropped from then on).
    fn learn_skill(&mut self, source: u32, target: u32, skill_code: u32) {
        if source == target && !self.is_player(source) {
            self.self_acting.insert(source);
            if self.guessed_summons.remove(&source) {
                self.actors.remove(&source);
            }
        }
        let Some(class) = skill_class(skill_code) else {
            return;
        };
        if self.is_player(source) {
            self.classes.entry(source).or_default().insert(class);
            return;
        }
        if self.actors.contains_key(&source) || self.self_acting.contains(&source) {
            return; // spawned, named, owned already, or a player
        }
        let mut owners = self
            .classes
            .iter()
            .filter(|(id, c)| c.contains(&class) && self.in_party(**id))
            .map(|(id, _)| *id);
        if let (Some(owner), None) = (owners.next(), owners.next()) {
            self.actors.entry(source).or_default().owner = Some(owner);
            self.guessed_summons.insert(source);
            self.move_to_owner(source);
            self.allies.remove(&source);
        }
    }

    fn set_self(&mut self, actor: u32, nickname: &str) {
        self.set_name(actor, nickname, true);
        self.self_id = Some(actor);
        self.self_name = Some(nickname.to_owned());
        // an older id of yours (e.g. from a party list sent in another zone)
        let stale: Vec<u32> = self
            .actors
            .iter()
            .filter(|(k, a)| **k != actor && a.name.as_deref() == Some(nickname))
            .map(|(k, _)| *k)
            .collect();
        for k in stale {
            self.actors.remove(&k);
            self.allies.remove(&k);
        }
        self.allies.insert(actor);
        self.enemies.remove(&actor);
    }

    fn set_name(&mut self, id: u32, name: &str, player: bool) {
        let a = self.actors.entry(id).or_default();
        a.name = Some(name.to_owned());
        if player {
            a.player = true;
            a.mob_code = None;
            a.owner = None;
        }
    }

    /// Actor ids are per zone: forget everything tied to them (names come again with the
    /// zone's identity and spawn messages).
    fn new_zone(&mut self) {
        self.close();
        self.actors.clear();
        self.allies.clear();
        self.enemies.clear();
        self.hp.clear();
        self.dead.clear();
        self.damage_since_hp.clear();
        self.pending_heals.clear();
        self.unclaimed_rise.clear();
        self.recent_hits.clear();
        self.effects.clear();
        self.in_combat.clear();
        self.dead_npcs.clear();
        self.classes.clear();
        self.guessed_summons.clear();
        self.self_acting.clear();
    }

    fn on_party(&mut self, members: &[PartyMember], whole_list: bool) {
        if whole_list {
            self.party.clear();
        }
        for m in members {
            self.party.insert(m.nickname.clone());
            if m.actor == 0 || self.self_id == Some(m.actor) {
                continue;
            }
            if self.self_name.as_deref() == Some(m.nickname.as_str()) {
                // You under an unnamed id that is fighting right now: this zone's identity
                // message was missed (e.g. the capture started late), so this is you.
                if !self.actors.contains_key(&m.actor)
                    && self
                        .current
                        .as_ref()
                        .is_some_and(|enc| enc.stats.contains_key(&m.actor))
                {
                    self.set_self(m.actor, &m.nickname);
                }
                continue;
            }
            // the id is only good in the zone the list came from; names stay valid
            let known = self.actors.get(&m.actor).and_then(|a| a.name.as_deref());
            if known.is_none_or(|n| n == m.nickname) {
                self.set_name(m.actor, &m.nickname, true);
            }
        }
        let members: Vec<u32> = self.party_members().collect();
        for id in members {
            self.allies.insert(id);
            self.enemies.remove(&id);
        }
    }

    fn on_effects(&mut self, at: i64, e: &Effects) {
        let seen = self.effects.entry(e.target).or_default();
        let mut new = Vec::new();
        if e.single {
            for fx in &e.effects {
                if fx.removing {
                    seen.remove(&fx.instance);
                } else if seen.insert(fx.instance) {
                    new.push(fx.clone());
                }
            }
        } else {
            let now: HashSet<u32> = e
                .effects
                .iter()
                .filter(|fx| !fx.removing)
                .map(|fx| fx.instance)
                .collect();
            new = e
                .effects
                .iter()
                .filter(|fx| !fx.removing && !seen.contains(&fx.instance))
                .cloned()
                .collect();
            *seen = now;
        }
        for fx in new {
            let Some(caster) = fx.caster.map(|c| self.owner_of(c)) else {
                continue;
            };
            let target = e.target;
            let counts = caster != target
                && fx.duration_ms > 0
                && self.allies.contains(&caster)
                && self.allies.contains(&target)
                && self.is_player(target);
            if !counts {
                continue;
            }
            // count without extending the fight: buffs alone aren't combat
            if let Some(enc) = self.current.as_mut() {
                let s = enc.stats.entry(caster).or_default();
                s.first_ms.get_or_insert(at);
                *s.buffs_given.entry(target).or_default() += 1;
            }
        }
    }

    /// Before anything is known, pick a starting ally so classification can begin.
    fn seed(&mut self, source: u32) {
        if !self.allies.is_empty() {
            return;
        }
        if let Some(me) = self.self_id {
            self.allies.insert(me);
        } else if self.is_player(source) || !self.actors.values().any(|a| a.player) {
            self.allies.insert(source);
        }
    }

    fn on_damage(&mut self, at: i64, d: &Damage) {
        self.learn_skill(d.source, d.target, d.skill_code);
        let owner = self.owner_of(d.source);
        let owned;
        let d = if owner == d.source {
            d
        } else {
            owned = Damage {
                source: owner,
                ..d.clone()
            };
            &owned
        };
        if d.drain_heal > 0 {
            self.add_heal_candidate(at, d.source, d.source, d.drain_heal);
        }
        if d.regen_heal > 0 {
            self.add_heal_candidate(at, d.source, d.source, d.regen_heal);
        }
        match d.outcome() {
            Outcome::Nothing => {}
            Outcome::Evaded => {
                if self.allies.contains(&d.source)
                    && !self.allies.contains(&d.target)
                    && !self.ignored(d.target)
                {
                    self.enemies.insert(d.target);
                    let s = self.stats(at, d.source);
                    s.attempts += 1;
                    s.evaded += 1;
                    let enc = self.encounter(at);
                    let v = enc.vs(d.target, d.source, at);
                    v.attempts += 1;
                    v.evaded += 1;
                }
            }
            Outcome::Hit => self.on_amount(at, d.source, d.target, d.total(), Some(d)),
        }
    }

    fn on_amount(&mut self, at: i64, source: u32, target: u32, amount: u64, hit: Option<&Damage>) {
        self.seed(source);
        match (self.is_npc(source), self.is_npc(target)) {
            (true, true) => return, // NPCs among themselves (and their self-heals)
            (false, true) => {
                // a player (or a summon, already credited to its owner) hitting an NPC; hits
                // arriving after its death message (in flight) don't start a new fight
                if !self.enemies.contains(&source)
                    && !self.dead_npcs.contains(&target)
                    && !self.ignored(target)
                {
                    self.allies.insert(source);
                    self.damage_dealt(at, source, target, amount, hit);
                }
                return;
            }
            (true, false) => {
                // in boss-only mode, other NPCs' hits count only inside a boss fight
                if self.current.is_none() && self.ignored(source) {
                    return;
                }
                self.enemies.insert(source);
                if self.allies.contains(&target) || self.is_player(target) {
                    self.allies.insert(target);
                    self.damage_taken(at, source, target, amount);
                }
                return;
            }
            (false, false) => {}
        }
        let src_ally = self.allies.contains(&source);
        let src_enemy = self.enemies.contains(&source);
        let dst_ally = self.allies.contains(&target);
        let dst_enemy = self.enemies.contains(&target);

        if src_ally && !dst_ally {
            self.damage_dealt(at, source, target, amount, hit);
        } else if !src_enemy && dst_enemy {
            // hits the same enemies as us
            self.allies.insert(source);
            self.damage_dealt(at, source, target, amount, hit);
        } else if src_enemy && !dst_enemy {
            self.allies.insert(target);
            self.damage_taken(at, source, target, amount);
        } else if dst_ally || source == target {
            // ally→ally or unknown→ally: heal or damage, decided by the target's HP
            if source == target && !dst_ally {
                return;
            }
            self.add_heal_candidate(at, source, target, amount);
        }
    }

    fn damage_dealt(
        &mut self,
        at: i64,
        source: u32,
        target: u32,
        amount: u64,
        hit: Option<&Damage>,
    ) {
        self.enemies.insert(target);
        self.push_hit(at, source, target, amount);
        let enc = self.encounter(at);
        *enc.enemy_damage.entry(target).or_default() += amount;
        count_hit(enc.vs(target, source, at), amount, hit);
        count_hit(self.stats(at, source), amount, hit);
    }

    fn damage_taken(&mut self, at: i64, source: u32, target: u32, amount: u64) {
        *self.damage_since_hp.entry(target).or_default() += amount;
        self.record_taken(at, source, target, amount);
    }

    /// Damage taken that an HP update already accounts for.
    fn record_taken(&mut self, at: i64, source: u32, target: u32, amount: u64) {
        self.push_hit(at, source, target, amount);
        self.encounter(at);
        self.stats(at, target).damage_taken += amount;
    }

    fn push_hit(&mut self, at: i64, source: u32, target: u32, amount: u64) {
        let keep = self.cfg.recent_hits;
        let q = self.recent_hits.entry(target).or_default();
        q.push_back(HitRecord {
            at_ms: at,
            source,
            source_name: String::new(),
            amount,
        });
        while q.len() > keep {
            q.pop_front();
        }
    }

    fn encounter(&mut self, at: i64) -> &mut Encounter {
        let id = self.next_id;
        let enc = self.current.get_or_insert_with(|| Encounter {
            id,
            start_ms: at,
            last_ms: at,
            stats: HashMap::new(),
            enemy_damage: HashMap::new(),
            per_target: HashMap::new(),
            deaths: Vec::new(),
        });
        if enc.id == id {
            self.next_id = id + 1;
        }
        enc.last_ms = enc.last_ms.max(at);
        enc
    }

    fn stats(&mut self, at: i64, actor: u32) -> &mut Stats {
        let s = self.encounter(at).stats.entry(actor).or_default();
        s.touch(at);
        s
    }

    // ---- healing ----

    fn add_heal_candidate(&mut self, at: i64, source: u32, target: u32, amount: u64) {
        if let Some(rise) = self.unclaimed_rise.get_mut(&target)
            && at - rise.at <= self.cfg.heal_window_ms
            && rise.amount > 0
        {
            let effective = amount.min(rise.amount);
            rise.amount -= effective;
            self.credit_heal(at, source, target, amount, effective);
            return;
        }
        self.pending_heals
            .entry(target)
            .or_default()
            .push(PendingHeal { source, amount, at });
    }

    fn on_hp(&mut self, at: i64, actor: u32, hp: i64) {
        let old = self.hp.insert(actor, hp);
        let taken = self.damage_since_hp.remove(&actor).unwrap_or(0) as i64;
        let pending = self.pending_heals.remove(&actor).unwrap_or_default();
        let window = self.cfg.heal_window_ms;
        let (fresh, stale): (Vec<_>, Vec<_>) =
            pending.into_iter().partition(|h| at - h.at <= window);
        for h in stale {
            self.resolve_unconfirmed(h, actor);
        }

        if let Some(old) = old {
            // HP change not explained by damage we already know about
            let change = hp - old + taken;
            let mut rise = change.max(0) as u64;
            let mut drop = (-change).max(0) as u64;
            for h in fresh {
                if rise > 0 {
                    let effective = h.amount.min(rise);
                    rise -= effective;
                    self.credit_heal(at, h.source, actor, h.amount, effective);
                } else if drop > 0 && !self.allies.contains(&h.source) && !self.in_party(h.source) {
                    // an unknown source that lowered an ally's HP is an enemy
                    drop = drop.saturating_sub(h.amount);
                    self.enemies.insert(h.source);
                    self.record_taken(at, h.source, actor, h.amount);
                } else if self.allies.contains(&h.source) || self.is_player(h.source) {
                    self.credit_heal(at, h.source, actor, h.amount, 0); // target was full: overheal
                }
                // otherwise: no HP change from an unknown non-player; can't tell
            }
            if rise > 0 {
                self.unclaimed_rise
                    .insert(actor, HpRise { amount: rise, at });
            }
        } else {
            for h in fresh {
                self.resolve_unconfirmed(h, actor);
            }
        }

        if hp <= 0 && self.allies.contains(&actor) && !self.dead.contains(&actor) {
            let killer = self
                .recent_hits
                .get(&actor)
                .and_then(|q| q.back())
                .map(|h| h.source);
            self.on_death(at, actor, killer);
        } else if hp > 0 {
            self.dead.remove(&actor);
        }
    }

    /// A heal candidate no HP update confirmed.
    fn resolve_unconfirmed(&mut self, h: PendingHeal, target: u32) {
        if !self.allies.contains(&h.source) && !self.is_player(h.source) {
            return; // can't tell heal from damage
        }
        // target HP known and unchanged → all overheal; never seen → trust the amount
        let effective = if self.hp.contains_key(&target) {
            0
        } else {
            h.amount
        };
        self.credit_heal(h.at, h.source, target, h.amount, effective);
    }

    fn expire_heals(&mut self, now: i64) {
        let window = self.cfg.heal_window_ms;
        let targets: Vec<u32> = self.pending_heals.keys().copied().collect();
        for target in targets {
            let list = self.pending_heals.remove(&target).unwrap_or_default();
            let (keep, old): (Vec<_>, Vec<_>) =
                list.into_iter().partition(|h| now - h.at <= window);
            for h in old {
                self.resolve_unconfirmed(h, target);
            }
            if !keep.is_empty() {
                self.pending_heals.insert(target, keep);
            }
        }
        self.unclaimed_rise.retain(|_, r| now - r.at <= window);
    }

    fn credit_heal(&mut self, at: i64, source: u32, target: u32, amount: u64, effective: u64) {
        self.allies.insert(source);
        self.enemies.remove(&source);
        if self.current.is_none() {
            return; // heals outside combat don't start an encounter
        }
        let s = self.stats(at, source);
        s.heal_raw += amount;
        s.heal_effective += effective;
        *s.heals_given.entry(target).or_default() += effective;
    }

    // ---- deaths ----

    fn on_death(&mut self, at: i64, actor: u32, killer: Option<u32>) {
        // allied players only (summons and unknown actors aren't listed)
        let summon = self.owner_of(actor) != actor;
        if !self.allies.contains(&actor) || self.is_npc(actor) || summon {
            return;
        }
        // in boss-only mode a death doesn't start a fight
        if self.boss_only && self.current.is_none() {
            return;
        }
        let names: Vec<HitRecord> = self
            .recent_hits
            .get(&actor)
            .map(|q| {
                q.iter()
                    .map(|h| HitRecord {
                        source_name: self.name(h.source),
                        ..h.clone()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let actor_name = self.name(actor);
        let killer_name = killer.map(|k| self.name(k));
        let first = !self.dead.contains(&actor);
        self.dead.insert(actor);
        let enc = self.encounter(at);
        // merge with an "HP hit 0" record of the same death
        if let Some(rec) = enc
            .deaths
            .iter_mut()
            .rev()
            .find(|d| d.actor == actor && at - d.at_ms <= 3_000)
        {
            if killer.is_some() {
                rec.killer = killer;
                rec.killer_name = killer_name;
            }
            rec.last_hits = names; // names may be known now
            return;
        }
        enc.deaths.push(DeathRecord {
            at_ms: at,
            actor,
            name: actor_name,
            killer,
            killer_name,
            last_hits: names,
        });
        if first {
            self.stats(at, actor).deaths += 1;
        }
    }
}
