//! Read-only CLI checks for the live rename; these commands never start games.
use std::process::{Command, Output};

fn cards(key: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_commander-sim"))
        .args(["--deck", key, "--cards"])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
        .output()
        .unwrap()
}

#[test]
fn emiel_cards_mode_accepts_the_new_key_and_prints_the_new_list() {
    let out = cards("emiel");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    for name in ["Emiel the Blessed", "Mirri, Weatherlight Duelist", "Village Bell-Ringer", "Aura Shards"] {
        assert!(stdout.contains(name), "missing {name}: {stdout}");
    }
    assert!(!stdout.contains("Heliod, Sun-Crowned"));
}

#[test]
fn cards_mode_refuses_the_old_live_key_and_the_test_only_retired_key() {
    for key in ["trostani", "trostani_retired"] {
        let out = cards(key);
        assert!(!out.status.success(), "accepted {key}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("panicked"), "{stderr}");
    }
}

#[test]
fn unknown_deck_error_lists_emiel_instead_of_trostani() {
    let out = cards("not-a-deck");
    assert!(!out.status.success());
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("emiel"), "{text}");
    assert!(!text.contains("trostani"), "{text}");
}
