//! a2meter-cli: headless meter.
//! - `live`: capture and show fights, optionally recording raw game traffic for checking
//!   (default when started without arguments, e.g. by double-click).
//! - `replay`: run a recording through the meter.

mod live;
mod render;

use std::path::PathBuf;
use std::process::ExitCode;

use a2capture::offline::replay;
use a2combat::{Config, Engine};
use a2service::npcdata;

const USAGE: &str = "\
usage:
  a2meter-cli [live] [--record] [--out DIR] [--device NAME] [--filter BPF] [--timeout SECS] [--interval SECS] [--boss-only]
  a2meter-cli replay <capture.pcap|pcapng> [--json] [--timeout SECS] [--flows] [--boss-only]
  a2meter-cli devices

live (default):
  Waits for AION2.exe, captures its traffic (receive-only) and shows the running fight.
  Ctrl+C stops and prints every fight.
  --record        save the raw game traffic to 'recordings' next to this program, with a
                  results .json, so numbers can be checked later (may contain session
                  tokens: don't share it publicly)
  --out DIR       record to DIR instead (implies --record)
  --device NAME   capture device name or part of its description (see `devices`)
  --filter BPF    capture filter instead of following the game process
  --interval SECS screen refresh (default 1)

common:
  --timeout SECS  idle time that ends a fight (default 10)
  --boss-only     count only fights against bosses (hits on other NPCs are ignored)

replay:
  --json          print fights as JSON
  --flows         also list every TCP flow and whether it carried game traffic";

fn value<T: std::str::FromStr>(
    it: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<T, String> {
    it.next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("{flag} needs a value\n\n{USAGE}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let double_clicked = args.is_empty();
    let result = run(args);
    if let Err(msg) = &result {
        eprintln!("{msg}");
    }
    if double_clicked {
        // keep the console window open so the results can be read
        println!("\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let mut it = args.into_iter().peekable();
    let command = match it.peek().map(String::as_str) {
        Some("replay" | "live" | "devices") => it.next().unwrap_or_default(),
        Some("-h" | "--help") => return Err(USAGE.into()),
        _ => "live".into(),
    };
    match command.as_str() {
        "devices" => {
            for d in a2capture::npcap::prepare().and_then(|()| a2capture::live::list_devices())? {
                println!("{d}");
            }
            Ok(())
        }
        "replay" => run_replay(it),
        _ => run_live(it),
    }
}

fn run_live(mut it: impl Iterator<Item = String>) -> Result<(), String> {
    let mut a = live::LiveArgs {
        record: false,
        out_dir: None,
        device: None,
        filter: None,
        timeout_s: 10,
        interval_s: 1,
        boss_only: false,
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--record" => a.record = true,
            "--no-record" => a.record = false, // the default; kept for old shortcuts
            "--out" => {
                a.out_dir = Some(value::<PathBuf>(&mut it, "--out")?);
                a.record = true;
            }
            "--device" => a.device = Some(value(&mut it, "--device")?),
            "--filter" => a.filter = Some(value(&mut it, "--filter")?),
            "--timeout" => a.timeout_s = value(&mut it, "--timeout")?,
            "--interval" => a.interval_s = value(&mut it, "--interval")?,
            "--boss-only" => a.boss_only = true,
            _ => return Err(format!("unknown option {arg}\n\n{USAGE}")),
        }
    }
    live::run(a)
}

fn run_replay(mut it: impl Iterator<Item = String>) -> Result<(), String> {
    let (mut file, mut json, mut timeout_s, mut flows) = (None, false, 10i64, false);
    let mut boss_only = false;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--boss-only" => boss_only = true,
            "--flows" => flows = true,
            "--timeout" => timeout_s = value(&mut it, "--timeout")?,
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}\n\n{USAGE}")),
            _ => file = Some(PathBuf::from(arg)),
        }
    }
    let file = file.ok_or_else(|| USAGE.to_string())?;
    let mut engine = Engine::new(Config {
        idle_timeout_ms: timeout_s * 1000,
        ..Config::default()
    });
    engine.set_npc_names(npcdata::names(&Default::default()));
    engine.set_bosses(npcdata::bosses(&Default::default()));
    engine.set_boss_only(boss_only);
    let stats = replay(&file, |at, msg| engine.handle(at, msg))
        .map_err(|e| format!("can't read {}: {e}", file.display()))?;
    engine.close();

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(engine.finished()).expect("summaries serialize")
        );
        return Ok(());
    }
    let game = stats.flows.iter().filter(|f| f.game).count();
    println!(
        "{} packets ({} TCP), {} game flow(s)",
        stats.packets, stats.tcp_packets, game
    );
    render::print_flows(&stats.flows, flows);
    for enc in engine.finished() {
        render::print_encounter(enc);
    }
    if engine.finished().is_empty() {
        println!("\nNo encounters found.");
    }
    Ok(())
}
