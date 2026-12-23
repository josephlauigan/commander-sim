//! The deck guides in `decklists/JD/` describe only the current list: `cardgen::guides` finds change history in one, and
//! `cardgen validate` fails on it.

use cardgen::data::{Project, load_my_decks};
use cardgen::guides::{guide_files, problems};
use std::path::{Path, PathBuf};
use std::process::Command;

fn real() -> Project {
    Project::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
}

fn found(text: &str) -> Vec<(usize, String)> {
    problems(text).into_iter().map(|p| (p.line, p.matched)).collect()
}

#[test]
fn each_kind_of_history_is_caught() {
    for (text, matched) in [
        ("Treasure (2026-12-21): Treachery.", "2026-12-21"),
        ("Planar Bridge (repeatable tutor, since 2026-12-20).", "2026-12-20"),
        ("The script is in `saves/2026-12-20-karn-jin/`.", "2026-12-20"),
        ("The bracket waits for the 2026-12-14 Brackets update.", "2026-12-14"),
        ("Wizards' 2026-12-14 ruling about this list.", "2026-12-14"),
        ("Transmute Artifact => Muddle the Mixture.", "Artifact => Muddle"),
        ("**Buried Ruin**=>**Island**", "Ruin**=>**Island**"),
        ("Command Beacon and Cavern of Souls left the list.", "left the list"),
        ("Fetched before Lattice joined the list.", "joined the list"),
        ("Emiel was the commander until December.", "was the commander until"),
        ("Vault of the Archangel was replaced by Rogue's Passage.", "was replaced by"),
        ("It replaced Meteor Golem.", "It replaced"),
        ("Unlike Gavony Township, which it replaced, it needs a counter.", "it replaced"),
        ("Snap was swapped in for the Forgemaster.", "swapped in"),
        ("Mana Vault was swapped out.", "swapped out"),
        ("Rebuilt from the Karn list.", "Rebuilt from"),
        ("The deck key was renamed to jin_gitaxias.", "renamed to"),
    ] {
        assert_eq!(found(text), [(1, matched.to_string())], "{text}");
    }
    let one_line = "One more swap on 2026-12-20: Transmute Artifact => Muddle the Mixture.";
    assert_eq!(found(one_line), [(1, "2026-12-20".to_string()), (1, "Artifact => Muddle".to_string())]);
}

#[test]
fn line_numbers_follow_wrapped_text() {
    let text = "# Guide\n\nfine\n> Two lands left\n> the list.\n\n- Sol Ring is here since\n  2026-12-20.\n";
    assert_eq!(found(text), [(4, "left the list".to_string()), (8, "2026-12-20".to_string())]);
    // a paragraph break ends a phrase
    assert_eq!(found("Look left\n\nthe list is above."), []);
}

#[test]
fn the_wizards_date_and_ordinary_magic_wording_pass() {
    for text in [
        "Bracket 3 under Wizards' 2026-12-14 Brackets update (\"Clash\").",
        "> Bracket 3 under Wizards' 2026-12-14\n> Brackets update.",
        "Ten Game Changers under Wizards' 2026-12-14 list.",
        "Since it untaps, Basalt Monolith returns to the battlefield untapped.",
        "A creature that was sacrificed returns to the battlefield under its owner's control.",
        "Clone is added to the stack, and the last-added spell resolves first.",
        "The draw is replaced by the token: it is a replacement effect.",
        "Cards left in the library: one. Each nonland card left the battlefield.",
        "Spellbook 1580-2034-4871, 586-2034-5003 and 985-2604-5078.",
        "Exile a card with mana value 4 => 4 damage; (mana value 2 => 7).",
        "If a counter was put on it, or you swap which creature attacks, nothing changes.",
    ] {
        assert_eq!(found(text), [], "{text}");
    }
}

#[test]
fn a_problem_says_what_to_do() {
    let said = problems("a\nMana Vault left the list.")[0].to_string();
    assert!(said.starts_with("line 2: \"left the list\""), "{said}");
    assert!(said.contains("move it to decklists/CHANGELOG.md"), "{said}");
}

#[test]
fn the_guides_of_every_deck_are_clean() {
    let p = real();
    let guides = guide_files(&p).unwrap();
    for d in load_my_decks(&p).unwrap() {
        let file = d.file.trim_start_matches("JD/").to_string();
        assert!(guides.iter().any(|g| g.ends_with(&file)), "{}: {file} is not checked", d.key);
    }
    for g in guides {
        let bad = problems(&std::fs::read_to_string(&g).unwrap());
        assert!(bad.is_empty(), "{}: {}", g.display(), bad.iter().map(|b| format!("\n  {b}")).collect::<String>());
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

fn validate(root: &Path) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_cardgen")).arg("--root").arg(root).arg("validate").output().unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (o.status.success(), said)
}

#[test]
fn validate_fails_on_a_guide_with_history() {
    let real = real();
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guide_history");
    let _ = std::fs::remove_dir_all(&root);
    copy_dir(&real.root.join("data"), &root.join("data"));
    copy_dir(&real.decklists(), &root.join("decklists"));
    let line = "One more swap on 2026-12-20: Transmute Artifact => Muddle the Mixture.";
    let append = |path: &Path| {
        let text = std::fs::read_to_string(path).unwrap();
        std::fs::write(path, format!("{text}\n{line}\n")).unwrap();
        text.lines().count() + 2
    };
    // a pool deck is not a guide: its history is not read
    let pool = std::fs::read_dir(root.join("decklists/pool/t6-cedh")).unwrap();
    append(&pool.map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|x| x == "md")).unwrap());
    let (ok, said) = validate(&root);
    assert!(ok && said.contains("all decks passed"), "{said}");

    let guide = root.join("decklists/JD/jin_gitaxias_artifacts.md");
    let at = append(&guide);
    let (ok, said) = validate(&root);
    assert!(!ok, "{said}");
    assert!(said.contains("ERR guide decklists/JD/jin_gitaxias_artifacts.md"), "{said}");
    assert!(said.contains(&format!("line {at}: \"2026-12-20\"")), "{said}");
    assert!(said.contains(&format!("line {at}: \"Artifact => Muddle\"")), "{said}");
    assert!(said.contains("move it to decklists/CHANGELOG.md"), "{said}");
    assert!(!said.contains("all decks passed"), "{said}");
    std::fs::remove_dir_all(&root).unwrap();
}
