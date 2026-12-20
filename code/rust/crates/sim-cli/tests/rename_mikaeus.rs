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
    let old = run("bontu");
    assert!(!old.status.success());
    assert!(String::from_utf8_lossy(&old.stderr).contains("deck key bontu was renamed to mikaeus; use --deck mikaeus"));
    let new = run("mikaeus");
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(!new.stdout.is_empty());
}
