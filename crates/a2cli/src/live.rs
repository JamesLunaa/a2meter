//! `a2meter-cli live`: capture, show the running fight, record raw traffic for checking.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use a2combat::EncounterSummary;
use a2service::{Options, Service, Snapshot, Source, State};

use crate::render;

pub struct LiveArgs {
    pub record: bool,
    pub out_dir: Option<PathBuf>,
    pub device: Option<String>,
    pub filter: Option<String>,
    pub timeout_s: i64,
    pub boss_only: bool,
    pub interval_s: u64,
}

fn default_out_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("recordings")))
        .unwrap_or_else(|| PathBuf::from("recordings"))
}

#[cfg(windows)]
fn enable_ansi() {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
        SetConsoleMode,
    };
    // SAFETY: querying and updating the mode of our own console handle.
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(out, &mut mode) != 0 {
            SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(windows))]
fn enable_ansi() {}

pub fn run(args: LiveArgs) -> Result<(), String> {
    enable_ansi();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        ctrlc::set_handler(move || stop.store(true, Ordering::SeqCst))
            .map_err(|e| e.to_string())?;
    }
    let record_dir = args
        .record
        .then(|| args.out_dir.clone().unwrap_or_else(default_out_dir));
    let mut service = Service::start(Options {
        source: Source::Live {
            device: args.device,
            filter: args.filter,
            record_dir,
        },
        idle_timeout_s: args.timeout_s,
        keep_finished: usize::MAX,
        on_finished: None,
        npc_names: a2service::npcdata::names(&Default::default()),
        bosses: a2service::npcdata::bosses(&Default::default()),
        boss_only: args.boss_only,
        counting: true,
    });

    let interval = Duration::from_secs(args.interval_s.max(1));
    let mut last_draw: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        let snap = service.snapshot();
        if snap.status.state == State::Error {
            return Err(snap.status.message);
        }
        if last_draw.is_none_or(|t| t.elapsed() >= interval) {
            draw(&snap);
            last_draw = Some(Instant::now());
        }
    }

    service.stop();
    let snap = service.snapshot();
    print!("\x1b[2J\x1b[H");
    println!(
        "Stopped. {} packets captured on {}.",
        snap.status.packets, snap.status.device
    );
    for enc in snap.finished.iter().rev() {
        render::print_encounter(enc);
    }
    if snap.finished.is_empty() {
        println!("\nNo encounters.");
    }
    if let Some(path) = &snap.status.recording {
        let path = PathBuf::from(path);
        let json = path.with_extension("encounters.json");
        let fights: Vec<&EncounterSummary> = snap.finished.iter().rev().collect();
        let text = serde_json::to_string_pretty(&fights).expect("summaries serialize");
        std::fs::write(&json, text).map_err(|e| format!("can't write {}: {e}", json.display()))?;
        println!(
            "\nRecording: {}\nResults:   {}",
            path.display(),
            json.display()
        );
    }
    Ok(())
}

fn draw(snap: &Snapshot) {
    let st = &snap.status;
    print!("\x1b[2J\x1b[H");
    if st.state == State::WaitingForGame || st.state == State::Starting {
        println!(
            "{} (start the game; Ctrl+C to quit)…",
            if st.message.is_empty() {
                "Starting"
            } else {
                &st.message
            }
        );
        return;
    }
    let servers = if st.servers.is_empty() {
        "any".into()
    } else {
        st.servers.join(", ")
    };
    println!(
        "a2meter  |  {}  |  servers: {servers}  |  {} packets, {} game connection(s)",
        st.device, st.packets, st.game_connections
    );
    if let Some(p) = &st.recording {
        println!("recording to {p}");
    }
    println!("Ctrl+C to stop");
    match &snap.current {
        Some(enc) => render::print_encounter(enc),
        None => println!("\nNo fight right now."),
    }
    if !snap.finished.is_empty() {
        println!("\nFinished fights:");
        for e in snap.finished.iter().take(5) {
            println!("  {}", one_line(e));
        }
    }
}

fn one_line(e: &EncounterSummary) -> String {
    let top = e.players.first().map_or(String::new(), |p| {
        format!("top {} {} dps", p.name, render::num(p.dps.round() as u64))
    });
    format!(
        "#{} {} {} {} total {} {}",
        e.id,
        render::clock(e.start_ms),
        render::duration(e.duration_s),
        e.main_target.as_deref().unwrap_or("-"),
        render::num(e.total_damage),
        top
    )
}
