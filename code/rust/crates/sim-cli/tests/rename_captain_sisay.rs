use std::process::Command;

#[test]
fn old_key_is_refused_and_new_key_lists_cards_without_playing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_commander-sim")).current_dir(&root).args(args).output().unwrap()
    };
    for args in [["--deck", "emiel", "--cards"], ["--deck=emiel", "--cards", "--games=1"]] {
        let old = run(&args);
        assert!(!old.status.success(), "{args:?}");
        assert!(String::from_utf8_lossy(&old.stderr).contains("use --deck captain_sisay"), "{args:?}");
    }
    let new = run(&["--deck", "captain_sisay", "--cards"]);
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(!new.stdout.is_empty());
}
