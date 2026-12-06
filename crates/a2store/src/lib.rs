//! Fight history: every finished fight is kept in a local SQLite file. Nothing here touches
//! the network.
//!
//! Each fight is stored whole as JSON (`data`), plus a few columns for listing and filtering,
//! so the summary format can grow without schema changes.

use std::fmt;
use std::path::Path;

use a2combat::EncounterSummary;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS fights (
    id           INTEGER PRIMARY KEY,
    start_ms     INTEGER NOT NULL,
    end_ms       INTEGER NOT NULL,
    duration_s   REAL    NOT NULL,
    target       TEXT,
    total_damage INTEGER NOT NULL,
    party_size   INTEGER NOT NULL,
    deaths       INTEGER NOT NULL,
    self_dps     REAL,
    data         TEXT    NOT NULL,
    target_code  INTEGER
);
CREATE INDEX IF NOT EXISTS fights_start ON fights (start_ms);
";

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Data(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Db(e) => write!(f, "fight history: {e}"),
            Error::Data(e) => write!(f, "fight history data: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Data(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// One line of the fight list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FightMeta {
    pub id: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_s: f64,
    pub target: Option<String>,
    pub total_damage: u64,
    pub party_size: u32,
    pub deaths: u32,
    /// Your own DPS, when you took part.
    pub self_dps: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Part of the target name (case-insensitive).
    pub target: Option<String>,
    /// Only fights that started at or after this time.
    pub since_ms: Option<i64>,
    /// Page size; 0 means 100.
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    /// Newest first.
    pub fights: Vec<FightMeta>,
    /// Matching fights in total (for "load more").
    pub total: u64,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA)?;
        // files from before target codes were stored
        let has_code: bool = conn.query_row(
            "SELECT count(*) FROM pragma_table_info('fights') WHERE name = 'target_code'",
            [],
            |r| r.get(0),
        )?;
        if !has_code {
            conn.execute_batch("ALTER TABLE fights ADD COLUMN target_code INTEGER")?;
        }
        Ok(Self { conn })
    }

    /// Saves a finished fight and returns its history id.
    pub fn save(&self, fight: &EncounterSummary) -> Result<i64> {
        let self_dps = fight.players.iter().find(|p| p.is_self).map(|p| p.dps);
        self.conn.execute(
            "INSERT INTO fights
                (start_ms, end_ms, duration_s, target, total_damage, party_size, deaths, self_dps, data, target_code)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                fight.start_ms,
                fight.end_ms,
                fight.duration_s,
                fight.main_target,
                fight.total_damage as i64,
                fight.players.len() as i64,
                fight.deaths.len() as i64,
                self_dps,
                serde_json::to_string(fight)?,
                fight.main_target_code,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list(&self, filter: &Filter) -> Result<Page> {
        let target = filter
            .target
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        let since = filter.since_ms.unwrap_or(i64::MIN);
        let limit = if filter.limit == 0 { 100 } else { filter.limit };
        const WHERE: &str =
            "WHERE start_ms >= ?1 AND (?2 IS NULL OR instr(lower(target), lower(?2)) > 0)";

        let total: i64 = self.conn.query_row(
            &format!("SELECT count(*) FROM fights {WHERE}"),
            params![since, target],
            |r| r.get(0),
        )?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, start_ms, end_ms, duration_s, target, total_damage, party_size, deaths, self_dps
             FROM fights {WHERE} ORDER BY start_ms DESC, id DESC LIMIT ?3 OFFSET ?4"
        ))?;
        let fights = stmt
            .query_map(params![since, target, limit, filter.offset], |r| {
                Ok(FightMeta {
                    id: r.get(0)?,
                    start_ms: r.get(1)?,
                    end_ms: r.get(2)?,
                    duration_s: r.get(3)?,
                    target: r.get(4)?,
                    total_damage: r.get::<_, i64>(5)? as u64,
                    party_size: r.get(6)?,
                    deaths: r.get(7)?,
                    self_dps: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Page {
            fights,
            total: total as u64,
        })
    }

    /// A saved fight, with `id` set to its history id.
    pub fn get(&self, id: i64) -> Result<Option<EncounterSummary>> {
        let data: Option<String> = self
            .conn
            .query_row("SELECT data FROM fights WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        let Some(data) = data else {
            return Ok(None);
        };
        let mut fight: EncounterSummary = serde_json::from_str(&data)?;
        fight.id = id as u64;
        Ok(Some(fight))
    }

    /// Renames an NPC (mob code) in every saved fight: as the main target and in the
    /// per-target lists. Returns how many fights changed.
    pub fn rename_target(&self, mob_code: u32, name: &str) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        // candidates: fights against it, or mentioning the code anywhere in their targets
        let rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, data FROM fights WHERE target_code = ?1 OR instr(data, ?2) > 0",
            )?;
            stmt.query_map(params![mob_code, format!("\"mob_code\":{mob_code}")], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        let mut changed = 0;
        for (id, data) in rows {
            let mut fight: EncounterSummary = serde_json::from_str(&data)?;
            let mut hit = false;
            if fight.main_target_code == Some(mob_code) {
                fight.main_target = Some(name.to_owned());
                hit = true;
            }
            for t in &mut fight.targets {
                if t.mob_code == Some(mob_code) {
                    t.name = name.to_owned();
                    hit = true;
                }
            }
            if hit {
                tx.execute(
                    "UPDATE fights SET target = ?2, data = ?3 WHERE id = ?1",
                    params![id, fight.main_target, serde_json::to_string(&fight)?],
                )?;
                changed += 1;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Deletes these fights; returns how many existed.
    pub fn delete(&self, ids: &[i64]) -> Result<usize> {
        let mut n = 0;
        for id in ids {
            n += self
                .conn
                .execute("DELETE FROM fights WHERE id = ?1", [id])?;
        }
        Ok(n)
    }

    pub fn delete_all(&self) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM fights", [])?)
    }

    /// Deletes fights that started before `before_ms`.
    pub fn prune(&self, before_ms: i64) -> Result<usize> {
        Ok(self
            .conn
            .execute("DELETE FROM fights WHERE start_ms < ?1", [before_ms])?)
    }
}
