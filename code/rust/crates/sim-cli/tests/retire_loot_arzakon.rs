//! 2026-12-30: JD broke up the Loot, the Pathfinder deck (key `loot`) and the Arzakon deck (key `arzakon`); their cards went
//! to the new Korvold and Vren decks. The old keys, and the older spellings that pointed at them, are refused without a
//! pointer to another deck, and both old lists are still test seats (`testkit::retired_decks`). Since 2027-01-01 the
//! `garth` deck holds Korvold's place (`rename_garth.rs`), and `garth`, an old spelling of `arzakon`, is a live key again.

use serde_json::Value;
use std::process::{Command, Output};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_commander-sim")).current_dir(root()).args(args).output().unwrap()
}

#[test]
fn the_old_keys_are_refused_without_a_replacement() {
    for (key, seat) in [
        ("loot", "loot_retired"),
        ("zirda", "loot_retired"),
        ("scion", "scion_dragons_retired"),
        ("urdragon", "broken up"),
        ("arzakon", "arzakon_retired"),
    ] {
        let eq = format!("--deck={key}");
        for args in [vec!["--deck", key, "--cards"], vec![eq.as_str(), "--cards", "--games=1"]] {
            let old = run(&args);
            assert!(!old.status.success(), "{args:?}");
            let err = String::from_utf8_lossy(&old.stderr);
            assert!(err.contains("broken up on 2026-12-30"), "{args:?}: {err}");
            assert!(err.contains(seat), "{args:?}: {err}");
            assert!(err.contains("--help lists the live decks"), "{args:?}: {err}");
            assert!(!err.contains("use --deck"), "{args:?}: {err}");
            assert!(old.stdout.is_empty(), "a refused key lists nothing: {}", String::from_utf8_lossy(&old.stdout));
        }
    }
}

#[test]
fn the_retired_seat_keys_are_not_cli_decks() {
    // test seats only: the CLI gives the generic unknown-deck error, not the refusal text of the old keys
    for key in ["loot_retired", "arzakon_retired", "scion_dragons_retired"] {
        let out = run(&["--deck", key, "--cards"]);
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(&format!("invalid choice: '{key}'")), "{err}");
        assert!(!err.contains("broken up"), "{err}");
    }
}

#[test]
fn the_new_decks_list_their_cards_without_playing() {
    for (key, commander) in [("garth", "Garth One-Eye"), ("vren", "Vren, the Relentless")] {
        let new = run(&["--deck", key, "--cards"]);
        assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
        let out = String::from_utf8_lossy(&new.stdout);
        assert!(out.starts_with(&format!("{key}: ")) && out.contains(commander), "{out}");
    }
}

#[test]
fn decks_json_has_the_new_decks_and_not_the_old_ones() {
    let text = std::fs::read_to_string(root().join("data/decks.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let mine = doc["mine"].as_array().unwrap();
    assert_eq!(mine.len(), 7);
    for key in ["loot", "zirda", "scion", "arzakon", "korvold"] {
        assert!(mine.iter().all(|d| d["key"] != key), "the {key} key is gone from `mine`");
    }
    for (key, commander, ident, tiers) in [
        ("garth", "Garth One-Eye", "WUBRG", ["t4", "t5"]),
        ("vren", "Vren, the Relentless", "UB", ["t3", "t4"]),
    ] {
        let d = mine.iter().find(|d| d["key"] == key).unwrap_or_else(|| panic!("{key} is in `mine`"));
        assert_eq!(d["commander"], commander);
        assert_eq!(d["ident"], ident);
        assert_eq!(d["tiers"], serde_json::json!(tiers));
        let cards = d["cards"].as_array().unwrap();
        assert_eq!(cards.len(), 100);
        assert_eq!(cards.iter().filter(|c| *c == commander).count(), 1, "{key}: the commander, once");
    }
}

#[test]
fn the_old_lists_are_still_test_seats() {
    for (key, commander, ident) in [
        ("loot_retired", "Loot, the Pathfinder", "URG"),
        ("arzakon_retired", "Arzakon", "WUBRG"),
        ("scion_dragons_retired", "Scion of the Ur-Dragon", "WUBRG"),
    ] {
        let d = sim_core::testkit::deck(key);
        assert_eq!(d.commander, commander);
        assert_eq!(d.ident.as_deref(), Some(ident));
        assert_eq!(d.cards.len(), 100);
        assert_eq!(d.cards.iter().filter(|c| *c == commander).count(), 1, "{key}: the commander, once");
        assert_eq!(d.tier.as_deref(), Some("retired"));
    }
}
