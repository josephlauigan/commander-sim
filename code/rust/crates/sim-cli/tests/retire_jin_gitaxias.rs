//! 2026-12-27: JD broke the Jin-Gitaxias, Progress Tyrant deck up and no deck replaces it. `--deck jin_gitaxias` (and
//! the older spelling `karn_reforged`) is refused without a pointer to another deck, and the old list is still a test
//! seat (`jin_gitaxias_retired`, `testkit::retired_decks`).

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
    for args in [
        ["--deck", "jin_gitaxias", "--cards"],
        ["--deck", "karn_reforged", "--cards"],
        ["--deck=karn_reforged", "--cards", "--games=1"],
    ] {
        let old = run(&args);
        assert!(!old.status.success(), "{args:?}");
        let err = String::from_utf8_lossy(&old.stderr);
        assert!(err.contains("broken up on 2026-12-27"), "{args:?}: {err}");
        assert!(err.contains("jin_gitaxias_retired"), "{args:?}: {err}");
        assert!(err.contains("--help lists the live decks"), "{args:?}: {err}");
        assert!(!err.contains("use --deck"), "{args:?}: {err}");
        assert!(old.stdout.is_empty(), "a refused key lists nothing: {}", String::from_utf8_lossy(&old.stdout));
    }
    // a different Karn deck key is not caught by the refusal
    let gilded = run(&["--deck", "karn_gilded", "--cards"]);
    assert!(!String::from_utf8_lossy(&gilded.stderr).contains("broken up"));
}

#[test]
fn the_retired_seat_key_is_not_a_cli_deck() {
    // a test seat only: the CLI gives the generic unknown-deck error, not the refusal text of the old key
    let out = run(&["--deck", "jin_gitaxias_retired", "--cards"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("invalid choice: 'jin_gitaxias_retired'"), "{err}");
    assert!(!err.contains("broken up"), "{err}");
}

#[test]
fn decks_json_has_eight_decks_and_no_jin_gitaxias() {
    let text = std::fs::read_to_string(root().join("data/decks.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let mine = doc["mine"].as_array().unwrap();
    assert_eq!(mine.len(), 8);
    assert!(mine.iter().all(|d| d["key"] != "jin_gitaxias"), "the jin_gitaxias key is gone from `mine`");
    assert!(mine.iter().all(|d| d["commander"] != "Jin-Gitaxias, Progress Tyrant"), "no deck replaces it");
}

#[test]
fn the_old_list_is_still_a_test_seat() {
    let d = sim_core::testkit::deck("jin_gitaxias_retired");
    assert_eq!(d.commander, "Jin-Gitaxias, Progress Tyrant");
    assert_eq!(d.ident.as_deref(), Some("U"));
    assert_eq!(d.cards.len(), 100);
    assert_eq!(d.cards.iter().filter(|c| *c == "Jin-Gitaxias, Progress Tyrant").count(), 1);
    assert_eq!(d.tier.as_deref(), Some("retired"));
}
