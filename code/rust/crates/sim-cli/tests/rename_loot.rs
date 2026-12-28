use std::process::Command;

#[test]
fn old_key_is_refused_and_new_key_lists_cards_without_playing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_commander-sim")).current_dir(&root).args(args).output().unwrap()
    };
    for args in [["--deck", "zirda", "--cards"], ["--deck=zirda", "--cards", "--games=1"]] {
        let old = run(&args);
        assert!(!old.status.success(), "{args:?}");
        let err = String::from_utf8_lossy(&old.stderr);
        assert!(err.contains("use --deck loot"), "{args:?}: {err}");
        assert!(err.contains("Loot, the Pathfinder"), "{args:?}: {err}");
        assert!(old.stdout.is_empty(), "{args:?}: {}", String::from_utf8_lossy(&old.stdout));
    }
    let new = run(&["--deck", "loot", "--cards"]);
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(String::from_utf8_lossy(&new.stdout).contains("Loot, the Pathfinder"));
}
