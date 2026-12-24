use std::process::Command;

#[test]
fn old_keys_are_refused_and_new_keys_list_cards_without_playing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let run = |key| {
        Command::new(env!("CARGO_BIN_EXE_commander-sim"))
            .current_dir(&root)
            .args(["--deck", key, "--cards"])
            .output()
            .unwrap()
    };
    for (old_key, new_key) in
        [("garth", "arzakon"), ("thraximundar", "lurrus"), ("emet_selch", "noctis"), ("ulamog", "molecule_man")]
    {
        let old = run(old_key);
        assert!(!old.status.success());
        assert!(String::from_utf8_lossy(&old.stderr).contains(&format!("use --deck {new_key}")));
        let new = run(new_key);
        assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
        assert!(!new.stdout.is_empty());
    }
}
