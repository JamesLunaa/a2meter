//! Text output shared by `replay` and `live`.

use a2capture::FlowStats;
use a2combat::EncounterSummary;

pub fn print_flows(flows: &[FlowStats], all_flows: bool) {
    for f in flows.iter().filter(|f| all_flows || f.game) {
        let (c, s) = (
            f.client.map(|a| a.to_string()).unwrap_or_default(),
            f.server.map(|a| a.to_string()).unwrap_or_default(),
        );
        println!(
            "  {} {c} ← {s}: {} frames, {} messages ({} v1, {} malformed), {} bad frames, {} skipped bytes, {} gaps",
            if f.game { "game " } else { "other" },
            f.frames,
            f.messages,
            f.v1_messages,
            f.malformed,
            f.bad_frames,
            f.skipped_bytes,
            f.gaps
        );
    }
}

pub fn clock(ms: i64) -> String {
    let s = ms.div_euclid(1000).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

pub fn duration(s: f64) -> String {
    let s = s.round() as i64;
    if s >= 60 {
        format!("{}m{:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

pub fn num(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn pct(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

pub fn print_encounter(e: &EncounterSummary) {
    println!(
        "\nEncounter {}  {}  {}  target {}  total {}",
        e.id,
        clock(e.start_ms),
        duration(e.duration_s),
        e.main_target.as_deref().unwrap_or("-"),
        num(e.total_damage)
    );
    let header = [
        "", "name", "damage", "dps", "share", "crit", "back", "perf", "block", "parry", "evade",
        "heal", "overheal", "taken", "deaths",
    ];
    let rows: Vec<Vec<String>> = e
        .players
        .iter()
        .enumerate()
        .map(|(i, p)| {
            vec![
                (i + 1).to_string(),
                if p.is_self {
                    format!("{} (you)", p.name)
                } else {
                    p.name.clone()
                },
                num(p.damage),
                num(p.dps.round() as u64),
                pct(p.share),
                pct(p.critical_rate),
                pct(p.back_rate),
                pct(p.perfect_rate),
                pct(p.block_rate),
                pct(p.parry_rate),
                pct(p.evade_rate),
                num(p.heal_effective),
                num(p.overheal),
                num(p.damage_taken),
                p.deaths.to_string(),
            ]
        })
        .collect();
    let widths: Vec<usize> = (0..header.len())
        .map(|c| {
            rows.iter()
                .map(|r| r[c].chars().count())
                .chain([header[c].len()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |cells: Vec<&str>| {
        let parts: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(c, s)| {
                if c == 1 {
                    format!("{s:<w$}", w = widths[c])
                } else {
                    format!("{s:>w$}", w = widths[c])
                }
            })
            .collect();
        println!("  {}", parts.join("  "));
    };
    line(header.to_vec());
    for r in &rows {
        line(r.iter().map(String::as_str).collect());
    }

    for p in e.players.iter().filter(|p| !p.heals_given.is_empty()) {
        let given: Vec<String> = p
            .heals_given
            .iter()
            .map(|h| format!("{} {}", h.name, num(h.effective)))
            .collect();
        println!("  {} healed: {}", p.name, given.join(", "));
    }
    for d in &e.deaths {
        let hits: Vec<String> = d
            .last_hits
            .iter()
            .map(|h| format!("{} {}", h.source_name, num(h.amount)))
            .collect();
        println!(
            "  † {}  {} killed by {}  (last hits: {})",
            clock(d.at_ms),
            d.name,
            d.killer_name.as_deref().unwrap_or("?"),
            if hits.is_empty() {
                "-".into()
            } else {
                hits.join(", ")
            }
        );
    }
}
