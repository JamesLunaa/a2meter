// Talks to the Rust side when running inside Tauri; otherwise serves a mock fight so the UI
// can be developed in a normal browser (`npm run dev`).
import { onMounted, onUnmounted, ref, type Ref } from "vue";
import { mockSnapshot } from "./mock";
import type { Settings, Snapshot, ViewState } from "./types";

export const inTauri = "__TAURI_INTERNALS__" in window;

const defaultSettings: Settings = {
  idle_timeout_s: 10,
  record: true,
  device: null,
  overlay_opacity: 0.85,
  overlay_scale: 1,
  start_in_overlay: false,
  hotkeys: { toggle_view: "Ctrl+Shift+M", click_through: "Ctrl+Shift+L", reset: "Ctrl+Shift+R" },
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
