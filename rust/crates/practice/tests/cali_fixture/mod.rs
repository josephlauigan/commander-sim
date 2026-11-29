//! Test-only two-seat deck metadata; JD's owned decks remain Commander in repository data.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn data() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let real = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let dir = std::env::temp_dir().join(format!("practice-cali-fixture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(real.join("cards.json"), dir.join("cards.json")).unwrap();
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(real.join("decks.json")).unwrap()).unwrap();
        let deck = doc["mine"].as_array_mut().unwrap().iter_mut().find(|d| d["key"] == "tymna_thrasios").unwrap();
        deck["format"] = "cali".into();
        std::fs::write(dir.join("decks.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
        dir
    })
}
