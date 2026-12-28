//! 2026-12-19: the Scion deck (Scion of the Ur-Dragon Dragons list) retired and the Zirda, the Dawnwaker deck took its
//! slot. 2026-12-27: that deck's commander became Loot, the Pathfinder and its key `loot`. `--deck scion` and
//! `--deck urdragon` are refused with a pointer to `loot`, `--deck loot` lists the 100-card list without playing,
//! and the old Dragons list is still a test seat (`scion_dragons_retired`, `testkit::retired_decks`).

use serde_json::Value;
use std::process::{Command, Output};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run(key: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_commander-sim"))
        .current_dir(root())
        .args(["--deck", key, "--cards"])
        .output()
        .unwrap()
}

#[test]
fn the_old_key_is_refused_with_a_pointer_to_loot() {
    let old = run("scion");
    assert!(!old.status.success());
    let err = String::from_utf8_lossy(&old.stderr);
    assert!(err.contains("use --deck loot"), "{err}");
    assert!(err.contains("scion_dragons_retired"), "{err}");
    assert!(old.stdout.is_empty(), "a refused key lists nothing: {}", String::from_utf8_lossy(&old.stdout));
    // the renamed-away `urdragon` key points at the live deck too
    let older = run("urdragon");
    assert!(!older.status.success());
    assert!(String::from_utf8_lossy(&older.stderr).contains("use --deck loot"));
}

#[test]
fn the_retired_seat_key_is_not_a_cli_deck() {
    // a test seat only: the CLI gives the generic unknown-deck error, not the refusal text of the old key
    let out = run("scion_dragons_retired");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("invalid choice: 'scion_dragons_retired'"), "{err}");
    assert!(!err.contains("use --deck loot"), "{err}");
}

#[test]
fn loot_lists_its_cards_without_playing() {
    let new = run("loot");
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    let out = String::from_utf8_lossy(&new.stdout);
    // 84 non-basic cards (the commander among them), Forest, Island and Mountain
    assert!(out.starts_with("loot: 87 unique cards"), "{out}");
    assert!(out.contains("Loot, the Pathfinder"), "{out}");
    assert!(out.contains("Forest") && out.contains("Island") && out.contains("Mountain"), "{out}");
    assert!(out.contains("Game Changers per Scryfall (2): Gamble, Jeska's Will"), "{out}");
}

#[test]
fn decks_json_has_loot_with_a_hundred_cards_and_no_scion_or_zirda() {
    let text = std::fs::read_to_string(root().join("data/decks.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let mine = doc["mine"].as_array().unwrap();
    assert_eq!(mine.len(), 8);
    assert!(mine.iter().all(|d| d["key"] != "scion"), "the scion key is gone from `mine`");
    assert!(mine.iter().all(|d| d["key"] != "zirda"), "the zirda key is gone from `mine`");
    let z = mine.iter().find(|d| d["key"] == "loot").expect("loot is in `mine`");
    assert_eq!(z["commander"], "Loot, the Pathfinder");
    assert_eq!(z["ident"], "URG");
    assert_eq!(z["tiers"], serde_json::json!(["t4", "t5"]));
    let cards: Vec<&str> = z["cards"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    assert_eq!(cards.len(), 100);
    assert_eq!(cards.iter().filter(|c| **c == "Loot, the Pathfinder").count(), 1, "Loot commands, once");
    assert_eq!(cards.iter().filter(|c| **c == "Forest").count(), 6);
    assert_eq!(cards.iter().filter(|c| **c == "Island").count(), 3);
    assert_eq!(cards.iter().filter(|c| **c == "Mountain").count(), 7);
    // no Scion card in the 99 that the retired list did not also play as a card: the old commander is not in it
    assert!(!cards.contains(&"Scion of the Ur-Dragon"));
}

#[test]
fn the_old_dragons_list_is_still_a_test_seat() {
    let d = sim_core::testkit::deck("scion_dragons_retired");
    assert_eq!(d.commander, "Scion of the Ur-Dragon");
    assert_eq!(d.cards.len(), 100);
    assert!(d.cards.iter().any(|c| c == "Scion of the Ur-Dragon"));
    assert_eq!(d.tier.as_deref(), Some("retired"));
    // the seat is not one of the live decks
    let live = sim_core::testkit::deck("loot");
    assert_eq!(live.commander, "Loot, the Pathfinder");
    assert_eq!(live.cards.len(), 100);
}
