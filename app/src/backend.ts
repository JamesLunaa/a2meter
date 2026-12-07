// Talks to the Rust side when running inside Tauri; otherwise serves a mock fight so the UI
// can be developed in a normal browser (`npm run dev`).
import { onMounted, onUnmounted, ref, type Ref } from "vue";
import { encounter, mockSnapshot } from "./mock";
import type {
  Encounter,
  FightMeta,
  HistoryFilter,
  HistoryPage,
  OverlayMetric,
  OverlaySort,
  Settings,
  Snapshot,
  ViewState,
} from "./types";

export const inTauri = "__TAURI_INTERNALS__" in window;

const defaultSettings: Settings = {
  idle_timeout_s: 10,
  record: false,
  device: null,
  overlay_opacity: 0.85,
  overlay_scale: 1,
  overlay_metric: "dps",
  overlay_sort: "damage",
  start_in_overlay: false,
  hotkeys: { toggle_view: "Ctrl+Shift+M", click_through: "Ctrl+Shift+L", reset: "Ctrl+Shift+R", counting: "Ctrl+Shift+P" },
  history_days: 0,
  start_paused: false,
  boss_only: false,
};
let mockSettings = structuredClone(defaultSettings);
let mockView: ViewState = { click_through: false };

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => handler(e.payload));
}

/** Invokes until it succeeds: a window can load before the app has finished starting. */
async function invokeWhenReady<T>(cmd: string): Promise<T> {
  for (;;) {
    try {
      return await invoke<T>(cmd);
    } catch {
      await new Promise((r) => setTimeout(r, 500));
    }
  }
}

/** Live snapshot, updated ~4×/s. */
export function useSnapshot(): Ref<Snapshot | null> {
  const snap = ref<Snapshot | null>(null);
  let stop: (() => void) | undefined;
  onMounted(async () => {
    if (inTauri) {
      // listen first so no update falls between the two calls
      stop = await listen<Snapshot>("snapshot", (s) => (snap.value = s));
      const first = await invokeWhenReady<Snapshot>("get_snapshot");
      if (!snap.value || first.seq > snap.value.seq) snap.value = first;
    } else {
      const started = Date.now();
      const tick = () => (snap.value = mockSnapshot(Date.now() - started));
      tick();
      const id = window.setInterval(tick, 250);
      stop = () => window.clearInterval(id);
    }
  });
  onUnmounted(() => stop?.());
  return snap;
}

/** Settings, refreshed when any window saves them. */
export function useSettings(): Ref<Settings> {
  const settings = ref<Settings>(structuredClone(defaultSettings));
  let stop: (() => void) | undefined;
  onMounted(async () => {
    if (inTauri) stop = await listen<Settings>("settings", (s) => (settings.value = s));
    settings.value = await getSettings();
  });
  onUnmounted(() => stop?.());
  return settings;
}

/** Overlay click-through state, pushed by the Rust side when the hotkey toggles it. */
export function useViewState(): Ref<ViewState> {
  const view = ref<ViewState>({ click_through: false });
  let stop: (() => void) | undefined;
  onMounted(async () => {
    if (inTauri) stop = await listen<ViewState>("view-state", (v) => (view.value = v));
    view.value = inTauri ? await invokeWhenReady<ViewState>("get_view_state") : mockView;
  });
  onUnmounted(() => stop?.());
  return view;
}

export async function getSettings(): Promise<Settings> {
  return inTauri ? invokeWhenReady<Settings>("get_settings") : structuredClone(mockSettings);
}

export async function saveSettings(settings: Settings): Promise<void> {
  if (inTauri) return invoke("save_settings", { settings });
  mockSettings = structuredClone(settings);
}

export async function setOverlayOpacity(opacity: number): Promise<void> {
  if (inTauri) return invoke("set_overlay_opacity", { opacity });
  mockSettings.overlay_opacity = opacity;
}

export async function setOverlayMetric(metric: OverlayMetric): Promise<void> {
  if (inTauri) return invoke("set_overlay_metric", { metric });
  mockSettings.overlay_metric = metric;
}

export async function setOverlaySort(sort: OverlaySort): Promise<void> {
  if (inTauri) return invoke("set_overlay_sort", { sort });
  mockSettings.overlay_sort = sort;
}

/** Count only boss fights (true) or every fight (false). */
export async function setBossOnly(on: boolean): Promise<void> {
  if (inTauri) return invoke("set_boss_only", { on });
  mockSettings.boss_only = on;
  mockNotices.forEach((show) => show(on ? "Boss only: other NPCs are ignored" : "Counting all fights"));
}

/** Start (true) or pause (false) counting fights. */
export async function setCounting(on: boolean): Promise<void> {
  if (inTauri) return invoke("set_counting", { on });
  mockNotices.forEach((show) => show(on ? "Counting started" : "Counting paused: fights aren't recorded"));
}

export async function resetFight(): Promise<void> {
  if (inTauri) return invoke("reset_fight");
  mockNotices.forEach((show) => show("Fight ended, saved to Fights"));
}

const mockNotices = new Set<(text: string) => void>();

/** Short messages from the app (e.g. after ending a fight), shown for a few seconds. */
export function useNotice(): Ref<string | null> {
  const notice = ref<string | null>(null);
  let timer: number | undefined;
  const show = (text: string) => {
    notice.value = text;
    window.clearTimeout(timer);
    timer = window.setTimeout(() => (notice.value = null), 2500);
  };
  let stop: (() => void) | undefined;
  onMounted(async () => {
    if (inTauri) stop = await listen<string>("notice", show);
    else {
      mockNotices.add(show);
      stop = () => mockNotices.delete(show);
    }
  });
  onUnmounted(() => {
    stop?.();
    window.clearTimeout(timer);
  });
  return notice;
}

/** Switch between the overlay and the main window. */
export async function toggleView(): Promise<void> {
  if (inTauri) return invoke("toggle_view");
}

export async function setClickThrough(on: boolean): Promise<void> {
  if (inTauri) return invoke("set_click_through", { on });
  mockView = { click_through: on };
}

// ---- fight history ----

// Browser preview: a few made-up fights over the last days.
let mockHistory: Encounter[] = Array.from({ length: 12 }, (_, i) => {
  const f = encounter(i + 1, Date.now() - (i + 1) * 5 * 3_600_000, 40 + ((i * 37) % 150), true);
  f.main_target = ["Training Scarecrow", "Kromede", "Debilkarim"][i % 3];
  return f;
});

function meta(f: Encounter): FightMeta {
  return {
    id: f.id,
    start_ms: f.start_ms,
    end_ms: f.end_ms,
    duration_s: f.duration_s,
    target: f.main_target,
    total_damage: f.total_damage,
    party_size: f.players.length,
    deaths: f.deaths.length,
    self_dps: f.players.find((p) => p.is_self)?.dps ?? null,
  };
}

export async function listFights(filter: HistoryFilter): Promise<HistoryPage> {
  if (inTauri) return invoke<HistoryPage>("list_fights", { filter });
  const t = filter.target?.trim().toLowerCase();
  const all = mockHistory
    .filter((f) => (!t || f.main_target?.toLowerCase().includes(t)) && f.start_ms >= (filter.since_ms ?? 0))
    .map(meta);
  const offset = filter.offset ?? 0;
  return { fights: all.slice(offset, offset + (filter.limit || 100)), total: all.length };
}

export async function getFight(id: number): Promise<Encounter | null> {
  if (inTauri) return invoke<Encounter | null>("get_fight", { id });
  return structuredClone(mockHistory.find((f) => f.id === id) ?? null);
}

export async function deleteFights(ids: number[]): Promise<void> {
  if (inTauri) await invoke("delete_fights", { ids });
  else mockHistory = mockHistory.filter((f) => !ids.includes(f.id));
  historyChanged.forEach((f) => f());
}

export async function deleteAllFights(): Promise<void> {
  if (inTauri) await invoke("delete_all_fights");
  else mockHistory = [];
  historyChanged.forEach((f) => f());
}

const historyChanged = new Set<() => void>();

/** Calls `onChange` whenever fights are saved or deleted. */
export function onHistoryChange(onChange: () => void) {
  let stop: (() => void) | undefined;
  onMounted(async () => {
    historyChanged.add(onChange);
    // deletes notify locally; saves come from the Rust side
    if (inTauri) stop = await listen<null>("history", onChange);
  });
  onUnmounted(() => {
    historyChanged.delete(onChange);
    stop?.();
  });
}

/** Marks an NPC (by mob code) as a boss or not; null goes back to automatic. */
export async function markBoss(code: number, boss: boolean | null): Promise<void> {
  if (inTauri) await invoke("mark_boss", { code, boss });
}

/** Saves your NPC names and boss marks to a file; returns its path. */
export async function exportNpcs(): Promise<string> {
  return inTauri ? invoke<string>("export_npcs") : "a2meter-npc-names.json";
}

/** Names an NPC by mob code, in live fights and saved history ("" resets it). */
export async function nameNpc(code: number, name: string): Promise<void> {
  if (inTauri) await invoke("name_npc", { code, name });
  else mockHistory.filter((f) => f.main_target_code === code).forEach((f) => (f.main_target = name || `NPC ${code}`));
  historyChanged.forEach((f) => f());
}
