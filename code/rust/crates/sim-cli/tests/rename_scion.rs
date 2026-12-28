use std::process::Command;

#[test]
fn old_key_is_refused_and_new_key_lists_cards_without_playing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let run = |key| {
        Command::new(env!("CARGO_BIN_EXE_commander-sim"))
            .current_dir(&root)
            .args(["--deck", key, "--cards"])
            .output()
            .unwrap()
    };
    let old = run("urdragon");
    assert!(!old.status.success());
    // 2026-12-19: the Scion deck retired, so `urdragon` points at the deck in its slot (`loot` since 2026-12-27)
    assert!(String::from_utf8_lossy(&old.stderr).contains("use --deck loot"));
    let new = run("loot");
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(!new.stdout.is_empty());
}
