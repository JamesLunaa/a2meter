// A made-up fight for developing the UI outside Tauri.
import type { Encounter, PlayerRow, Snapshot, TargetSummary } from "./types";

const roster = [
  { id: 1, name: "Kaelith", self: true, dps: 8400, crit: 0.31, heal: 0 },
  { id: 2, name: "Morrow", self: false, dps: 6100, crit: 0.27, heal: 0 },
  { id: 3, name: "Brannoc", self: false, dps: 4700, crit: 0.22, heal: 0 },
  { id: 4, name: "Seraphine", self: false, dps: 900, crit: 0.12, heal: 2600 },
];

function wobble(seed: number, t: number) {
  return 1 + 0.12 * Math.sin(t / 1700 + seed) + 0.05 * Math.sin(t / 430 + seed * 3);
}

export function encounter(id: number, start: number, seconds: number, finished: boolean): Encounter {
  const t = seconds * 1000;
  const players: PlayerRow[] = roster.map((r) => {
    const dps = r.dps * wobble(r.id, t);
    const damage = Math.round(dps * seconds);
    const hits = Math.max(1, Math.round(seconds * 1.6));
    const heal = Math.round(r.heal * seconds * wobble(r.id + 9, t));
    return {
      id: r.id,
      name: r.name,
      is_self: r.self,
      in_party: true,
      damage,
      dps,
      share: 0,
      active_s: seconds,
      hits,
      attempts: hits + Math.round(hits * 0.04),
      critical_rate: r.crit,
      back_rate: 0.38,
      perfect_rate: 0.07,
      double_rate: 0.03,
      block_rate: 0.05,
      parry_rate: 0.02,
      evade_rate: 0.04,
      heal_raw: Math.round(heal * 1.3),
      heal_effective: heal,
      overheal: Math.round(heal * 0.3),
      hps: heal / Math.max(seconds, 1),
      heals_given: heal ? [
        { id: 1, name: "Kaelith", effective: Math.round(heal * 0.5) },
        { id: 2, name: "Morrow", effective: Math.round(heal * 0.3) },
        { id: 3, name: "Brannoc", effective: Math.round(heal * 0.2) },
      ] : [],
      buffs_given: r.heal ? Math.round(seconds / 8) : 0,
      buffs_given_to: r.heal ? [{ id: 1, name: "Kaelith", count: Math.round(seconds / 8) }] : [],
      damage_taken: Math.round(seconds * (r.id === 2 ? 900 : 350)),
      deaths: r.id === 3 && seconds > 40 ? 1 : 0,
    };
  });
  const total = players.reduce((s, p) => s + p.damage, 0);
  players.forEach((p) => (p.share = p.damage / total));
  players.sort((a, b) => b.damage - a.damage);
  // the boss takes most of it, an add the rest
  const target = (tid: number, name: string, code: number, part: number): TargetSummary => ({
    id: tid,
    name,
    mob_code: code,
    damage: Math.round(total * part),
    duration_s: seconds * (part > 0.5 ? 1 : 0.3),
    players: players
      .filter((p) => p.damage > 0)
      .map((p) => ({
        id: p.id,
        damage: Math.round(p.damage * part),
        dps: (p.damage * part) / Math.max(seconds * (part > 0.5 ? 1 : 0.3), 1),
        share: p.share,
        hits: Math.round(p.hits * part),
        attempts: Math.round(p.attempts * part),
        critical_rate: p.critical_rate,
        back_rate: p.back_rate,
        perfect_rate: p.perfect_rate,
        double_rate: p.double_rate,
        block_rate: p.block_rate,
        parry_rate: p.parry_rate,
        evade_rate: p.evade_rate,
      })),
  });
  return {
    id,
    start_ms: start,
    end_ms: start + t,
    duration_s: seconds,
    finished,
    main_target: "Vorgath the Unbound",
    main_target_code: 2400900,
    pvp: false,
    targets: [target(900, "Vorgath the Unbound", 2400900, 0.9), target(901, "Shadow Hound", 2400901, 0.1)],
    total_damage: total,
    players,
    deaths: seconds > 40 ? [{
      at_ms: start + 40_000,
      actor: 3,
      name: "Brannoc",
      killer: 900,
      killer_name: "Vorgath the Unbound",
      last_hits: [
        { at_ms: start + 38_900, source: 900, source_name: "Vorgath the Unbound", amount: 4210 },
        { at_ms: start + 39_400, source: 900, source_name: "Vorgath the Unbound", amount: 3988 },
        { at_ms: start + 40_000, source: 900, source_name: "Vorgath the Unbound", amount: 7311 },
      ],
    }] : [],
  };
}

export function mockSnapshot(elapsedMs: number): Snapshot {
  const now = Date.now();
  const seconds = 5 + elapsedMs / 1000;
  return {
    seq: Math.floor(elapsedMs / 250),
    status: {
      state: "capturing",
      message: "",
      device: "Intel(R) Wi-Fi 6 AX201 (mock)",
      servers: ["203.0.113.7"],
      packets: Math.floor(elapsedMs * 3.1),
      game_connections: 1,
      recording: "C:\\a2meter\\recordings\\a2meter_20261206_153045.pcap",
      counting: true,
      boss_only: false,
    },
    current: encounter(3, now - seconds * 1000, seconds, false),
    finished: [
      encounter(2, now - 600_000, 142, true),
      encounter(1, now - 900_000, 61, true),
    ],
  };
}
