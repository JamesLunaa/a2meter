//! Capture (live, or a recording played back in real time) plus the combat engine on a
//! background thread. Front ends (CLI, app) read [`Snapshot`]s and send [`Service::reset`].

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use a2capture::live::Live;
use a2capture::{npcap, offline, procnet};
pub use a2combat::EncounterSummary;
use a2combat::{Config, Engine};
use serde::Serialize;

pub mod npcdata;

const PUBLISH_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone)]
pub enum Source {
    /// Capture the game. `filter = None` follows AION2.exe (Windows). `record_dir` saves the
    /// raw game traffic there as `a2meter_<time>.pcap`.
    Live {
        device: Option<String>,
        filter: Option<String>,
        record_dir: Option<PathBuf>,
    },
    /// Play a recording back; `speed` 1.0 = real time, 0 = as fast as possible.
    Replay { path: PathBuf, speed: f64 },
}

#[derive(Debug, Clone)]
pub struct Options {
    pub source: Source,
    pub idle_timeout_s: i64,
    /// Finished fights kept in snapshots (newest first).
    pub keep_finished: usize,
    /// Receives every fight once it finishes (e.g. to save it).
    pub on_finished: Option<Sender<EncounterSummary>>,
    /// NPC names by mob code (see [`npcdata::names`]).
    pub npc_names: HashMap<u32, String>,
    /// Mob codes that are (or aren't) bosses (see [`npcdata::bosses`]).
    pub bosses: HashMap<u32, bool>,
    /// Count only fights against bosses.
    pub boss_only: bool,
    /// Start counting fights right away (otherwise paused until [`Service::set_counting`]).
    pub counting: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Starting,
    WaitingForGame,
    Capturing,
    Replaying,
    Finished,
    Error,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub state: State,
    pub message: String,
    pub device: String,
    pub servers: Vec<String>,
    pub packets: u64,
    pub game_connections: usize,
    pub recording: Option<String>,
    /// Fights are being counted (false while paused).
    pub counting: bool,
    /// Only boss fights are counted.
    pub boss_only: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Snapshot {
    /// Increases with every publish, so consumers can skip unchanged snapshots.
    pub seq: u64,
    pub status: Status,
    pub current: Option<EncounterSummary>,
    /// Newest first.
    pub finished: Vec<EncounterSummary>,
}

enum Command {
    Reset,
    Stop,
    NpcNames(HashMap<u32, String>),
    Bosses(HashMap<u32, bool>),
    BossOnly(bool),
    Counting(bool),
}

pub struct Service {
    shared: Arc<Mutex<Snapshot>>,
    tx: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Service {
    pub fn start(opts: Options) -> Self {
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let (tx, rx) = mpsc::channel();
        let worker_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("a2meter-capture".into())
            .spawn(move || {
                let worker = Worker::new(worker_shared.clone(), rx, &opts);
                let run = std::panic::AssertUnwindSafe(|| worker.run(opts.source));
                if let Err(panic) = std::panic::catch_unwind(run) {
                    // keep the failure visible to the front end instead of a silent stall
                    let what = panic
                        .downcast_ref::<&str>()
                        .map(|s| s.to_string())
                        .or_else(|| panic.downcast_ref::<String>().cloned())
                        .unwrap_or_default();
                    let mut s = worker_shared.lock().unwrap_or_else(|e| e.into_inner());
                    s.seq += 1;
                    s.status.state = State::Error;
                    s.status.message = format!("internal error: {what}");
                }
            })
            .expect("spawn capture thread");
        Self {
            shared,
            tx,
            thread: Some(thread),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Ends the running fight now.
    pub fn reset(&self) {
        let _ = self.tx.send(Command::Reset);
    }

    /// Pauses or resumes counting fights; pausing ends the running fight. Traffic is still
    /// read while paused, so names and the party stay known.
    pub fn set_counting(&self, on: bool) {
        let _ = self.tx.send(Command::Counting(on));
    }

    /// Replaces the NPC names (mob code → name).
    pub fn set_npc_names(&self, names: HashMap<u32, String>) {
        let _ = self.tx.send(Command::NpcNames(names));
    }

    /// Replaces which mob codes are (or aren't) bosses.
    pub fn set_bosses(&self, bosses: HashMap<u32, bool>) {
        let _ = self.tx.send(Command::Bosses(bosses));
    }

    /// Counts only boss fights (on) or every fight (off).
    pub fn set_boss_only(&self, on: bool) {
        let _ = self.tx.send(Command::BossOnly(on));
    }

    /// Stops capturing (closing the running fight) and waits for the thread.
    pub fn stop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// `YYYYMMDD_HHMMSS` in UTC.
pub fn stamp(ms: i64) -> String {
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

struct Worker {
    shared: Arc<Mutex<Snapshot>>,
    rx: Receiver<Command>,
    engine: Engine,
    status: Status,
    keep: usize,
    seq: u64,
    stopped: bool,
    on_finished: Option<Sender<EncounterSummary>>,
    /// Finished fights already sent to `on_finished`.
    forwarded: usize,
}

impl Worker {
    fn new(shared: Arc<Mutex<Snapshot>>, rx: Receiver<Command>, opts: &Options) -> Self {
        let mut engine = Engine::new(Config {
            idle_timeout_ms: opts.idle_timeout_s * 1000,
            ..Config::default()
        });
        engine.set_npc_names(opts.npc_names.clone());
        engine.set_bosses(opts.bosses.clone());
        engine.set_boss_only(opts.boss_only);
        engine.set_counting(opts.counting);
        Self {
            shared,
            rx,
            engine,
            status: Status::default(),
            keep: opts.keep_finished,
            seq: 0,
            stopped: false,
            on_finished: opts.on_finished.clone(),
            forwarded: 0,
        }
    }

    fn run(mut self, source: Source) {
        match source {
            Source::Live {
                device,
                filter,
                record_dir,
            } => self.run_live(device, filter, record_dir),
            Source::Replay { path, speed } => self.run_replay(path, speed),
        }
        self.engine.close();
        if self.status.state != State::Error {
            self.status.state = State::Finished;
        }
        self.publish();
    }

    fn publish(&mut self) {
        if let Some(tx) = &self.on_finished {
            for fight in &self.engine.finished()[self.forwarded..] {
                let _ = tx.send(fight.clone());
            }
        }
        self.forwarded = self.engine.finished().len();
        self.seq += 1;
        self.status.counting = self.engine.counting();
        self.status.boss_only = self.engine.boss_only();
        let snap = Snapshot {
            seq: self.seq,
            status: self.status.clone(),
            current: self.engine.current(),
            finished: self
                .engine
                .finished()
                .iter()
                .rev()
                .take(self.keep)
                .cloned()
                .collect(),
        };
        if let Ok(mut s) = self.shared.lock() {
            *s = snap;
        }
    }

    fn fail(&mut self, message: String) {
        self.status.state = State::Error;
        self.status.message = message;
        self.publish();
    }

    /// Handles pending commands; `false` once a stop was requested.
    fn keep_going(&mut self) -> bool {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                Command::Reset => self.engine.close(),
                Command::Stop => self.stopped = true,
                Command::NpcNames(names) => self.engine.set_npc_names(names),
                Command::Bosses(bosses) => self.engine.set_bosses(bosses),
                Command::BossOnly(on) => self.engine.set_boss_only(on),
                Command::Counting(on) => self.engine.set_counting(on),
            }
        }
        !self.stopped
    }

    fn run_live(
        &mut self,
        device: Option<String>,
        filter: Option<String>,
        record_dir: Option<PathBuf>,
    ) {
        if let Err(e) = npcap::prepare() {
            return self.fail(e);
        }
        let mut game = procnet::game_connections();
        if filter.is_none() && cfg!(windows) && game.is_empty() {
            self.status.state = State::WaitingForGame;
            self.status.message = format!("Waiting for {}", procnet::GAME_EXE);
            self.publish();
            while game.is_empty() {
                std::thread::sleep(Duration::from_millis(500));
                if !self.keep_going() {
                    return;
                }
                game = procnet::game_connections();
            }
        }

        let record = match record_dir {
            Some(dir) => match std::fs::create_dir_all(&dir) {
                Ok(()) => Some(dir.join(format!("a2meter_{}.pcap", stamp(now_ms())))),
                Err(e) => return self.fail(format!("can't create {}: {e}", dir.display())),
            },
            None => None,
        };
        let mut live = match Live::open(
            device.as_deref(),
            filter.as_deref(),
            &game,
            record.as_deref(),
        ) {
            Ok(l) => l,
            Err(e) => return self.fail(e),
        };
        self.status = Status {
            state: State::Capturing,
            device: live.device().to_owned(),
            recording: record.map(|p| p.display().to_string()),
            ..Status::default()
        };
        self.publish();

        let mut out = Vec::new();
        let mut last = Instant::now();
        while self.keep_going() {
            if let Err(e) = live.poll(&mut out) {
                live.flush();
                return self.fail(e);
            }
            for (ts, msg) in out.drain(..) {
                self.engine.handle(ts, &msg);
            }
            self.engine.tick(now_ms());
            if last.elapsed() >= PUBLISH_EVERY {
                self.status.packets = live.packets;
                self.status.servers = live.servers().iter().map(ToString::to_string).collect();
                self.status.game_connections = live.flows().iter().filter(|f| f.game).count();
                self.publish();
                live.flush();
                last = Instant::now();
            }
        }
        live.flush();
    }

    fn run_replay(&mut self, path: PathBuf, speed: f64) {
        self.status = Status {
            state: State::Replaying,
            device: format!("replay of {}", path.display()),
            ..Status::default()
        };
        self.publish();
        let mut clock: Option<(i64, Instant)> = None;
        let mut last = Instant::now();
        let result = offline::replay_until(&path, |ts, msg| {
            let (t0, started) = *clock.get_or_insert((ts, Instant::now()));
            if speed > 0.0 {
                let due = Duration::from_millis(((ts - t0).max(0) as f64 / speed) as u64);
                while started.elapsed() < due {
                    if !self.keep_going() {
                        return ControlFlow::Break(());
                    }
                    std::thread::sleep((due - started.elapsed()).min(PUBLISH_EVERY));
                    self.engine
                        .tick(t0 + (started.elapsed().as_millis() as f64 * speed) as i64);
                    if last.elapsed() >= PUBLISH_EVERY {
                        self.publish();
                        last = Instant::now();
                    }
                }
            } else if !self.keep_going() {
                return ControlFlow::Break(());
            }
            self.status.packets += 1;
            self.engine.handle(ts, msg);
            ControlFlow::Continue(())
        });
        match result {
            Ok(stats) => {
                self.status.game_connections = stats.flows.iter().filter(|f| f.game).count()
            }
            Err(e) => self.fail(format!("can't read {}: {e}", path.display())),
        }
    }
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
