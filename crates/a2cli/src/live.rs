//! `a2meter-cli live`: capture, show the running fight, record raw traffic for checking.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use a2capture::live::Live;
use a2capture::{npcap, procnet};
use a2combat::{Config, EncounterSummary, Engine};

use crate::render;

pub struct LiveArgs {
    pub record: bool,
    pub out_dir: Option<PathBuf>,
    pub device: Option<String>,
    pub filter: Option<String>,
    pub timeout_s: i64,
    pub interval_s: u64,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// `YYYYMMDD_HHMMSS` in UTC.
fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}_{:02}{:02}{:02}",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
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
    npcap::prepare()?;
    enable_ansi();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        ctrlc::set_handler(move || stop.store(true, Ordering::SeqCst))
            .map_err(|e| e.to_string())?;
    }

    // On Windows, follow the game process unless a filter was given.
    let mut game = procnet::game_connections();
    if args.filter.is_none() && cfg!(windows) && game.is_empty() {
        println!(
            "Waiting for {} (start the game, Ctrl+C to quit)…",
            procnet::GAME_EXE
        );
        while game.is_empty() {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(2));
            game = procnet::game_connections();
        }
    }

    let started = now_ms();
    let out_dir = args.out_dir.clone().unwrap_or_else(default_out_dir);
    let record = if args.record {
        std::fs::create_dir_all(&out_dir)
            .map_err(|e| format!("can't create {}: {e}", out_dir.display()))?;
        Some(out_dir.join(format!("a2meter_{}.pcap", stamp(started))))
    } else {
        None
    };
    let mut live = Live::open(
        args.device.as_deref(),
        args.filter.as_deref(),
        &game,
        record.as_deref(),
    )?;
    let mut engine = Engine::new(Config {
        idle_timeout_ms: args.timeout_s * 1000,
        ..Config::default()
    });

    let interval = Duration::from_secs(args.interval_s.max(1));
    let mut last_draw: Option<Instant> = None;
    let mut out = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        live.poll(&mut out)?;
        for (ts, msg) in out.drain(..) {
            engine.handle(ts, &msg);
        }
        engine.tick(now_ms());
        if last_draw.is_none_or(|t| t.elapsed() >= interval) {
            draw(&live, &engine, record.as_deref());
            live.flush();
            last_draw = Some(Instant::now());
        }
    }

    engine.close();
    live.flush();
    print!("\x1b[2J\x1b[H");
    println!(
        "Stopped. {} packets captured on {}.",
        live.packets,
        live.device()
    );
    render::print_flows(&live.flows(), false);
    for enc in engine.finished() {
        render::print_encounter(enc);
    }
    if engine.finished().is_empty() {
        println!("\nNo encounters.");
    }
    if let Some(path) = &record {
        let json = path.with_extension("encounters.json");
        let text = serde_json::to_string_pretty(engine.finished()).expect("summaries serialize");
        std::fs::write(&json, text).map_err(|e| format!("can't write {}: {e}", json.display()))?;
        println!(
            "\nRecording: {}\nResults:   {}",
            path.display(),
            json.display()
        );
    }
    Ok(())
}

fn draw(live: &Live, engine: &Engine, record: Option<&Path>) {
    let mut s = String::from("\x1b[2J\x1b[H");
    let servers: Vec<String> = live.servers().iter().map(ToString::to_string).collect();
    let game_flows = live.flows().iter().filter(|f| f.game).count();
    s += &format!(
        "a2meter  |  {}  |  servers: {}  |  {} packets, {} game connection(s)\n",
        live.device(),
        if servers.is_empty() {
            "any".into()
        } else {
            servers.join(", ")
        },
        live.packets,
        game_flows
    );
    if let Some(p) = record {
        s += &format!("recording to {}\n", p.display());
    }
    s += "Ctrl+C to stop\n";
    print!("{s}");
    match engine.current() {
        Some(enc) => render::print_encounter(&enc),
        None => println!("\nNo fight right now."),
    }
    let finished = engine.finished();
    if !finished.is_empty() {
        println!("\nFinished fights:");
        for e in finished.iter().rev().take(5) {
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

#[cfg(test)]
mod tests {
    use super::stamp;

    #[test]
    fn stamps() {
        assert_eq!(stamp(0), "19700101_000000");
        assert_eq!(stamp(1_765_035_045_000), "20251206_153045");
        assert_eq!(stamp(951_782_400_000), "20000229_000000");
    }
}
