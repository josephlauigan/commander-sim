//! Adversarial contract tests. Reproductions assert the required behavior and stay failing until fixed.

use cardgen::data::Project;
use cardgen::guides::{check, problems};
use std::path::{Path, PathBuf};
use std::process::Command;

fn catches_all(cases: &[&str]) {
    let missed: Vec<_> = cases.iter().filter(|text| problems(text).is_empty()).collect();
    assert!(missed.is_empty(), "undetected history: {missed:#?}");
}

#[test]
fn catches_history_in_ordinary_editorial_wording() {
    catches_all(&[
        "The deck used to run a fourth tutor.",
        "The old commander is now in the 99.",
        "Five land swaps improved the blue sources.",
        "The deck was rebuilt around its new commander.",
        "The two-card combos of the earlier list left with those cards.",
    ]);
}

#[test]
fn catches_history_phrases_with_markdown_emphasis() {
    catches_all(&[
        "The tutor **left** the list.",
        "The tutor _left the list_.",
        "The tutor was **replaced** by a land.",
    ]);
}

#[test]
fn catches_italic_card_swap_names() {
    catches_all(&["_Buried Ruin_ => _Island_", "Buried Ruin => _Island_", "Buried Ruin => __Island__"]);
}

#[test]
fn catches_a_swap_from_a_card_name_ending_in_punctuation() {
    catches_all(&["To Arms! => Island"]);
}

#[test]
fn catches_swaps_in_markdown_table_cells() {
    catches_all(&["| Buried Ruin | => | Island |", "| Out | => | In |\n| Buried Ruin | => | Island |"]);
}

#[test]
fn only_brackets_rules_dates_get_the_wizards_exception() {
    catches_all(&[
        "This build uses Wizards' 2026-12-20 list of card printings.",
        "Wizards' 2026-12-20 update to Arena is the source of this list.",
    ]);
}

#[test]
fn brackets_exception_accepts_ordinary_markdown_emphasis() {
    let cases = [
        "Wizards' **2026-12-14** Brackets update defines the bracket.",
        "Wizards' 2026-12-14 **Brackets update** defines the bracket.",
    ];
    let flagged: Vec<_> = cases.iter().map(|text| (text, problems(text))).filter(|(_, p)| !p.is_empty()).collect();
    assert!(flagged.is_empty(), "valid rules dates flagged: {flagged:#?}");
}

/// Flagged on purpose (the check is strict): "was replaced by" is how a former card is described, and a guide that means
/// the replacement effect can say "is replaced by". A rare false positive is fine, a missed swap is not.
#[test]
fn a_past_tense_replacement_is_flagged_even_as_game_wording() {
    catches_all(&["If a draw was replaced by a token, no card was drawn."]);
}

/// Flagged on purpose (the check is strict): `=>` is how a swap is written, whatever stands on either side of it, and a
/// guide can say the same thing in words.
#[test]
fn any_arrow_is_flagged_even_as_game_wording() {
    catches_all(&["Sacrifice a creature => Draw a card."]);
}

#[test]
fn separate_markdown_blocks_cannot_form_a_history_phrase() {
    let text = "Count the cards left\n> The list of targets is below.";
    assert!(problems(text).is_empty(), "unrelated blocks joined: {:?}", problems(text));
}

#[test]
fn reports_original_lines_with_unicode_crlf_and_nested_quotes() {
    let text = "# Résumé\r\n\r\n>> A tutor left\r\n>> the list.\r\n\r\nA change on 2026-12-20.\r\n";
    let got: Vec<_> = problems(text).into_iter().map(|p| (p.line, p.matched)).collect();
    assert_eq!(got, [(3, "left the list".into()), (6, "2026-12-20".into())]);
}

#[test]
fn catches_multiple_dates_and_preserves_the_rules_exception() {
    let text = "Wizards’ 2026-12-14 Brackets update; swaps on 2026-12-20 and 2026-12-21.";
    let got: Vec<_> = problems(text).into_iter().map(|p| p.matched).collect();
    assert_eq!(got, ["2026-12-20", "2026-12-21"]);
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("adv_guide_history_{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::create_dir_all(root.join("decklists/JD")).unwrap();
        std::fs::create_dir_all(root.join("decklists/pool")).unwrap();
        let real = Project::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."));
        for file in ["formats.toml", "scryfall_cache.json"] {
            std::fs::copy(real.data(file), root.join("data").join(file)).unwrap();
        }
        // No decks are needed to isolate the guide scanner from card legality and list validation.
        std::fs::write(root.join("data/my_decks.toml"), "").unwrap();
        Self(root)
    }

    fn validate(&self) -> (bool, String) {
        let output =
            Command::new(env!("CARGO_BIN_EXE_cardgen")).args(["--root"]).arg(&self.0).arg("validate").output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
        (output.status.success(), said)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn validate_checks_unregistered_markdown_guides_and_excludes_pool_history() {
    let scratch = Scratch::new("unregistered");
    std::fs::write(scratch.0.join("decklists/pool/notes.md"), "A swap on 2026-12-20.").unwrap();
    let (ok, said) = scratch.validate();
    assert!(ok && said.contains("all decks passed"), "baseline: {said}");
    std::fs::write(scratch.0.join("decklists/JD/unregistered.md"), "A swap on 2026-12-20.").unwrap();
    let (ok, said) = scratch.validate();
    assert!(!ok && said.contains("ERR guide decklists/JD/unregistered.md"), "{said}");
    assert!(said.contains("line 1: \"2026-12-20\""), "{said}");
    assert!(said.contains("move it to decklists/CHANGELOG.md"), "{said}");
}

#[test]
fn validate_rejects_a_formatted_swap_in_an_unregistered_guide() {
    let scratch = Scratch::new("formatted_swap");
    let (ok, said) = scratch.validate();
    assert!(ok, "baseline: {said}");
    std::fs::write(scratch.0.join("decklists/JD/unregistered.md"), "Buried Ruin => _Island_").unwrap();
    let (ok, said) = scratch.validate();
    assert!(!ok, "validate accepted a guide with a swap: {said}");
}

#[test]
fn check_fails_closed_on_non_utf8_and_missing_guide_directory() {
    let scratch = Scratch::new("read_errors");
    let project = Project::new(&scratch.0);
    std::fs::write(scratch.0.join("decklists/JD/broken.md"), [0xff]).unwrap();
    assert!(check(&project).is_err());
    std::fs::remove_dir_all(scratch.0.join("decklists/JD")).unwrap();
    assert!(check(&project).is_err());
}
