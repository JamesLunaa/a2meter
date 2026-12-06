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
  total_damage: number;
  players: PlayerRow[];
  deaths: DeathRecord[];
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

export interface Settings {
  idle_timeout_s: number;
  record: boolean;
  device: string | null;
  overlay_opacity: number;
  overlay_scale: number;
  start_in_overlay: boolean;
  hotkeys: Hotkeys;
  history_days: number;
  start_paused: boolean;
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
