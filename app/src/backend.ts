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

/** Live snapshot, updated ~4×/s. */
export function useSnapshot(): Ref<Snapshot | null> {
  const snap = ref<Snapshot | null>(null);
  let stop: (() => void) | undefined;
  onMounted(async () => {
    if (inTauri) {
      snap.value = await invoke<Snapshot>("get_snapshot");
      stop = await listen<Snapshot>("snapshot", (s) => (snap.value = s));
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
    settings.value = await getSettings();
    if (inTauri) stop = await listen<Settings>("settings", (s) => (settings.value = s));
  });
  onUnmounted(() => stop?.());
  return settings;
}

/** Overlay click-through state, pushed by the Rust side when the hotkey toggles it. */
export function useViewState(): Ref<ViewState> {
  const view = ref<ViewState>({ click_through: false });
  let stop: (() => void) | undefined;
  onMounted(async () => {
    view.value = inTauri ? await invoke<ViewState>("get_view_state") : mockView;
    if (inTauri) stop = await listen<ViewState>("view-state", (v) => (view.value = v));
  });
  onUnmounted(() => stop?.());
  return view;
}

export async function getSettings(): Promise<Settings> {
  return inTauri ? invoke<Settings>("get_settings") : structuredClone(mockSettings);
}

export async function saveSettings(settings: Settings): Promise<void> {
  if (inTauri) return invoke("save_settings", { settings });
  mockSettings = structuredClone(settings);
}

export async function resetFight(): Promise<void> {
  if (inTauri) return invoke("reset_fight");
}

/** Switch between the overlay and the main window. */
export async function toggleView(): Promise<void> {
  if (inTauri) return invoke("toggle_view");
}

export async function setClickThrough(on: boolean): Promise<void> {
  if (inTauri) return invoke("set_click_through", { on });
  mockView = { click_through: on };
}
