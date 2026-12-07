//! a2meter desktop app: an always-on-top overlay plus a normal window, fed by the capture
//! service. Nothing here talks to the network; the capture side is receive-only.
//!
//! Development: `A2METER_REPLAY=<recording.pcap>` plays a recording instead of capturing
//! (`A2METER_REPLAY_SPEED`, default 1 = real time).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod settings;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use a2service::{EncounterSummary, Options, Service, Snapshot, Source, npcdata};
use a2store::{Filter, Page, Store};
use serde::Serialize;
use serde::de::DeserializeOwned;
use settings::{OverlayMetric, OverlaySort, Settings};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_window_state::StateFlags;

const MAIN: &str = "main";
const OVERLAY: &str = "overlay";

#[derive(Debug, Clone, Copy)]
enum Action {
    ToggleView,
    ClickThrough,
    Reset,
    Counting,
}

type History = Result<Arc<Mutex<Store>>, String>;

struct AppState {
    service: Mutex<Service>,
    /// Saved fights; `Err` when the history file couldn't be opened.
    history: History,
    /// Every service sends its finished fights here; the saver thread stores them.
    fights_tx: Sender<EncounterSummary>,
    /// The user's NPC names and boss marks, saved in `npc_names_path` / `npc_bosses_path`.
    npcs: Mutex<UserNpcs>,
    npc_names_path: PathBuf,
    npc_bosses_path: PathBuf,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    recordings: PathBuf,
    click_through: AtomicBool,
    /// Fights are being counted (the Start/Pause state).
    counting: AtomicBool,
    hotkeys: Mutex<Vec<(Shortcut, Action)>>,
}

/// NPC names and boss marks the user gave, by mob code (they win over the bundled list).
#[derive(Debug, Clone, Default)]
struct UserNpcs {
    names: HashMap<u32, String>,
    bosses: HashMap<u32, bool>,
}

#[derive(Debug, Clone, Serialize)]
struct ViewState {
    click_through: bool,
}

fn source(s: &Settings, recordings: &Path) -> Source {
    if let Ok(path) = std::env::var("A2METER_REPLAY") {
        let speed = std::env::var("A2METER_REPLAY_SPEED")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0);
        return Source::Replay {
            path: path.into(),
            speed,
        };
    }
    Source::Live {
        device: s.device.clone(),
        filter: None,
        record_dir: s.record.then(|| recordings.to_path_buf()),
    }
}

fn start_service(
    s: &Settings,
    recordings: &Path,
    fights: &Sender<EncounterSummary>,
    npcs: &UserNpcs,
    counting: bool,
) -> Service {
    Service::start(Options {
        source: source(s, recordings),
        idle_timeout_s: s.idle_timeout_s,
        keep_finished: 50,
        on_finished: Some(fights.clone()),
        npc_names: npcdata::names(&npcs.names),
        bosses: npcdata::bosses(&npcs.bosses),
        boss_only: s.boss_only,
        counting,
    })
}

/// Reads a JSON file; missing or broken files give the default.
fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("can't save {}: {e}", path.display()))
}

fn open_history(app: &AppHandle) -> History {
    let path = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("history.sqlite");
    Store::open(&path)
        .map(|s| Arc::new(Mutex::new(s)))
        .map_err(|e| format!("can't open {}: {e}", path.display()))
}

/// Deletes fights older than the retention setting (0 days = keep all).
fn prune(store: &Store, days: u32) {
    if days > 0 {
        let _ = store.prune(a2service::now_ms() - i64::from(days) * 86_400_000);
    }
}

/// Saves finished fights as they arrive and tells the windows the history changed.
fn save_fights(app: AppHandle, history: Arc<Mutex<Store>>, rx: Receiver<EncounterSummary>) {
    for fight in rx {
        if fight.total_damage == 0 && fight.players.iter().all(|p| p.heal_effective == 0) {
            continue; // nothing happened worth keeping
        }
        let Ok(store) = history.lock() else { return };
        if let Err(e) = store.save(&fight) {
            eprintln!("{e}");
            continue;
        }
        let days = app
            .try_state::<AppState>()
            .and_then(|s| s.settings.lock().ok().map(|s| s.history_days))
            .unwrap_or(0);
        prune(&store, days);
        drop(store);
        let _ = app.emit("history", ());
    }
}

fn with_history<T>(
    state: &AppState,
    f: impl FnOnce(&Store) -> a2store::Result<T>,
) -> Result<T, String> {
    let history = state.history.as_ref().map_err(Clone::clone)?;
    let store = history.lock().map_err(|e| e.to_string())?;
    f(&store).map_err(|e| e.to_string())
}

/// `recordings` next to the exe when writable (portable use), else in the app data folder.
/// The folder itself is only created once something is recorded.
fn recordings_dir(app: &AppHandle) -> PathBuf {
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("recordings")));
    let writable = |d: &PathBuf| {
        let existed = d.exists();
        let ok = std::fs::create_dir_all(d).is_ok();
        if ok && !existed {
            let _ = std::fs::remove_dir(d); // only probing
        }
        ok
    };
    if let Some(dir) = beside_exe.filter(writable) {
        return dir;
    }
    app.path()
        .app_data_dir()
        .map(|d| d.join("recordings"))
        .unwrap_or_else(|_| PathBuf::from("recordings"))
}

// ---- commands ----

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    state
        .service
        .lock()
        .map(|s| s.snapshot())
        .unwrap_or_default()
}

/// Ends the running fight now and tells every window what happened (the button and the
/// hotkey both land here).
#[tauri::command]
fn reset_fight(app: AppHandle, state: State<'_, AppState>) {
    let Ok(service) = state.service.lock() else {
        return;
    };
    let running = service.snapshot().current.is_some();
    if running {
        service.reset();
    }
    let notice = if running {
        "Fight ended, saved to Fights"
    } else {
        "No fight running"
    };
    let _ = app.emit("notice", notice);
}

/// Starts or pauses counting fights (button and hotkey). Pausing ends the running fight;
/// traffic is still read so names and the party stay known.
#[tauri::command]
fn set_counting(app: AppHandle, state: State<'_, AppState>, on: bool) {
    state.counting.store(on, Ordering::SeqCst);
    if let Ok(service) = state.service.lock() {
        service.set_counting(on);
    }
    let notice = if on {
        "Counting started"
    } else {
        "Counting paused: fights aren't recorded"
    };
    let _ = app.emit("notice", notice);
}

#[tauri::command]
fn list_fights(state: State<'_, AppState>, filter: Filter) -> Result<Page, String> {
    with_history(&state, |s| s.list(&filter))
}

#[tauri::command]
fn get_fight(state: State<'_, AppState>, id: i64) -> Result<Option<EncounterSummary>, String> {
    with_history(&state, |s| s.get(id))
}

#[tauri::command]
fn delete_fights(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> Result<usize, String> {
    let n = with_history(&state, |s| s.delete(&ids))?;
    let _ = app.emit("history", ());
    Ok(n)
}

#[tauri::command]
fn delete_all_fights(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let n = with_history(&state, Store::delete_all)?;
    let _ = app.emit("history", ());
    Ok(n)
}

/// Names an NPC (by mob code) everywhere: live fights and saved history. An empty name
/// goes back to the bundled name, or "NPC <code>".
#[tauri::command]
fn name_npc(
    app: AppHandle,
    state: State<'_, AppState>,
    code: u32,
    name: String,
) -> Result<(), String> {
    let name: String = name.trim().chars().take(64).collect();
    let names = {
        let mut npcs = state.npcs.lock().map_err(|e| e.to_string())?;
        if name.is_empty() {
            npcs.names.remove(&code);
        } else {
            npcs.names.insert(code, name.clone());
        }
        npcs.names.clone()
    };
    save_json(&state.npc_names_path, &names)?;
    let names = npcdata::names(&names);
    let shown = names
        .get(&code)
        .cloned()
        .unwrap_or_else(|| format!("NPC {code}"));
    if let Ok(service) = state.service.lock() {
        service.set_npc_names(names);
    }
    with_history(&state, |s| s.rename_target(code, &shown))?;
    let _ = app.emit("history", ());
    Ok(())
}

/// Marks an NPC (by mob code) as a boss (true), not a boss (false), or clears the mark
/// (None: back to the bundled list or its HP).
#[tauri::command]
fn mark_boss(state: State<'_, AppState>, code: u32, boss: Option<bool>) -> Result<(), String> {
    let marks = {
        let mut npcs = state.npcs.lock().map_err(|e| e.to_string())?;
        match boss {
            Some(b) => npcs.bosses.insert(code, b),
            None => npcs.bosses.remove(&code),
        };
        npcs.bosses.clone()
    };
    save_json(&state.npc_bosses_path, &marks)?;
    if let Ok(service) = state.service.lock() {
        service.set_bosses(npcdata::bosses(&marks));
    }
    Ok(())
}

/// Writes the user's NPC names and boss marks to the Downloads folder (to share them for the
/// bundled list); returns the file's path.
#[tauri::command]
fn export_npcs(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let npcs = state.npcs.lock().map_err(|e| e.to_string())?.clone();
    let mut out: BTreeMap<u32, serde_json::Map<String, serde_json::Value>> = BTreeMap::new();
    for (code, name) in &npcs.names {
        out.entry(*code)
            .or_default()
            .insert("name".into(), name.clone().into());
    }
    for (code, boss) in &npcs.bosses {
        out.entry(*code)
            .or_default()
            .insert("boss".into(), (*boss).into());
    }
    if out.is_empty() {
        return Err("No names or boss marks to export yet".into());
    }
    let npcs: serde_json::Map<String, serde_json::Value> = out
        .into_iter()
        .map(|(code, entry)| (code.to_string(), entry.into()))
        .collect();
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().app_config_dir())
        .map_err(|e| e.to_string())?;
    let path = dir.join("a2meter-npc-names.json");
    save_json(&path, &serde_json::json!({ "npcs": npcs }))?;
    Ok(path.display().to_string())
}

/// Counts only boss fights (on) or every fight (off); from the overlay's own button.
#[tauri::command]
fn set_boss_only(app: AppHandle, state: State<'_, AppState>, on: bool) -> Result<(), String> {
    update_settings(&app, &state, |s| s.boss_only = on)?;
    if let Ok(service) = state.service.lock() {
        service.set_boss_only(on);
    }
    let notice = if on {
        "Boss only: other NPCs are ignored"
    } else {
        "Counting all fights"
    };
    let _ = app.emit("notice", notice);
    Ok(())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<(), String> {
    let new = settings.sanitized();
    register_hotkeys(&app, &new)?;
    new.save(&state.settings_path)
        .map_err(|e| format!("can't save settings: {e}"))?;
    let old = std::mem::replace(
        &mut *state.settings.lock().map_err(|e| e.to_string())?,
        new.clone(),
    );
    if old.capture_changed(&new) {
        let mut service = state.service.lock().map_err(|e| e.to_string())?;
        service.stop();
        let npcs = state.npcs.lock().map(|n| n.clone()).unwrap_or_default();
        let counting = state.counting.load(Ordering::SeqCst);
        *service = start_service(&new, &state.recordings, &state.fights_tx, &npcs, counting);
    } else if old.boss_only != new.boss_only
        && let Ok(service) = state.service.lock()
    {
        service.set_boss_only(new.boss_only);
    }
    if new.history_days != old.history_days
        && with_history(&state, |s| {
            prune(s, new.history_days);
            Ok(())
        })
        .is_ok()
    {
        let _ = app.emit("history", ());
    }
    let _ = app.emit("settings", &new);
    Ok(())
}

/// Changes only the overlay opacity (from the overlay's own slider).
#[tauri::command]
fn set_overlay_opacity(
    app: AppHandle,
    state: State<'_, AppState>,
    opacity: f64,
) -> Result<(), String> {
    update_settings(&app, &state, |s| s.overlay_opacity = opacity)
}

/// Changes only what the overlay shows per player (from the overlay's own button).
#[tauri::command]
fn set_overlay_metric(
    app: AppHandle,
    state: State<'_, AppState>,
    metric: OverlayMetric,
) -> Result<(), String> {
    update_settings(&app, &state, |s| s.overlay_metric = metric)
}

/// Changes only which overlay column ranks the players (from the overlay's column headers).
#[tauri::command]
fn set_overlay_sort(
    app: AppHandle,
    state: State<'_, AppState>,
    sort: OverlaySort,
) -> Result<(), String> {
    update_settings(&app, &state, |s| s.overlay_sort = sort)
}

/// Applies a change that needs no capture restart, saves it and tells every window.
fn update_settings(
    app: &AppHandle,
    state: &AppState,
    change: impl FnOnce(&mut Settings),
) -> Result<(), String> {
    let new = {
        let mut s = state.settings.lock().map_err(|e| e.to_string())?;
        change(&mut s);
        *s = s.clone().sanitized();
        s.clone()
    };
    new.save(&state.settings_path)
        .map_err(|e| format!("can't save settings: {e}"))?;
    let _ = app.emit("settings", &new);
    Ok(())
}

#[tauri::command]
fn get_view_state(state: State<'_, AppState>) -> ViewState {
    ViewState {
        click_through: state.click_through.load(Ordering::SeqCst),
    }
}

#[tauri::command]
fn set_click_through(app: AppHandle, on: bool) -> Result<(), String> {
    apply_click_through(&app, on)
}

#[tauri::command]
fn toggle_view(app: AppHandle) -> Result<(), String> {
    switch_view(&app).map_err(|e| e.to_string())
}

// ---- window handling ----

fn apply_click_through(app: &AppHandle, on: bool) -> Result<(), String> {
    let overlay = app.get_webview_window(OVERLAY).ok_or("no overlay window")?;
    overlay
        .set_ignore_cursor_events(on)
        .map_err(|e| e.to_string())?;
    app.state::<AppState>()
        .click_through
        .store(on, Ordering::SeqCst);
    let _ = app.emit("view-state", ViewState { click_through: on });
    Ok(())
}

/// Shows the overlay and hides the main window, or the other way round.
fn switch_view(app: &AppHandle) -> tauri::Result<()> {
    let (Some(main), Some(overlay)) = (
        app.get_webview_window(MAIN),
        app.get_webview_window(OVERLAY),
    ) else {
        return Ok(());
    };
    if overlay.is_visible()? {
        overlay.hide()?;
        main.show()?;
        main.unminimize()?;
        main.set_focus()?;
    } else {
        main.hide()?;
        overlay.show()?;
        overlay.set_always_on_top(true)?;
    }
    Ok(())
}

fn on_hotkey(app: &AppHandle, shortcut: &Shortcut) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let action = state
        .hotkeys
        .lock()
        .ok()
        .and_then(|h| h.iter().find(|(s, _)| s == shortcut).map(|(_, a)| *a));
    match action {
        Some(Action::ToggleView) => {
            let _ = switch_view(app);
        }
        Some(Action::ClickThrough) => {
            let on = !state.click_through.load(Ordering::SeqCst);
            let _ = apply_click_through(app, on);
        }
        Some(Action::Reset) => reset_fight(app.clone(), state),
        Some(Action::Counting) => {
            let on = !state.counting.load(Ordering::SeqCst);
            set_counting(app.clone(), state, on);
        }
        None => {}
    }
}

fn register_hotkeys(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let wanted = [
        (&s.hotkeys.toggle_view, Action::ToggleView),
        (&s.hotkeys.click_through, Action::ClickThrough),
        (&s.hotkeys.reset, Action::Reset),
        (&s.hotkeys.counting, Action::Counting),
    ];
    let mut parsed = Vec::new();
    for (text, action) in wanted {
        let shortcut: Shortcut = text.parse().map_err(|e| format!("hotkey {text:?}: {e}"))?;
        parsed.push((shortcut, action));
    }
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;
    let mut failed = Vec::new();
    for (shortcut, _) in &parsed {
        if let Err(e) = gs.register(*shortcut) {
            failed.push(format!("{shortcut}: {e}"));
        }
    }
    if let Some(state) = app.try_state::<AppState>()
        && let Ok(mut h) = state.hotkeys.lock()
    {
        *h = parsed;
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "some hotkeys couldn't be registered (in use by another program?): {}",
            failed.join("; ")
        ))
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() & !StateFlags::VISIBLE)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        on_hotkey(app, shortcut);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let npc_names_path = app.path().app_config_dir()?.join("npc_names.json");
            let npc_bosses_path = app.path().app_config_dir()?.join("npc_bosses.json");
            let npcs = UserNpcs {
                names: load_json(&npc_names_path),
                bosses: load_json(&npc_bosses_path),
            };
            let settings = Settings::load(&settings_path);
            let recordings = recordings_dir(&handle);
            let history = open_history(&handle);
            let (fights_tx, fights_rx) = mpsc::channel();
            match &history {
                Ok(store) => {
                    if let Ok(s) = store.lock() {
                        prune(&s, settings.history_days);
                    }
                    let (h, store) = (handle.clone(), store.clone());
                    std::thread::spawn(move || save_fights(h, store, fights_rx));
                }
                Err(e) => eprintln!("{e}"),
            }
            let counting = !settings.start_paused;
            let service = start_service(&settings, &recordings, &fights_tx, &npcs, counting);
            app.manage(AppState {
                service: Mutex::new(service),
                history,
                fights_tx,
                npcs: Mutex::new(npcs),
                npc_names_path,
                npc_bosses_path,
                settings: Mutex::new(settings.clone()),
                settings_path,
                recordings,
                click_through: AtomicBool::new(false),
                counting: AtomicBool::new(counting),
                hotkeys: Mutex::new(Vec::new()),
            });
            if settings.start_in_overlay {
                switch_view(&handle)?;
            }
            if let Err(e) = register_hotkeys(&handle, &settings) {
                eprintln!("{e}");
            }

            // closing the main window quits, even while the overlay is hidden
            if let Some(main) = app.get_webview_window(MAIN) {
                let h = handle.clone();
                main.on_window_event(move |e| {
                    if let WindowEvent::CloseRequested { .. } = e {
                        h.exit(0);
                    }
                });
            }

            // push snapshots to both windows: on change, and every 2 s for windows that
            // loaded late
            std::thread::spawn(move || {
                let mut last = 0;
                let mut sent = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let Some(state) = handle.try_state::<AppState>() else {
                        continue;
                    };
                    let snap = match state.service.lock() {
                        Ok(s) => s.snapshot(),
                        Err(_) => continue,
                    };
                    if snap.seq != last || sent.elapsed() >= Duration::from_secs(2) {
                        last = snap.seq;
                        sent = Instant::now();
                        let _ = handle.emit("snapshot", &snap);
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            reset_fight,
            set_counting,
            list_fights,
            get_fight,
            delete_fights,
            delete_all_fights,
            name_npc,
            mark_boss,
            export_npcs,
            set_boss_only,
            set_overlay_opacity,
            set_overlay_metric,
            set_overlay_sort,
            get_settings,
            save_settings,
            get_view_state,
            set_click_through,
            toggle_view
        ])
        .run(tauri::generate_context!())
        .expect("error while running a2meter");
}

#[cfg(test)]
mod tests {
    use tauri_plugin_global_shortcut::Shortcut;

    use crate::settings::Settings;

    #[test]
    fn default_hotkeys_parse() {
        let h = Settings::default().hotkeys;
        for text in [
            h.toggle_view,
            h.click_through,
            h.reset,
            h.counting,
            "Alt+F9".into(),
        ] {
            assert!(text.parse::<Shortcut>().is_ok(), "{text}");
        }
    }
}
