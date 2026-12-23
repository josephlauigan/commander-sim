use cardgen::audit::Audit;
use cardgen::data::Project;
use cardgen::dsl_parse::{compile_card, compile_card_unread};
use cardgen::export::Inputs;
use cardgen::unread::{CardText, collect, new_findings};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

fn fixture() -> &'static Vec<CardText> {
    static F: OnceLock<Vec<CardText>> = OnceLock::new();
    F.get_or_init(|| {
        let project = Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."));
        let inp = Inputs::load(&project).unwrap();
        let built = inp.build();
        collect(&inp, &built.cards, false, None).unwrap()
    })
}

#[test]
fn readers_keep_the_words_they_drop() {
    let cases = [
        ("I", "Destroy target creature with total power and toughness 5 or less.", "total power and toughness"),
        ("S", "Destroy all other permanents except for lands and tokens.", "except for"),
        ("I", "Destroy target creature. It can't be regenerated.", "can't be regenerated"),
        ("I", "Counter target spell that targets a permanent you control.", "that targets"),
        ("C", "{T}, Discard a red card: Draw a card.", "red card"),
        ("C", "{Q}: Draw a card.", "untap cost"),
        ("C", "{C}: Draw a card.", "generic mana"),
        ("C", "{W/U}: Draw a card.", "first colour"),
        ("C", "{T}: Draw a card. Activate only if you control a Dragon.", "if you control"),
        ("C", "{T}: Draw a card. Activate only once each turn and only during combat.", "during combat"),
        ("L", "{T}, Sacrifice this land: Add {C}{C}.", "sacrifice"),
        (
            "C",
            "When this creature enters, choose one —\n• Exile the top two cards of your library. Until the end of your next turn, you may play those cards.\n• Create three Treasure tokens.",
            "compiled as draw",
        ),
        ("S", "You gain 1 life for each creature you control with flying.", "with flying"),
        ("S", "You may draw a card. If you do, gain 1 life.", "if_you_do"),
        ("S", "You draw a card at the beginning of the next turn's upkeep.", "next turn's upkeep"),
        ("C", "Other creatures you control have flying and horsemanship.", "horsemanship"),
        ("C", "Whenever this creature attacks, if you control a Dragon, draw a card.", "if you control a dragon"),
    ];
    for (types, text, want) in cases {
        let (_, residual) = compile_card_unread("Test Card", text, types, None);
        assert!(
            residual.iter().any(|r| r.text.to_lowercase().contains(want)),
            "{text}: expected {want:?}, got {residual:?}"
        );
    }
}

#[test]
fn reminders_and_supported_choices_are_not_unread() {
    for text in [
        "You may draw a card. (You can decline this.)",
        "Counter target spell unless its controller pays {2}.",
        "Destroy target creature with mana value 3 or less.",
        "You draw two cards and lose 2 life.",
    ] {
        let (_, residual) = compile_card_unread("Test Card", text, "I", None);
        assert!(residual.is_empty(), "{text}: {residual:?}");
    }
}

#[test]
fn diagnostics_do_not_change_abilities_or_statuses() {
    let project = Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."));
    let inp = Inputs::load(&project).unwrap();
    let built = inp.build();
    let audit = Audit::new(&inp, &built.cards).unwrap();
    let before: Vec<_> = built.cards.keys().map(|n| audit.card_status(n, true)).collect();
    for (n, cd) in &built.cards {
        let Some(r) = inp.cache.get(n) else { continue };
        let Some(text) = r.s("oracle_text") else { continue };
        let (ordinary, _) = compile_card(n, text, &cd.types, cd.start_loyalty.as_deref());
        let (diagnosed, _) = compile_card_unread(n, text, &cd.types, cd.start_loyalty.as_deref());
        assert_eq!(ordinary, diagnosed, "{n}: diagnostics changed the compiled abilities");
    }
    let after: Vec<_> = built.cards.keys().map(|n| audit.card_status(n, true)).collect();
    assert_eq!(before, after);
}

#[test]
fn all_committed_decks_and_commanders_are_inventoried() {
    let cards = fixture();
    let decks: BTreeSet<_> = cards.iter().flat_map(|c| c.decks.iter().map(String::as_str)).collect();
    assert_eq!(decks.len(), 45);
    for name in
        ["Night's Whisper", "Cut Down", "Elspeth Tirel", "Atsushi, the Blazing Sky", "Crystal Vein", "Sanctum of Ugin"]
    {
        assert!(cards.iter().any(|c| c.name == name && !c.unread.is_empty()), "{name} escaped the audit");
    }
    let fair = cards.iter().find(|c| c.name == "Inventors' Fair").unwrap();
    assert!(fair.data_faults.iter().any(|s| s == "legendary without leg tag"));
}

#[test]
fn no_new_unread_clause_outside_the_ratchet() {
    let known: BTreeMap<String, BTreeSet<String>> =
        serde_json::from_str(include_str!("fixtures/unread_known.json")).unwrap();
    let new = new_findings(fixture(), &known);
    assert!(
        new.is_empty(),
        "New Oracle coverage candidates require review (not new accepted limits):\n{}",
        new.join("\n")
    );
    // The guard is clause-granular, including on a card already in the baseline.
    let mut missing = known;
    let c = fixture().iter().find(|c| !c.unread.is_empty()).unwrap();
    missing.get_mut(&c.name).unwrap().remove(&c.unread[0]);
    assert!(new_findings(fixture(), &missing).contains(&format!("{} | {}", c.name, c.unread[0])));
}

#[test]
fn unread_cli_is_offline_and_keeps_the_deck_filter() {
    use std::process::Command;
    let bin = env!("CARGO_BIN_EXE_cardgen");
    let project = Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."));
    let run = |args: &[&str]| Command::new(bin).current_dir(&project.root).args(args).output().unwrap();
    let out = run(&["audit", "--unread", "--mine", "--deck", "molecule_man", "--json"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let rows: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = rows.as_array().unwrap();
    assert!(rows.iter().any(|r| r["name"] == "Sanctum of Ugin"));
    assert!(rows.iter().all(|r| r["decks"].as_array().unwrap().iter().all(|d| d == "molecule_man")));
    for args in [
        vec!["audit", "--unread", "--fetch"],
        vec!["audit", "--unread", "--hooks"],
        vec!["audit", "--unread", "--typo"],
        vec!["audit", "--unread", "--deck", "no-such-deck"],
    ] {
        let out = run(&args);
        assert!(!out.status.success(), "invalid arguments succeeded: {args:?}");
    }
}
