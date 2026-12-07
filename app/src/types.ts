// Mirrors the Rust types serialized by a2service / a2combat (snake_case fields).

export interface HitRecord {
  at_ms: number;
  source: number;
  source_name: string;
  amount: number;
}

export interface DeathRecord {
  at_ms: number;
  actor: number;
  name: string;
  killer: number | null;
  killer_name: string | null;
  last_hits: HitRecord[];
}

export interface BuffTarget {
  id: number;
  name: string;
  count: number;
}

export interface HealTarget {
  id: number;
  name: string;
  effective: number;
}

export interface PlayerRow {
  id: number;
  name: string;
  is_self: boolean;
  in_party: boolean;
  damage: number;
  dps: number;
  share: number;
  active_s: number;
  hits: number;
  attempts: number;
  critical_rate: number;
  back_rate: number;
  perfect_rate: number;
  double_rate: number;
  block_rate: number;
  parry_rate: number;
  evade_rate: number;
  heal_raw: number;
  heal_effective: number;
  overheal: number;
  hps: number;
  heals_given: HealTarget[];
  buffs_given: number;
  buffs_given_to: BuffTarget[];
  damage_taken: number;
  deaths: number;
}

/** One player's damage against one target. */
export interface TargetPlayer {
  id: number;
  damage: number;
  dps: number;
  share: number;
  hits: number;
  attempts: number;
  critical_rate: number;
  back_rate: number;
  perfect_rate: number;
  double_rate: number;
  block_rate: number;
  parry_rate: number;
  evade_rate: number;
}

/** Damage dealt to one enemy during a fight. */
export interface TargetSummary {
  id: number;
  name: string;
  mob_code: number | null;
  /** Missing in fights saved by older versions. */
  boss?: boolean;
  damage: number;
  /** First to last hit on this target. */
  duration_s: number;
  players: TargetPlayer[];
}

export interface Encounter {
  id: number;
  start_ms: number;
  end_ms: number;
  duration_s: number;
  finished: boolean;
  main_target: string | null;
  /** Mob code when the main target is an NPC (for naming it). */
  main_target_code: number | null;
  pvp: boolean;
  /** The main target is a boss. Missing in fights saved by older versions. */
  main_target_boss?: boolean;
  total_damage: number;
  players: PlayerRow[];
  deaths: DeathRecord[];
  /** Most damaged first. Missing in fights saved by older versions. */
  targets?: TargetSummary[];
}

export type CaptureState = "starting" | "waiting_for_game" | "capturing" | "replaying" | "finished" | "error";

export interface Status {
  state: CaptureState;
  message: string;
  device: string;
  servers: string[];
  packets: number;
  game_connections: number;
  recording: string | null;
  /** Fights are being counted (false while paused). */
  counting: boolean;
  /** Only boss fights are counted. */
  boss_only: boolean;
}

export interface Snapshot {
  seq: number;
  status: Status;
  current: Encounter | null;
  finished: Encounter[];
}

export interface Hotkeys {
  toggle_view: string;
  click_through: string;
  reset: string;
  counting: string;
}

/** What the overlay shows per player. */
export type OverlayMetric = "dps" | "damage";
/** Which overlay column ranks the players. */
export type OverlaySort = "damage" | "heal" | "taken";

export interface Settings {
  idle_timeout_s: number;
  record: boolean;
  device: string | null;
  overlay_opacity: number;
  overlay_scale: number;
  overlay_metric: OverlayMetric;
  overlay_sort: OverlaySort;
  start_in_overlay: boolean;
  hotkeys: Hotkeys;
  history_days: number;
  start_paused: boolean;
  boss_only: boolean;
}

/** One saved fight in the history list. */
export interface FightMeta {
  id: number;
  start_ms: number;
  end_ms: number;
  duration_s: number;
  target: string | null;
  total_damage: number;
  party_size: number;
  deaths: number;
  self_dps: number | null;
}

export interface HistoryFilter {
  target?: string;
  since_ms?: number;
  limit?: number;
  offset?: number;
}

export interface HistoryPage {
  fights: FightMeta[];
  total: number;
}

export interface ViewState {
  click_through: boolean;
}
