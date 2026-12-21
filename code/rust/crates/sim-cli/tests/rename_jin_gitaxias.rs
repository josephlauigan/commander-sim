use std::process::Command;

#[test]
fn old_key_is_refused_and_new_key_lists_cards_without_playing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_commander-sim")).current_dir(&root).args(args).output().unwrap()
    };
    for args in [["--deck", "karn_reforged", "--cards"], ["--deck=karn_reforged", "--cards", "--games=1"]] {
        let old = run(&args);
        assert!(!old.status.success(), "{args:?}");
        assert!(String::from_utf8_lossy(&old.stderr).contains("use --deck jin_gitaxias"), "{args:?}");
    }
    let new = run(&["--deck", "jin_gitaxias", "--cards"]);
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    assert!(!new.stdout.is_empty());
    // a different Karn deck key is not caught by the refusal
    let gilded = run(&["--deck", "karn_gilded", "--cards"]);
    assert!(!String::from_utf8_lossy(&gilded.stderr).contains("use --deck jin_gitaxias"));
}
