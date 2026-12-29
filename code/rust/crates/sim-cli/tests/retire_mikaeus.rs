//! 2026-12-28: JD merged the Mikaeus, the Unhallowed deck into Lurrus of the Dream-Den (key `lurrus`, now Bracket 4 against
//! t4-t5). `--deck mikaeus` and the older spelling `bontu` are refused with a pointer to `lurrus`, and both old lists are
//! still test seats (`mikaeus_retired`, `lurrus_edicts_retired`, `testkit::retired_decks`).

use serde_json::Value;
use std::process::{Command, Output};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_commander-sim")).current_dir(root()).args(args).output().unwrap()
}

#[test]
fn the_old_keys_are_refused_with_a_pointer_to_lurrus() {
    for key in ["mikaeus", "bontu"] {
        let old = run(&["--deck", key, "--cards"]);
        assert!(!old.status.success(), "{key}");
        let err = String::from_utf8_lossy(&old.stderr);
        assert!(err.contains("2026-12-28") && err.contains("use --deck lurrus"), "{key}: {err}");
        assert!(old.stdout.is_empty(), "a refused key lists nothing");
    }
    let new = run(&["--deck", "lurrus", "--cards"]);
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(!new.stdout.is_empty());
}

#[test]
fn the_retired_seat_keys_are_not_cli_decks() {
    for key in ["mikaeus_retired", "lurrus_edicts_retired"] {
        let out = run(&["--deck", key, "--cards"]);
        assert!(!out.status.success(), "{key}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(&format!("invalid choice: '{key}'")), "{err}");
    }
}

#[test]
fn decks_json_has_the_merged_deck_and_no_mikaeus_key() {
    let text = std::fs::read_to_string(root().join("data/decks.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let mine = doc["mine"].as_array().unwrap();
    assert_eq!(mine.len(), 7);
    assert!(mine.iter().all(|d| d["key"] != "mikaeus"));
    let lurrus = mine.iter().find(|d| d["key"] == "lurrus").unwrap();
    assert_eq!(lurrus["commander"], "Lurrus of the Dream-Den");
    assert_eq!(lurrus["tiers"], serde_json::json!(["t4", "t5"]));
    assert!(lurrus["cards"].as_array().unwrap().iter().any(|c| c == "Mikaeus, the Unhallowed"));
}

#[test]
fn the_old_lists_are_still_test_seats() {
    for (key, commander, ident) in [
        ("mikaeus_retired", "Mikaeus, the Unhallowed", "B"),
        ("lurrus_edicts_retired", "Lurrus of the Dream-Den", "WB"),
    ] {
        let d = sim_core::testkit::deck(key);
        assert_eq!(d.commander, commander);
        assert_eq!(d.ident.as_deref(), Some(ident));
        assert_eq!(d.cards.len(), 100);
        assert_eq!(d.tier.as_deref(), Some("retired"));
    }
}
