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
    assert!(String::from_utf8_lossy(&old.stderr).contains("use --deck scion"));
    let new = run("scion");
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(!new.stdout.is_empty());
}
