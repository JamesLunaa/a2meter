use a2combat::EncounterSummary;
use a2store::{Filter, Store};
use serde_json::json;

fn fight(start_ms: i64, target: Option<&str>, damage: u64) -> EncounterSummary {
    let player = json!({
        "id": 1, "name": "Me", "is_self": true, "damage": damage, "dps": damage as f64 / 30.0,
        "share": 1.0, "active_s": 30.0, "hits": 10, "attempts": 10,
        "critical_rate": 0.5, "back_rate": 0.0, "perfect_rate": 0.1, "double_rate": 0.0,
        "block_rate": 0.0, "parry_rate": 0.0, "evade_rate": 0.0,
        "heal_raw": 0, "heal_effective": 0, "overheal": 0, "hps": 0.0,
        "heals_given": [], "damage_taken": 0, "deaths": 0
    });
    serde_json::from_value(json!({
        "id": 7, "start_ms": start_ms, "end_ms": start_ms + 30_000, "duration_s": 30.0,
        "finished": true, "main_target": target, "total_damage": damage,
        "players": [player], "deaths": []
    }))
    .unwrap()
}

#[test]
fn save_get_and_list_newest_first() {
    let s = Store::open_in_memory().unwrap();
    let a = s
        .save(&fight(1_000, Some("Training Scarecrow"), 500))
        .unwrap();
    let b = s.save(&fight(2_000, Some("Boss"), 900)).unwrap();

    let page = s.list(&Filter::default()).unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(
        page.fights.iter().map(|f| f.id).collect::<Vec<_>>(),
        vec![b, a]
    );
    assert_eq!(page.fights[0].self_dps, Some(30.0));
    assert_eq!(page.fights[0].party_size, 1);

    let got = s.get(a).unwrap().unwrap();
    assert_eq!(got.id, a as u64, "history id replaces the session id");
    let mut want = fight(1_000, Some("Training Scarecrow"), 500);
    want.id = a as u64;
    assert_eq!(got, want);
    assert!(s.get(999).unwrap().is_none());
}

#[test]
fn filters_and_paging() {
    let s = Store::open_in_memory().unwrap();
    for i in 0..5 {
        s.save(&fight(i * 1_000, Some("Training Scarecrow"), 100))
            .unwrap();
    }
    s.save(&fight(10_000, Some("Boss"), 100)).unwrap();
    s.save(&fight(11_000, None, 100)).unwrap();

    let by_name = |t: &str| Filter {
        target: Some(t.into()),
        ..Filter::default()
    };
    assert_eq!(s.list(&by_name("scarecrow")).unwrap().total, 5);
    assert_eq!(
        s.list(&by_name("  ")).unwrap().total,
        7,
        "blank = no filter"
    );
    assert_eq!(s.list(&by_name("%")).unwrap().total, 0, "no wildcards");

    let recent = Filter {
        since_ms: Some(4_000),
        ..Filter::default()
    };
    assert_eq!(s.list(&recent).unwrap().total, 3);

    let page = s
        .list(&Filter {
            limit: 2,
            offset: 2,
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(page.total, 7);
    assert_eq!(
        page.fights.iter().map(|f| f.start_ms).collect::<Vec<_>>(),
        vec![4_000, 3_000]
    );
}

#[test]
fn delete_prune_and_reopen() {
    let path = std::env::temp_dir().join(format!("a2store-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let s = Store::open(&path).unwrap();
        let a = s.save(&fight(1_000, None, 1)).unwrap();
        s.save(&fight(2_000, None, 1)).unwrap();
        s.save(&fight(3_000, None, 1)).unwrap();
        assert_eq!(s.delete(&[a, 12345]).unwrap(), 1);
        assert_eq!(s.prune(2_500).unwrap(), 1);
    }
    let s = Store::open(&path).unwrap();
    let left = s.list(&Filter::default()).unwrap();
    assert_eq!(
        left.fights.iter().map(|f| f.start_ms).collect::<Vec<_>>(),
        vec![3_000]
    );
    assert_eq!(s.delete_all().unwrap(), 1);
    assert_eq!(s.list(&Filter::default()).unwrap().total, 0);
    drop(s);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn rename_target_by_mob_code() {
    let s = Store::open_in_memory().unwrap();
    let mut f = fight(1_000, Some("NPC 2400032"), 10);
    f.main_target_code = Some(2_400_032);
    let a = s.save(&f).unwrap();
    s.save(&fight(2_000, Some("Boss"), 10)).unwrap();
    let mut add = fight(3_000, Some("Boss"), 10);
    add.targets = serde_json::from_value(json!([{
        "id": 5, "name": "NPC 2400032", "mob_code": 2400032, "damage": 3,
        "duration_s": 1.0, "players": []
    }]))
    .unwrap();
    let c = s.save(&add).unwrap();
    assert_eq!(s.rename_target(2_400_032, "Training Scarecrow").unwrap(), 2);
    let c = s.get(c).unwrap().unwrap();
    assert_eq!(
        c.main_target.as_deref(),
        Some("Boss"),
        "other main targets stay"
    );
    assert_eq!(c.targets[0].name, "Training Scarecrow");
    assert_eq!(
        s.get(a).unwrap().unwrap().main_target.as_deref(),
        Some("Training Scarecrow")
    );
    let page = s
        .list(&Filter {
            target: Some("scarecrow".into()),
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(page.fights.len(), 1);
}

#[test]
fn upgrades_a_file_without_target_codes() {
    let path = std::env::temp_dir().join(format!("a2store-old-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE fights (id INTEGER PRIMARY KEY, start_ms INTEGER NOT NULL,
             end_ms INTEGER NOT NULL, duration_s REAL NOT NULL, target TEXT,
             total_damage INTEGER NOT NULL, party_size INTEGER NOT NULL,
             deaths INTEGER NOT NULL, self_dps REAL, data TEXT NOT NULL)",
        )
        .unwrap();
    }
    let s = Store::open(&path).unwrap();
    s.save(&fight(1_000, None, 1)).unwrap();
    assert_eq!(s.list(&Filter::default()).unwrap().total, 1);
    drop(s);
    std::fs::remove_file(&path).unwrap();
}
