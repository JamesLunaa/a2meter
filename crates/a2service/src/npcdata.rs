//! NPC names and bosses that ship with the meter (`data/npc-names.json`, built by
//! `a2 npc-names`), combined with the user's own names and boss marks.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

const BUNDLED_JSON: &str = include_str!("../../../data/npc-names.json");

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NpcInfo {
    pub name: Option<String>,
    #[serde(default)]
    pub boss: bool,
}

#[derive(Deserialize)]
struct File {
    npcs: HashMap<String, NpcInfo>,
}

/// Reads a names file (mob code → name, boss).
pub fn parse(json: &str) -> Result<HashMap<u32, NpcInfo>, String> {
    let file: File = serde_json::from_str(json).map_err(|e| e.to_string())?;
    file.npcs
        .into_iter()
        .map(|(code, info)| {
            let code = code.parse().map_err(|_| format!("bad mob code {code:?}"))?;
            Ok((code, info))
        })
        .collect()
}

/// Harder difficulties of a dungeon use the same boss under codes 10 000 and 20 000 higher
/// (e.g. 2300810, 2310810 and 2320810 are all Tiere). *(likely: every boss listed at more
/// than one difficulty follows it)*
const DIFFICULTY_STEPS: [u32; 2] = [10_000, 20_000];
const DUNGEON_CODES: std::ops::Range<u32> = 2_300_000..2_310_000;

/// Fills in harder-difficulty codes the list doesn't have from the normal one.
fn add_difficulties(list: &mut HashMap<u32, NpcInfo>) {
    let base: Vec<(u32, NpcInfo)> = list
        .iter()
        .filter(|(code, _)| DUNGEON_CODES.contains(code))
        .map(|(&code, info)| (code, info.clone()))
        .collect();
    for (code, info) in base {
        for step in DIFFICULTY_STEPS {
            list.entry(code + step).or_insert_with(|| info.clone());
        }
    }
}

/// The bundled list (checked by a test, so it always parses).
pub fn bundled() -> &'static HashMap<u32, NpcInfo> {
    static BUNDLED: LazyLock<HashMap<u32, NpcInfo>> = LazyLock::new(|| {
        let mut list = parse(BUNDLED_JSON).unwrap_or_default();
        add_difficulties(&mut list);
        list
    });
    &BUNDLED
}

/// Bundled names, overridden by the user's.
pub fn names(user: &HashMap<u32, String>) -> HashMap<u32, String> {
    let mut names: HashMap<u32, String> = bundled()
        .iter()
        .filter_map(|(&code, info)| Some((code, info.name.clone()?)))
        .collect();
    names.extend(user.iter().map(|(&k, v)| (k, v.clone())));
    names
}

/// Bundled bosses, overridden by the user's marks (a mark can also say "not a boss").
/// Codes in neither are judged by their HP.
pub fn bosses(user: &HashMap<u32, bool>) -> HashMap<u32, bool> {
    let mut bosses: HashMap<u32, bool> = bundled()
        .iter()
        .filter(|(_, info)| info.boss)
        .map(|(&code, _)| (code, true))
        .collect();
    bosses.extend(user);
    bosses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_list_parses() {
        let list = parse(BUNDLED_JSON).expect("data/npc-names.json");
        assert!(!list.is_empty());
        assert!(list.values().any(|n| n.boss));
    }

    #[test]
    fn user_entries_win() {
        let (&code, info) = bundled().iter().find(|(_, n)| n.boss).unwrap();
        let names = names(&HashMap::from([(code, "Mine".to_string())]));
        assert_eq!(names[&code], "Mine");
        assert!(info.name.is_some());
        assert!(bosses(&HashMap::new())[&code]);
        assert!(!bosses(&HashMap::from([(code, false)]))[&code]);
    }

    #[test]
    fn harder_difficulties_borrow_the_normal_entry() {
        let mut list = parse(
            r#"{"npcs": {"2300206": {"name": "Raur", "boss": true}, "2310206": {"name": "Other"}}}"#,
        )
        .unwrap();
        add_difficulties(&mut list);
        assert_eq!(list[&2320206].name.as_deref(), Some("Raur"));
        assert!(list[&2320206].boss);
        assert_eq!(
            list[&2310206].name.as_deref(),
            Some("Other"),
            "listed codes are kept"
        );
    }

    #[test]
    fn parse_reads_optional_fields() {
        let list =
            parse(r#"{"npcs": {"2300810": {"name": "Tiere", "boss": true}, "1": {"name": null}}}"#)
                .unwrap();
        assert_eq!(list[&2300810].name.as_deref(), Some("Tiere"));
        assert!(list[&2300810].boss);
        assert!(!list[&1].boss);
        assert!(parse(r#"{"npcs": {"x": {"name": "a"}}}"#).is_err());
    }
}
