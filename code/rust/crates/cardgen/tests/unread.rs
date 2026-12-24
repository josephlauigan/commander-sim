//! The unread-text check (`cardgen audit --unread`) and its ratchet. When `the_baseline_holds` fails: review what it
//! names, then regenerate with `cardgen audit --unread --write-baseline` (see `cardgen/src/unread.rs`).

use cardgen::audit::{Audit, engine_db_from};
use cardgen::cd::Cd;
use cardgen::data::Project;
use cardgen::dsl_parse::{compile_card, compile_card_unread};
use cardgen::export::Inputs;
use cardgen::unread::{
    Baseline, CardText, DELEGATES, Reviewed, State, check, collect, collect_with, mark, missing_words, open_tests,
    regenerate, repaired, vocabulary,
};
use sim_core::ids::PlayerId;
use sim_core::testkit::{hand, perm, table};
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
    assert_eq!(
        check(fixture(), &base, &open()),
        ["No Such Card | in no deck any more, remove its findings from the baseline"]
    );
}

#[test]
fn a_witness_that_is_no_longer_open_is_settled_by_a_person() {
    let witness = "card_text_owned::whisper_ai";
    let mut fixed = open();
    assert!(fixed.remove(witness), "Night's Whisper's AI witness is open");
    let failures = check(fixture(), &baseline(), &fixed);
    assert_eq!(failures.len(), 1, "{failures:?}");
    let want = format!("Night's Whisper | witness {witness} is no longer an open test");
    assert!(failures[0].starts_with(&want), "{failures:?}");
    assert!(failures[0].contains("cardgen audit --unread --mark \"Night's Whisper\" read"));
    // regenerating does not take the card out of "faulty": the reason stays until a person settles it
    let new = regenerate(fixture(), &baseline(), &fixed);
    let r = &new.cards["Night's Whisper"];
    assert_eq!(r.state, State::Faulty);
    assert!(r.why.contains(&format!("witness {witness} is gone: check and edit by hand")), "{:?}", r.why);
    assert_eq!(check(fixture(), &new, &fixed).len(), 1);
}

#[test]
fn marking_a_card_is_one_step_and_refused_while_a_witness_is_open() {
    let (cards, base) = (fixture(), baseline());
    let name = "Night's Whisper";
    for state in [State::Read, State::Unread] {
        let e = mark(cards, &base, &open(), name, state, None).unwrap_err();
        assert!(e.contains("still open"), "{e}");
    }
    let mut mended = open();
    mended.retain(|w| !base.cards[name].why.contains(&format!("witness {w}")));
    let gone = regenerate(cards, &base, &mended);
    assert_eq!(gone.cards[name].state, State::Faulty);
    // the gone witnesses are still reasons: "read" and "unread" are refused until each is taken away by name
    for state in [State::Read, State::Unread] {
        let e = mark(cards, &gone, &mended, name, state, None).unwrap_err();
        assert!(e.contains("--repaired") && gone.cards[name].why.iter().all(|w| e.contains(w.as_str())), "{e}");
    }
    let mut now = gone.clone();
    while !now.cards[name].why.is_empty() {
        let reason = now.cards[name].why[0].clone();
        let (next, taken) = repaired(cards, &now, &mended, name, &reason).unwrap();
        assert_eq!((taken, next.cards[name].why.len() + 1), (reason, now.cards[name].why.len()));
        now = next;
    }
    assert_eq!(now.cards[name].state, State::Unread, "read is a separate word");
    let read = mark(cards, &now, &mended, name, State::Read, None).unwrap();
    assert_eq!((read.cards[name].state, read.cards[name].why.len()), (State::Read, 0));
    assert!(check(cards, &read, &mended).is_empty(), "{:?}", check(cards, &read, &mended));
    // one card, nothing else
    assert_eq!(read.strings, gone.strings);
    assert!(read.cards.iter().all(|(n, r)| n == name || gone.cards[n] == *r));
    // a fault needs a reason; a gone witness's line stays as the fault it stood for
    assert!(mark(cards, &gone, &mended, name, State::Faulty, None).is_err());
    let new = mark(cards, &gone, &mended, name, State::Faulty, Some("another fault")).unwrap();
    assert!(new.cards[name].why.iter().any(|w| w == "another fault"));
    assert_eq!(new.cards[name].why.len(), gone.cards[name].why.len() + 1);
    assert!(new.cards[name].why.iter().all(|w| !w.ends_with("check and edit by hand")), "{:?}", new.cards[name].why);
    assert!(mark(cards, &base, &open(), name, State::Faulty, Some("witness card_text_owned::no_such")).is_err());
    assert!(mark(cards, &base, &open(), "No Such Card", State::Read, None).is_err());
}

#[test]
fn a_reason_leaves_only_by_its_text() {
    let (cards, base) = (fixture(), baseline());
    let name = "Mondrak, Glory Dominus";
    let why = base.cards[name].why.clone();
    // a number names no reason: it would be another reason's as soon as one before it went
    for which in ["0", "1", "2", "99", "not one of them", ""] {
        let e = repaired(cards, &base, &open(), name, which).unwrap_err();
        assert!(e.contains(&why[0]), "{which:?}: {e}");
    }
    let (new, taken) = repaired(cards, &base, &open(), name, &why[1]).unwrap();
    assert_eq!((taken.as_str(), new.cards[name].state), (why[1].as_str(), State::Faulty));
    assert_eq!(new.cards[name].why, [&why[..1], &why[2..]].concat());
    // an open witness is not repaired
    let w = base.cards["Night's Whisper"].why.iter().find(|w| w.starts_with("witness ")).unwrap();
    let e = repaired(cards, &base, &open(), "Night's Whisper", w).unwrap_err();
    assert!(e.contains("still open"), "{e}");
}

#[test]
fn a_reason_is_in_words() {
    let (cards, base) = (fixture(), baseline());
    for why in ["1", " 12 ", "-2", "#3", "4.", " ", ""] {
        let r = mark(cards, &base, &open(), "Night's Whisper", State::Faulty, Some(why));
        assert!(r.is_err(), "{why:?} is stored as a reason");
    }
}

#[test]
fn a_gone_witness_that_is_open_again_is_a_witness_again() {
    let (cards, base) = (fixture(), baseline());
    let (name, witness) = ("Night's Whisper", "witness card_text_owned::whisper_ai");
    let mut fixed = open();
    fixed.remove("card_text_owned::whisper_ai");
    let gone = regenerate(cards, &base, &fixed);
    let left = gone.cards[name].why.iter().find(|w| w.ends_with("check and edit by hand")).unwrap().clone();
    // the test is back: nothing to say, and it is claimed
    assert_eq!(check(cards, &gone, &open()), Vec::<String>::new());
    let e = repaired(cards, &gone, &open(), name, &left).unwrap_err();
    assert!(e.contains("still open"), "{e}");
    let mut only = gone.clone();
    only.cards.get_mut(name).unwrap().why = vec![left.clone()];
    let e = mark(cards, &only, &open(), name, State::Read, None).unwrap_err();
    assert!(e.contains("still open"), "{e}");
    let again = regenerate(cards, &gone, &open());
    assert!(again.cards[name].why.iter().any(|w| w == witness), "{:?}", again.cards[name].why);
    let marked = mark(cards, &gone, &open(), name, State::Faulty, Some(witness)).unwrap();
    assert_eq!(marked.cards[name].why.iter().filter(|w| w.ends_with("whisper_ai")).count(), 1);
}

#[test]
fn an_entry_in_another_letter_case_is_found() {
    let (cards, mut base) = (fixture(), baseline());
    let name = "Counterspell";
    let mut entry = base.cards.remove(name).unwrap();
    (entry.state, entry.why) = (State::Faulty, vec!["a fault".into()]);
    base.cards.insert("counterSPELL".into(), entry.clone());
    let said = check(cards, &base, &open());
    assert!(said.iter().any(|l| l.contains("its entry is under \"counterSPELL\", faulty")), "{said:?}");
    let new = regenerate(cards, &base, &open());
    assert_eq!((new.cards[name].state, new.cards.contains_key("counterSPELL")), (State::Faulty, false));
    base.cards.insert(name.into(), baseline().cards[name].clone());
    let said = check(cards, &base, &open());
    assert!(said.iter().any(|l| l.contains("two entries") && l.contains("counterSPELL")), "{said:?}");
}

/// Every command the check prints is run as printed, by a shell: texts and names with quotes, `$`, backticks,
/// backslashes and `!`.
#[test]
fn the_printed_commands_run_in_a_shell() {
    let dir = std::process::Command::new("mktemp").args(["-d", "/tmp/unread-sh.XXXXXXXX"]).output().unwrap();
    let dir = PathBuf::from(String::from_utf8(dir.stdout).unwrap().trim());
    let root = project().root.canonicalize().unwrap();
    let copy = dir.join("code");
    std::fs::create_dir_all(copy.join("rust/crates/cardgen/tests/fixtures")).unwrap();
    for (from, to) in [(root.join("data"), "data"), (root.join("rust/crates/sim-core"), "rust/crates/sim-core")] {
        std::os::unix::fs::symlink(from, copy.join(to)).unwrap();
    }
    std::os::unix::fs::symlink(root.join("../decklists"), dir.join("decklists")).unwrap();
    let why: Vec<String> = [
        r#"rules: "lose 2 life" is missing"#,
        "rules: costs $5 and $HOME and $(false) and `false`",
        r#"ai: it's "both" kinds \ of ! quote"#,
        "ai: plain, it's plain",
        "witness card_text_owned::no_such_test",
    ]
    .map(String::from)
    .to_vec();
    let entry = Reviewed { state: State::Faulty, why: why.clone(), ..Default::default() };
    let undecked = [r#"Card "Of" No $Deck"#, "Card `Of` No Deck's"];
    let mut base = baseline();
    for name in undecked {
        base.cards.insert(name.into(), entry.clone());
    }
    let written = copy.join("rust/crates/cardgen/tests/fixtures/unread_known.json");
    std::fs::write(&written, base.render()).unwrap();
    let bin = env!("CARGO_BIN_EXE_cardgen");
    let sh = |command: &str| {
        let rest = command.strip_prefix("cardgen ").unwrap();
        let line = format!("'{bin}' --root '{}' {rest}", copy.display());
        std::process::Command::new("sh").args(["-c", &line]).output().unwrap()
    };
    let text = |o: &std::process::Output| {
        format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    for name in undecked {
        // the refusal of "read" prints a command for each reason
        let read = sh(&format!("cardgen audit --unread --mark '{}' unread", name.replace('\'', r"'\''")));
        assert!(!read.status.success(), "{}", text(&read));
        let said = text(&read);
        let commands: Vec<&str> = said
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("cardgen audit") && l.contains(" --repaired "))
            .collect();
        assert_eq!(commands.len(), why.len(), "{said}");
        let mut last = String::new();
        for c in commands {
            let out = sh(c);
            assert!(out.status.success(), "{c}\n{}", text(&out));
            last = text(&out);
        }
        assert!(last.contains("can't be read until a deck holds it"), "{last}");
    }
    let left = Baseline::parse(&std::fs::read_to_string(&written).unwrap()).unwrap();
    assert!(undecked.iter().all(|n| !left.cards.contains_key(*n)), "every reason was taken");
    // the check's own lines print commands too
    std::fs::write(&written, base.render()).unwrap();
    let said = text(&sh("cardgen audit --unread"));
    let commands: Vec<&str> =
        said.lines().map(str::trim).filter(|l| l.starts_with("cardgen audit") && l.contains(" --repaired ")).collect();
    assert_eq!(commands.len(), undecked.len(), "one for each gone witness: {said}");
    assert!(said.contains("it can't be read until a deck holds it"), "{said}");
    for c in commands {
        let out = sh(c);
        assert!(out.status.success(), "{c}\n{}", text(&out));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_hook_that_runs_the_compiled_spell_is_listed() {
    // each call of `dsl::resolve_spell` in card code is one card's hook: a new one belongs in `DELEGATES`
    let src = project().root.join("rust/crates/sim-core/src/impls");
    let calls: usize = std::fs::read_dir(&src)
        .unwrap()
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap_or_default())
        .map(|text| {
            text.lines().filter(|l| !l.trim_start().starts_with("//") && l.contains("dsl::resolve_spell(")).count()
        })
        .sum();
    assert_eq!(calls, DELEGATES.len(), "{DELEGATES:?}");
    let built = Inputs::load(&project()).unwrap().build().cards;
    assert!(DELEGATES.iter().all(|n| built.contains_key(*n)));
}

#[test]
fn a_card_in_no_deck_keeps_its_fault_and_it_counts_when_the_card_comes_in() {
    let mut base = baseline();
    let name = "Mondrak, Glory Dominus";
    let without: Vec<CardText> = fixture().iter().filter(|c| c.name != name).cloned().collect();
    // an entry written by hand or by --mark for a card no deck holds: no digest, no strings
    base.cards
        .insert(name.into(), Reviewed { state: State::Faulty, why: vec!["a fault".into()], ..Default::default() });
    base.strings.remove(name);
    assert!(check(&without, &base, &open()).is_empty(), "{:?}", check(&without, &base, &open()));
    assert_eq!(regenerate(&without, &base, &open()).cards[name], base.cards[name]);
    let failures = check(fixture(), &base, &open());
    let counts = format!("{name} | now in a deck, and its entry counts: faulty (a fault)");
    assert!(failures.contains(&counts), "{failures:?}");
    let new = regenerate(fixture(), &base, &open());
    assert_eq!((new.cards[name].state, new.cards[name].why.len()), (State::Faulty, 1));
    assert!(check(fixture(), &new, &open()).is_empty());
}

#[test]
fn every_missing_word_is_decided() {
    let base = baseline();
    let undecided: Vec<&String> = base
        .strings
        .iter()
        .filter(|(n, s)| s.iter().any(|s| s.starts_with("missing word:")) && base.cards[*n].state == State::Unread)
        .map(|(n, _)| n)
        .collect();
    assert!(undecided.is_empty(), "read the card against the engine and --mark it faulty or read: {undecided:?}");
}

#[test]
fn a_file_with_conflict_markers_says_how_to_resolve_it() {
    let text = BASELINE.replacen("\n", "\n<<<<<<< HEAD\n", 1);
    let e = Baseline::parse(&text).unwrap_err();
    assert!(e.contains("conflict") && e.contains("line by line"), "{e}");
}

#[test]
fn losing_nights_whispers_draw_fails() {
    let failures = after(|_, built| built.get_mut("Night's Whisper").unwrap().remove_tag("draw"));
    // Night's Whisper is faulty, so the line also says how a person marks a repair, and lists its reasons
    let want = "Night's Whisper | changed since its digest was reviewed: tags ('draw=2' -> ''); it is faulty: ";
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with(want), "{failures:?}");
    let command = r#"cardgen audit --unread --mark "Night's Whisper" --repaired 'audit 2026-12-23, rules: "lose 2 life": The record has only draw=2: no life is lost'"#;
    assert!(failures[0].contains(command), "{failures:?}");
    assert!(baseline().cards["Night's Whisper"].why.iter().all(|w| failures[0].contains(w.as_str())));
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
        ("C", "Sacrifice another creature: Draw a card."), // see the engine test below
    ] {
        let (abilities, residual) = compile_card_unread("Test Card", text, types, None);
        assert!(!abilities.is_empty() && residual.is_empty(), "{text}: {residual:?}");
    }
    // what the compiled ability cannot hold is still named
    for (types, text, want) in [
        ("S", "Search your library for a Forest or Plains card, put it onto the battlefield, then shuffle.", "forest"),
        ("C", "Sacrifice a Goblin: Draw a card.", "goblin"),
        ("C", "Sacrifice another black creature: Draw a card.", "black"),
        ("C", "Sacrifice another creature or artifact: Draw a card.", "artifact"),
    ] {
        let (_, residual) = compile_card_unread("Test Card", text, types, None);
        assert!(residual.iter().any(|r| r.text.to_lowercase().contains(want)), "{text}: {residual:?}");
    }
}

/// Why the check may drop "another": a compiled sacrifice cost never offers its own source.
#[test]
fn the_engine_does_not_offer_the_source_for_a_sacrifice_another_cost() {
    let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange"]);
    let p = PlayerId(0);
    let name = "Warren Soultrader";
    assert!(card(fixture(), name).oracle.contains("Sacrifice another creature"));
    let words = vocabulary(&Inputs::load(&project()).unwrap());
    let v = missing_words(name, &card(fixture(), name).oracle, "C", None, &words);
    assert!(!v.iter().any(|s| s.contains("\"another\"")), "{v:?}");
    let m = perm(&mut g, p, name);
    assert!(sim_core::dsl::human_abilities(&g, p, m).iter().any(|a| a.0.contains("sacrifice a creature")));
    let ability = sim_core::dsl::human_abilities(&g, p, m)[0].1;
    assert!(!sim_core::dsl::activate(&mut g, p, m, ability).unwrap(), "no other creature: refused");
    assert!(g.perm(m).on_bf);
}

/// Why the check may drop a true fetch's land types: the engine's table says what each card prints, and its search
/// follows the table.
#[test]
fn the_engine_fetches_only_the_printed_land_types() {
    let words = vocabulary(&Inputs::load(&project()).unwrap());
    for name in ["Polluted Delta", "Arid Mesa", "Windswept Heath"] {
        let c = card(fixture(), name);
        assert!(c.missing.is_empty() && !c.unread.iter().any(|u| u.starts_with("search filter")), "{c:?}");
        // without the card's name the table has no row: the words are reported
        let v = missing_words("Test Card", &c.oracle, "L", None, &words);
        assert_eq!(v.iter().filter(|s| s.starts_with("missing word:")).count(), 2, "{v:?}");
    }
    for (lib, fetched) in [(["Forest", "Island"], Some("Island")), (["Forest", "Mountain"], None)] {
        let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange"]);
        let p = PlayerId(0);
        g.player_mut(p).library = lib.iter().map(|n| sim_core::testkit::card(&g, n)).collect();
        let c = hand(&mut g, p, &["Polluted Delta"])[0];
        sim_core::engine::turn::play_land_card(&mut g, p, c, "hand").unwrap();
        sim_core::engine::stack::settle_stack(&mut g).unwrap();
        let got = g.player(p).lands.iter().map(|&l| g.perm(l).name.to_string()).find(|n| lib.contains(&n.as_str()));
        assert_eq!(got.as_deref(), fetched);
    }
}

#[test]
fn a_changed_card_is_listed_by_the_normal_report() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cardgen"))
        .current_dir(&project().root)
        .args(["audit", "--unread"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("Check against the baseline: 0 line(s) to review"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_baseline_is_not_written_from_nothing_without_the_flag() {
    let dir = std::process::Command::new("mktemp").args(["-d", "/tmp/unread-cli.XXXXXXXX"]).output().unwrap();
    let dir = PathBuf::from(String::from_utf8(dir.stdout).unwrap().trim());
    // a project of links to this one, without the baseline
    let root = project().root.canonicalize().unwrap();
    let copy = dir.join("code");
    std::fs::create_dir_all(copy.join("rust/crates/cardgen/tests/fixtures")).unwrap();
    for (from, to) in [(root.join("data"), "data"), (root.join("rust/crates/sim-core"), "rust/crates/sim-core")] {
        std::os::unix::fs::symlink(from, copy.join(to)).unwrap();
    }
    std::os::unix::fs::symlink(root.join("../decklists"), dir.join("decklists")).unwrap();
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_cardgen")).arg("--root").arg(&copy).args(args).output().unwrap()
    };
    let out = run(&["audit", "--unread", "--write-baseline"]);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    let written = copy.join("rust/crates/cardgen/tests/fixtures/unread_known.json");
    assert!(!out.status.success() && err.contains("--from-nothing") && !written.exists(), "{err}");
    let out = run(&["audit", "--unread", "--write-baseline", "--from-nothing"]);
    assert!(out.status.success() && written.exists(), "{}", String::from_utf8_lossy(&out.stderr));
    // an entry for a card no deck or card cache holds can still be settled, and a name nothing knows is refused
    let mut base = Baseline::parse(&std::fs::read_to_string(&written).unwrap()).unwrap();
    let entry = Reviewed { state: State::Faulty, why: vec!["a fault".into()], ..Default::default() };
    base.cards.insert("Card Of No Deck".into(), entry);
    std::fs::write(&written, base.render()).unwrap();
    for (name, ok) in [("Card Of No Deck", true), ("No Such Card", false)] {
        let out = run(&["audit", "--unread", "--mark", name, "--repaired", "a fault"]);
        assert_eq!(out.status.success(), ok, "{name}: {}", String::from_utf8_lossy(&out.stderr));
    }
    let left = Baseline::parse(&std::fs::read_to_string(&written).unwrap()).unwrap();
    assert!(!left.cards.contains_key("Card Of No Deck"));
    std::fs::remove_dir_all(&dir).unwrap();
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
