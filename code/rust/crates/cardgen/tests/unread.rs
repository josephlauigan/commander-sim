//! The unread-text check (`cardgen audit --unread`) and its ratchet. When `the_baseline_holds` fails: review what it
//! names, then regenerate with `cardgen audit --unread --write-baseline` (see `cardgen/src/unread.rs`).

use cardgen::audit::{Audit, engine_db_from};
use cardgen::cd::Cd;
use cardgen::data::Project;
use cardgen::dsl_parse::{compile_card, compile_card_unread};
use cardgen::export::Inputs;
use cardgen::unread::{
    Baseline, CardText, State, check, collect, collect_with, missing_words, open_tests, regenerate, vocabulary,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

const BASELINE: &str = include_str!("fixtures/unread_known.json");

fn project() -> Project {
    Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."))
}

fn fixture() -> &'static Vec<CardText> {
    static F: OnceLock<Vec<CardText>> = OnceLock::new();
    F.get_or_init(|| {
        let inp = Inputs::load(&project()).unwrap();
        let built = inp.build();
        collect(&inp, &built.cards, false, None).unwrap()
    })
}

fn baseline() -> Baseline {
    Baseline::parse(BASELINE).unwrap()
}

fn open() -> BTreeSet<String> {
    open_tests(&project().root).unwrap()
}

fn card<'a>(cards: &'a [CardText], name: &str) -> &'a CardText {
    cards.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("{name} is in no deck"))
}

/// The check's failures after a change to an in-memory copy of the inputs or the built cards.
fn after(change: impl FnOnce(&mut Inputs, &mut BTreeMap<String, Cd>)) -> Vec<String> {
    let mut inp = Inputs::load(&project()).unwrap();
    let mut built = inp.build().cards;
    change(&mut inp, &mut built);
    check(&collect(&inp, &built, false, None).unwrap(), &baseline(), &open())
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
    for name in ["Cut Down", "Elspeth Tirel", "Atsushi, the Blazing Sky", "Crystal Vein", "Sanctum of Ugin"] {
        assert!(!card(cards, name).unread.is_empty(), "{name} escaped the audit");
    }
    // cards the compiler's residual says nothing about are guarded by a digest
    for name in ["Night's Whisper", "Bastion Protector", "Sol Ring"] {
        assert!(card(cards, name).by_digest, "{name} escaped the audit");
    }
    let fair = card(cards, "Inventors' Fair");
    assert!(fair.data_faults.iter().any(|s| s == "legendary without leg tag"));
    let groups: BTreeSet<_> = cards.iter().flat_map(|c| c.groups.iter().map(String::as_str)).collect();
    assert_eq!(groups, BTreeSet::from(["cEDH", "other pool", "owned"]));
}

#[test]
fn the_baseline_holds() {
    let failures = check(fixture(), &baseline(), &open());
    assert!(
        failures.is_empty(),
        "review these, then run `cardgen audit --unread --write-baseline` (never an accepted limit):\n{}",
        failures.join("\n")
    );
    // and the file is what the command writes
    assert_eq!(regenerate(fixture(), &baseline(), &open()).render(), BASELINE, "regenerate the baseline");
}

#[test]
fn a_new_finding_and_a_repaired_one_both_fail() {
    let c = card(fixture(), "Always Watching");
    let found = c.missing.first().expect("its nontoken is missing").clone();
    let mut base = baseline();
    base.strings.get_mut(&c.name).unwrap().remove(&found);
    assert_eq!(check(fixture(), &base, &open()), [format!("{} | new: {found}", c.name)]);
    let mut base = baseline();
    base.strings.get_mut(&c.name).unwrap().insert("clause: repaired since".into());
    let gone = format!("{} | no longer found, remove it from the baseline: clause: repaired since", c.name);
    assert_eq!(check(fixture(), &base, &open()), [gone]);
    let mut base = baseline();
    base.strings.insert("No Such Card".into(), BTreeSet::from(["clause: x".into()]));
    assert_eq!(check(fixture(), &base, &open()), ["No Such Card | in no deck any more, remove it from the baseline"]);
}

#[test]
fn a_witness_that_is_no_longer_open_must_leave_the_baseline() {
    let mut fixed = open();
    assert!(fixed.remove("whisper_ai"), "Night's Whisper's AI witness is open");
    let failures = check(fixture(), &baseline(), &fixed);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with("Night's Whisper | witness whisper_ai is no longer an open test"));
    assert!(failures[0].contains("remove it from the baseline"));
    let new = regenerate(fixture(), &baseline(), &fixed);
    assert!(!new.cards["Night's Whisper"].why.contains(&"witness whisper_ai".to_string()));
    assert!(check(fixture(), &new, &fixed).is_empty());
}

#[test]
fn losing_nights_whispers_draw_fails() {
    let failures = after(|_, built| built.get_mut("Night's Whisper").unwrap().remove_tag("draw"));
    let want = "Night's Whisper | changed since its digest was reviewed: tags ('draw=2' -> '')";
    assert_eq!(failures, [want]);
}

#[test]
fn losing_bastion_protectors_abilities_fails() {
    let failures = after(|_, built| built.get_mut("Bastion Protector").unwrap().dsl = None);
    let want = "Bastion Protector | changed since its digest was reviewed: compiled dsl";
    assert_eq!(failures, [want]);
}

#[test]
fn a_changed_printed_value_fails() {
    let failures = after(|_, built| built.get_mut("Bastion Protector").unwrap().tgh += 1);
    assert_eq!(
        failures,
        [
            "Bastion Protector | new: toughness 4 vs Oracle 3",
            "Bastion Protector | changed since its digest was reviewed: printed fields"
        ]
    );
}

#[test]
fn losing_one_hook_fails() {
    let inp = Inputs::load(&project()).unwrap();
    let built = inp.build().cards;
    let text = std::fs::read_to_string(inp.project.data("cards.json")).unwrap();
    let (db, mut reg) = engine_db_from(&text).unwrap();
    let hooked = fixture().iter().find(|c| c.digest.hooks.split(", ").any(|h| h == "etb")).unwrap();
    reg.card(&db, &hooked.name).unwrap().etb = None;
    let cards = collect_with(&inp, &built, &db, &reg, false, None).unwrap();
    let failures = check(&cards, &baseline(), &open());
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with(&format!("{} | changed since its digest was reviewed: hooks (", hooked.name)));
}

#[test]
fn a_reworded_note_passes() {
    // Impulse's note also raises a finding of its own: its words are not part of it
    for name in ["Oblivion Sower", "Bastion Protector", "Impulse"] {
        let failures = after(|inp, _| {
            let (_, entry) = inp.overrides.iter_mut().find(|(n, _)| n == name).expect("has an entry");
            entry.note = Some(format!("Reworded. {}", entry.note.clone().unwrap_or_default()));
        });
        assert!(failures.is_empty(), "{name}: {failures:?}");
    }
}

#[test]
fn regenerating_never_says_read() {
    let cards = fixture();
    let fresh = regenerate(cards, &Baseline::default(), &open());
    assert!(fresh.cards.values().all(|r| r.state == State::Unread));
    // a changed card loses "read", keeps "faulty", and an unchanged one keeps what it had
    let mut old = baseline();
    let read = old.cards.iter().find(|(_, r)| r.state == State::Read).unwrap().0.clone();
    let faulty = "Night's Whisper";
    old.cards.get_mut(&read).unwrap().digest.oracle = "changed".into();
    old.cards.get_mut(faulty).unwrap().digest.oracle = "changed".into();
    let new = regenerate(cards, &old, &open());
    assert!(new.cards.get(&read).is_none_or(|r| r.state == State::Unread));
    assert_eq!(new.cards[faulty].state, State::Faulty);
    assert_eq!(new.cards["Sol Ring"], baseline().cards["Sol Ring"]);
}

#[test]
fn words_missing_from_the_compiled_ability_are_reported() {
    let inp = Inputs::load(&project()).unwrap();
    let words = vocabulary(&inp);
    let found = |name: &str, types: &str, text: &str| missing_words(name, text, types, None, &words);
    let has = |v: &[String], word: &str| v.iter().any(|s| s.starts_with(&format!("missing word: \"{word}\"")));
    let v = found("Always Watching", "E", "Nontoken creatures you control get +1/+1 and have vigilance.");
    assert!(has(&v, "nontoken") && v.len() == 1, "{v:?}");
    let v = found(
        "Beast Within",
        "I",
        "Destroy target permanent. Its controller creates a 3/3 green Beast creature token.",
    );
    assert!(has(&v, "green") && has(&v, "beast"), "{v:?}");
    let v = found("Stromkirk Captain", "C", "Other Vampire creatures you control get +1/+1 and have first strike.");
    assert!(has(&v, "vampire") && has(&v, "other"), "{v:?}");
    let v = found(
        "Cavalier of Dawn",
        "C",
        "When Cavalier of Dawn enters, destroy up to one target nonland permanent. Its controller creates a 3/3 colorless Golem artifact creature token.",
    );
    assert!(has(&v, "golem") && has(&v, "artifact") && has(&v, "colorless") && !has(&v, "nonland"), "{v:?}");
    // words the abilities do depend on
    let v = found("Test Card", "E", "Other nontoken creatures you control get +1/+1.");
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn a_basic_search_and_a_sacrifice_cost_are_not_unread() {
    for (types, text) in [
        ("S", "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle."),
        ("C", "Sacrifice a creature: Draw a card."),
        ("A", "{T}, Sacrifice an artifact: Draw a card."),
    ] {
        let (abilities, residual) = compile_card_unread("Test Card", text, types, None);
        assert!(!abilities.is_empty() && residual.is_empty(), "{text}: {residual:?}");
    }
    // what the compiled ability cannot hold is still named
    for (types, text, want) in [
        ("S", "Search your library for a Forest or Plains card, put it onto the battlefield, then shuffle.", "forest"),
        ("C", "Sacrifice a Goblin: Draw a card.", "goblin"),
        ("C", "Sacrifice another creature: Draw a card.", "another"),
    ] {
        let (_, residual) = compile_card_unread("Test Card", text, types, None);
        assert!(residual.iter().any(|r| r.text.to_lowercase().contains(want)), "{text}: {residual:?}");
    }
}

#[test]
fn unread_cli_is_offline_and_keeps_the_deck_filter() {
    use std::process::Command;
    let bin = env!("CARGO_BIN_EXE_cardgen");
    let project = Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."));
    let run = |args: &[&str]| Command::new(bin).current_dir(&project.root).args(args).output().unwrap();
    let out = run(&["audit", "--unread", "--mine"]);
    let text = String::from_utf8_lossy(&out.stdout);
    for group in ["owned", "cEDH", "other pool", "all"] {
        assert!(text.lines().any(|l| l.starts_with(group) && l.contains(" / ")), "no counts for {group}");
    }
    let out = run(&["audit", "--unread", "--mine", "--deck", "molecule_man", "--json"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let rows: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = rows.as_array().unwrap();
    assert!(rows.iter().any(|r| r["name"] == "Sanctum of Ugin" && r["review"] == "faulty"));
    assert!(rows.iter().all(|r| r["decks"].as_array().unwrap().iter().all(|d| d == "molecule_man")));
    for args in [
        vec!["audit", "--unread", "--fetch"],
        vec!["audit", "--unread", "--hooks"],
        vec!["audit", "--unread", "--typo"],
        vec!["audit", "--unread", "--mine", "--write-baseline"],
        vec!["audit", "--write-baseline"],
        vec!["audit", "--unread", "--deck", "no-such-deck"],
    ] {
        let out = run(&args);
        assert!(!out.status.success(), "invalid arguments succeeded: {args:?}");
    }
}
