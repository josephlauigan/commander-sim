//! Third adversarial review of the unread-text check (`cardgen/src/unread.rs`), by a reviewer who wrote none of it. A
//! test that fails for an open defect is ignored with its reason and states what should happen; the others are attacks
//! that held.
use cardgen::data::Project;
use cardgen::export::Inputs;
use cardgen::json::J;
use cardgen::scryfall::key;
use cardgen::unread::{Baseline, CardText, DELEGATES, State, check, collect, mark, open_tests, regenerate, repaired};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

const FIXTURE: &str = include_str!("fixtures/unread_known.json");
/// one audit reason, then two witnesses no other card names
const WHISPER: &str = "Night's Whisper";
/// it shares its witness with Krark-Clan Ironworks and Skullport Merchant
const CHEF: &str = "Dockside Chef";

fn project() -> Project {
    Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."))
}

fn baseline() -> Baseline {
    Baseline::parse(FIXTURE).unwrap()
}

fn open() -> BTreeSet<String> {
    static O: OnceLock<BTreeSet<String>> = OnceLock::new();
    O.get_or_init(|| open_tests(&project().root).unwrap()).clone()
}

fn fixture() -> &'static Vec<CardText> {
    static F: OnceLock<Vec<CardText>> = OnceLock::new();
    F.get_or_init(|| {
        let inp = Inputs::load(&project()).unwrap();
        collect(&inp, &inp.build().cards, false, None).unwrap()
    })
}

fn witnesses(base: &Baseline, name: &str) -> Vec<String> {
    base.cards[name].why.iter().filter_map(|w| w.strip_prefix("witness ")).map(String::from).collect()
}

/// the lines of the check about one card
fn about(name: &str, lines: Vec<String>) -> Vec<String> {
    lines.into_iter().filter(|l| l.starts_with(&format!("{name} | "))).collect()
}

/// the baseline and the open tests, with nothing to say of the cards the attacks use
fn clean() -> (Baseline, BTreeSet<String>) {
    let (base, all) = (baseline(), open());
    let said = check(fixture(), &base, &all);
    for n in [WHISPER, CHEF, "Counterspell"] {
        assert_eq!(about(n, said.clone()), Vec::<String>::new(), "control: the check passes");
    }
    (base, all)
}

// ================================================================== a reason leaves the baseline
#[test]
#[ignore = "advt: the printed --repaired numbers shift: run in order they take away a fault nobody repaired, open"]
fn the_printed_repaired_commands_take_only_the_repaired_faults() {
    let (base, all) = clean();
    let unrepaired = "rules: a fault found later";
    let base = mark(fixture(), &base, &all, WHISPER, State::Faulty, Some(unrepaired)).unwrap();
    let own = witnesses(&base, WHISPER);
    assert_eq!(own.len(), 2, "{own:?}");
    let now: BTreeSet<String> = all.into_iter().filter(|w| !own.contains(w)).collect(); // both repaired in one PR
    let command = format!("--mark \"{WHISPER}\" --repaired ");
    let said = check(fixture(), &base, &now);
    let printed: Vec<String> = said
        .iter()
        .filter_map(|l| l.split_once(&command))
        .map(|(_, rest)| rest.split('`').next().unwrap().trim().trim_matches('"').to_string())
        .collect();
    assert_eq!(printed.len(), 2, "one command for each repaired witness: {said:?}");
    let mut after = base;
    for which in &printed {
        after = repaired(fixture(), &after, &now, WHISPER, which).unwrap().0;
    }
    let left = &after.cards[WHISPER].why;
    assert!(left.iter().any(|w| w == unrepaired), "`--repaired` {printed:?} left {left:?}");
}

#[test]
#[ignore = "advt: a former witness that is open again is plain text: the check is silent and --repaired takes it, open"]
fn a_former_witness_that_is_open_again_still_holds_its_fault() {
    let (base, all) = clean();
    let own = witnesses(&base, CHEF);
    assert_eq!(own.len(), 1, "{own:?}");
    // a branch renames the test; the card is marked for another fault there; the merge brings the old name back
    let renamed: BTreeSet<String> = all.iter().filter(|w| **w != own[0]).cloned().collect();
    let base = mark(fixture(), &base, &renamed, CHEF, State::Faulty, Some("rules: a fault found later")).unwrap();
    let at = base.cards[CHEF].why.iter().position(|w| w.ends_with(&own[0])).unwrap();
    assert_eq!(base.cards[CHEF].why[at], format!("the fault of the former witness {}", own[0]), "control");
    let mut said = check(fixture(), &base, &all);
    said.retain(|l| l.contains(CHEF) || l.contains(&own[0]));
    let taken = repaired(fixture(), &base, &all, CHEF, &(at + 1).to_string());
    assert!(
        !said.is_empty() || taken.is_err(),
        "{} fails, the check is silent and its fault can be taken away",
        own[0]
    );
}

#[test]
#[ignore = "advt: a reason that is a number can be stored, and --repaired reads it as a position, open"]
fn a_reason_that_is_a_number_is_not_another_reasons_position() {
    let (base, all) = clean();
    let Ok(base) = mark(fixture(), &base, &all, WHISPER, State::Faulty, Some("1")) else { return };
    let (_, taken) = repaired(fixture(), &base, &all, WHISPER, "1").unwrap();
    assert_eq!(taken, "1", "asked to take the reason \"1\" away");
}

#[test]
#[ignore = "advt: a faulty entry under a card's other printed name is hidden behind an unread one, open"]
fn a_faulty_entry_under_the_known_name_is_not_hidden() {
    // a deck may list a card by a name printed on one version of it; the cache knows it by its own name (`known_as`)
    let (mut base, all) = clean();
    let mut cards = fixture().clone();
    let c = cards.iter_mut().find(|c| c.name == "Counterspell").unwrap();
    c.known_as = "Counterspell, Under Its Own Name".into();
    let mut faulty = base.cards["Counterspell"].clone();
    (faulty.state, faulty.why) = (State::Faulty, vec!["rules: a fault".into()]);
    base.cards.insert(c.known_as.clone(), faulty);
    let said = check(&cards, &base, &all);
    assert!(said.iter().any(|l| l.contains("Under Its Own Name")), "the faulty entry is named nowhere: {said:?}");
}

#[test]
fn a_repaired_reason_is_taken_once_and_named() {
    let (base, all) = clean();
    // two equal reasons, by hand: one command takes one of them
    let mut twice = base.clone();
    let r = twice.cards.get_mut(WHISPER).unwrap();
    r.why = vec!["the same".into(), "the same".into()];
    let (after, taken) = repaired(fixture(), &twice, &all, WHISPER, "the same").unwrap();
    assert_eq!((taken.as_str(), after.cards[WHISPER].why.as_slice()), ("the same", &["the same".to_string()][..]));
    assert_eq!(after.cards[WHISPER].state, State::Faulty);
    // numbers outside the list, and a witness that still fails
    for which in ["0", "99", "-1", "", "the same "] {
        assert!(repaired(fixture(), &base, &all, WHISPER, which).is_err(), "{which:?}");
    }
    for (i, w) in base.cards[WHISPER].why.iter().enumerate().filter(|(_, w)| w.starts_with("witness ")) {
        assert!(repaired(fixture(), &base, &all, WHISPER, &(i + 1).to_string()).is_err(), "{w} is open");
        assert!(repaired(fixture(), &base, &all, WHISPER, w).is_err(), "{w} is open");
    }
}

#[test]
fn taking_the_last_reason_leaves_the_card_unread() {
    let (base, all) = clean();
    let mut b = base;
    for left in (0..b.cards["Mondrak, Glory Dominus"].why.len()).rev() {
        b = repaired(fixture(), &b, &all, "Mondrak, Glory Dominus", "1").unwrap().0;
        let r = &b.cards["Mondrak, Glory Dominus"];
        assert_eq!((r.why.len(), r.state), (left, if left == 0 { State::Unread } else { State::Faulty }));
    }
}

#[test]
fn write_baseline_keeps_every_reason_of_every_card_whatever_the_decks_hold() {
    let (base, all) = clean();
    let reasons = |b: &Baseline| b.cards.iter().map(|(n, r)| (n.clone(), r.why.len())).filter(|x| x.1 > 0).collect();
    let want: BTreeSet<(String, usize)> = reasons(&base);
    let half: Vec<CardText> =
        fixture().iter().enumerate().filter(|(i, _)| i % 2 == 0).map(|(_, c)| c.clone()).collect();
    let mut b = base;
    for cards in [&half, &vec![], fixture(), &half, fixture()] {
        b = regenerate(cards, &b, &all);
        assert_eq!(reasons(&b), want);
    }
    assert!(b.cards.values().all(|r| r.why.is_empty() || r.state == State::Faulty));
}

// ================================================================== the baseline file
#[test]
fn a_duplicate_line_is_refused_in_either_block() {
    let line = |start: &str| FIXTURE.lines().find(|l| l.starts_with(start)).unwrap().trim_end_matches(',').to_string();
    let cards = line(&format!("  \"{WHISPER}\": {{\"state\""));
    let strings = FIXTURE.lines().find(|l| l.starts_with("  \"") && l.contains(": [")).unwrap().trim_end_matches(',');
    for l in [cards.as_str(), strings] {
        let twice = FIXTURE.replacen(l, &format!("{l},\n{l}"), 1);
        assert!(Baseline::parse(&twice).is_err(), "{}", &l[..l.len().min(60)]);
    }
    let r = Baseline::parse(&FIXTURE.replacen("{\"state\":", "{\"state\":\"unread\",\"state\":", 1));
    assert!(r.is_err(), "a state given twice");
}

// ================================================================== what the filters take for granted
#[test]
fn each_delegate_is_the_card_of_one_call() {
    // the count in tests/unread.rs holds when one card is swapped for another, and reads `impls/*.rs` only: here every
    // use of the function outside the language itself is found, and each call's file names a delegate
    let mut files = vec![project().root.join("rust/crates/sim-core/src")];
    let mut uses = vec![];
    while let Some(f) = files.pop() {
        if f.is_dir() {
            files.extend(std::fs::read_dir(f).unwrap().map(|e| e.unwrap().path()));
        } else if !f.ends_with("engine/cast.rs") {
            let text = std::fs::read_to_string(&f).unwrap_or_default();
            let code: String = text.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n");
            uses.extend(code.matches("dsl::resolve_spell").map(|_| code.clone()));
            assert!(!code.contains("use crate::dsl::{") || !code.contains("resolve_spell"), "imported in {f:?}");
        }
    }
    let names = |t: &String, n: &str| t.contains(&format!("\"{n}\""));
    assert_eq!(uses.len(), DELEGATES.len());
    assert!(uses.iter().all(|t| DELEGATES.iter().any(|n| names(t, n))));
    assert!(DELEGATES.iter().all(|n| uses.iter().any(|t| names(t, n))));
}

#[test]
fn a_narrowed_sacrifice_cost_is_never_read() {
    // Zuran Orb's cost in other words: each is flagged, or its line has no compiled ability at all (`uncompiled`)
    let mut silent = vec![];
    for what in [
        "a Forest",
        "another land",
        "a nontoken artifact",
        "two lands",
        "a black creature",
        "a Goblin",
        "three creatures",
    ] {
        let mut inp = Inputs::load(&project()).unwrap();
        let mut rec = inp.cache.get("Zuran Orb").unwrap().clone();
        let J::Obj(o) = &mut rec else { unreachable!() };
        o.set("oracle_text", format!("Sacrifice {what}: You gain 2 life."));
        inp.cache.insert(key("Zuran Orb"), rec);
        let built = inp.build().cards;
        let c = collect(&inp, &built, false, None).unwrap().into_iter().find(|c| c.name == "Zuran Orb").unwrap();
        if c.findings().is_empty() {
            silent.push(what);
        }
    }
    assert!(silent.is_empty(), "no finding for \"Sacrifice {silent:?}\"");
}

// ================================================================== names
#[test]
fn a_card_beside_a_split_card_of_its_front_name_is_told_apart() {
    // two entries, "A" and "A // B", both cards of a deck: each keeps its own
    let (mut base, all) = clean();
    let mut cards = fixture().clone();
    let mut twin = cards.iter().find(|c| c.name == "Counterspell").unwrap().clone();
    twin.name = "Counterspell // Twin".into();
    twin.known_as = twin.name.clone();
    cards.push(twin);
    let mut r = base.cards["Counterspell"].clone();
    r.state = State::Read;
    base.cards.insert("Counterspell // Twin".into(), r);
    let b = mark(&cards, &base, &all, "Counterspell // Twin", State::Faulty, Some("rules: a fault")).unwrap();
    assert_eq!(b.cards["Counterspell"], base.cards["Counterspell"]);
    assert_eq!(b.cards["Counterspell // Twin"].state, State::Faulty);
    let again = regenerate(&cards, &b, &all);
    assert_eq!((again.cards["Counterspell"].state, again.cards["Counterspell // Twin"].state), {
        (b.cards["Counterspell"].state, State::Faulty)
    });
}
