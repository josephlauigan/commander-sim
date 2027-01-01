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
fn captain_sisay_cards_mode_accepts_the_new_key_and_prints_the_new_list() {
    let out = cards("captain_sisay");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    for name in ["Sword of Feast and Famine", "Mirri, Weatherlight Duelist", "Eternal Witness", "Yoshimaru, Ever Faithful"] {
        assert!(stdout.contains(name), "missing {name}: {stdout}");
    }
    assert!(!stdout.contains("Emiel the Blessed"));
    assert!(!stdout.contains("Mask of Memory"), "Mask of Memory left the list on 2027-01-01");
    assert!(!stdout.contains("Heliod, Sun-Crowned"));
    assert!(!stdout.contains("Wood Elves"), "Wood Elves left the list on 2026-12-27");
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
fn unknown_deck_error_lists_captain_sisay_instead_of_trostani() {
    let out = cards("not-a-deck");
    assert!(!out.status.success());
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("captain_sisay"), "{text}");
    assert!(!text.contains("trostani"), "{text}");
}
