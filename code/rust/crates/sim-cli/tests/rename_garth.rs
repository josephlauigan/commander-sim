//! 2027-01-01: JD replaced the Korvold, Fae-Cursed King deck (key `korvold`) with Garth One-Eye (key `garth`). The old key is
//! refused with a pointer to the new one.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    Command::new(env!("CARGO_BIN_EXE_commander-sim")).current_dir(root).args(args).output().unwrap()
}

#[test]
fn korvold_is_refused_and_garth_lists_its_cards_without_playing() {
    for args in [vec!["--deck", "korvold", "--cards"], vec!["--deck=korvold", "--cards", "--games=1"]] {
        let old = run(&args);
        assert!(!old.status.success(), "{args:?}");
        assert!(String::from_utf8_lossy(&old.stderr).contains("use --deck garth"), "{args:?}");
        assert!(old.stdout.is_empty(), "a refused key lists nothing: {}", String::from_utf8_lossy(&old.stdout));
    }
    let new = run(&["--deck", "garth", "--cards"]);
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    let out = String::from_utf8_lossy(&new.stdout);
    assert!(out.starts_with("garth: ") && out.contains("Garth One-Eye"), "{out}");
}
