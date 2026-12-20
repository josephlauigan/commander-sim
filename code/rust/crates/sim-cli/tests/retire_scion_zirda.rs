//! 2026-12-19: the Scion deck (Scion of the Ur-Dragon Dragons list) retired and the Zirda, the Dawnwaker deck took its
//! slot. `--deck scion` is refused with a pointer to `zirda`, `--deck zirda` lists the 100-card list without playing,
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
fn the_old_key_is_refused_with_a_pointer_to_zirda() {
    let old = run("scion");
    assert!(!old.status.success());
    let err = String::from_utf8_lossy(&old.stderr);
    assert!(err.contains("use --deck zirda"), "{err}");
    assert!(err.contains("scion_dragons_retired"), "{err}");
    assert!(old.stdout.is_empty(), "a refused key lists nothing: {}", String::from_utf8_lossy(&old.stdout));
    // the renamed-away `urdragon` key points at the live deck too
    let older = run("urdragon");
    assert!(!older.status.success());
    assert!(String::from_utf8_lossy(&older.stderr).contains("use --deck zirda"));
}

#[test]
fn the_retired_seat_key_is_not_a_cli_deck() {
    // a test seat only: the CLI gives the generic unknown-deck error, not the refusal text of the old key
    let out = run("scion_dragons_retired");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("invalid choice: 'scion_dragons_retired'"), "{err}");
    assert!(!err.contains("use --deck zirda"), "{err}");
}

#[test]
fn zirda_lists_its_cards_without_playing() {
    let new = run("zirda");
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    let out = String::from_utf8_lossy(&new.stdout);
    // 78 non-basic cards (the commander among them), Mountain and Plains
    assert!(out.starts_with("zirda: 80 unique cards"), "{out}");
    assert!(out.contains("Zirda, the Dawnwaker"), "{out}");
    assert!(out.contains("Mountain") && out.contains("Plains"), "{out}");
    assert!(
        out.contains("Game Changers per Scryfall (4): Enlightened Tutor, Gamble, Jeska's Will, Teferi's Protection"),
        "{out}"
    );
}

#[test]
fn decks_json_has_zirda_with_a_hundred_cards_and_no_scion() {
    let text = std::fs::read_to_string(root().join("data/decks.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let mine = doc["mine"].as_array().unwrap();
    assert_eq!(mine.len(), 9);
    assert!(mine.iter().all(|d| d["key"] != "scion"), "the scion key is gone from `mine`");
    let z = mine.iter().find(|d| d["key"] == "zirda").expect("zirda is in `mine`");
    assert_eq!(z["commander"], "Zirda, the Dawnwaker");
    assert_eq!(z["ident"], "WR");
    assert_eq!(z["tiers"], serde_json::json!(["t4", "t5"]));
    let cards: Vec<&str> = z["cards"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    assert_eq!(cards.len(), 100);
    assert_eq!(cards.iter().filter(|c| **c == "Zirda, the Dawnwaker").count(), 1, "Zirda commands, once");
    assert_eq!(cards.iter().filter(|c| **c == "Mountain").count(), 18);
    assert_eq!(cards.iter().filter(|c| **c == "Plains").count(), 4);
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
    let live = sim_core::testkit::deck("zirda");
    assert_eq!(live.commander, "Zirda, the Dawnwaker");
    assert_eq!(live.cards.len(), 100);
}
