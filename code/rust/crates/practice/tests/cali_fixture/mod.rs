//! Test-only two-seat deck metadata; JD's owned decks remain Commander in repository data.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn data() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let real = root.join("data");
        let tmp = std::env::temp_dir().join(format!("practice-cali-fixture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let dir = tmp.join("data");
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(sim_core::layout::decklists(&root), tmp.join("decklists")).unwrap();
        for e in std::fs::read_dir(&real).unwrap().flatten() {
            let n = e.file_name();
            if n != "decks.json" && n != "images" && n != "saves" {
                std::os::unix::fs::symlink(e.path(), dir.join(&n)).unwrap();
            }
        }
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(real.join("decks.json")).unwrap()).unwrap();
        let deck = doc["mine"].as_array_mut().unwrap().iter_mut().find(|d| d["key"] == "tymna_esior").unwrap();
        deck["format"] = "cali".into();
        std::fs::write(dir.join("decks.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
        dir
    })
}
