//! Second adversarial review of the unread-text check (`cardgen/src/unread.rs`), by a reviewer who wrote none of it. A
//! test that fails for an open defect is ignored with its reason and states what should happen; the others are attacks
//! that held.
use cardgen::data::Project;
use cardgen::export::Inputs;
use cardgen::json::J;
use cardgen::scryfall::key;
use cardgen::unread::{Baseline, CardText, State, check, collect, mark, open_tests, regenerate};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::OnceLock;

const FILE: &str = "rust/crates/cardgen/tests/fixtures/unread_known.json";
/// four audit reasons, no witness
const MONDRAK: &str = "Mondrak, Glory Dominus";

fn project() -> Project {
    Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."))
}

fn baseline() -> Baseline {
    Baseline::parse(include_str!("fixtures/unread_known.json")).unwrap()
}

fn open() -> BTreeSet<String> {
    open_tests(&project().root).unwrap()
}

fn fixture() -> &'static Vec<CardText> {
    static F: OnceLock<Vec<CardText>> = OnceLock::new();
    F.get_or_init(|| {
        let inp = Inputs::load(&project()).unwrap();
        collect(&inp, &inp.build().cards, false, None).unwrap()
    })
}

/// The cards after a change to one card's cached Oracle text.
fn with_text(name: &str, change: impl FnOnce(&str) -> String) -> CardText {
    let mut inp = Inputs::load(&project()).unwrap();
    let mut rec = inp.cache.get(name).unwrap().clone();
    let J::Obj(o) = &mut rec else { unreachable!() };
    let text = change(o.get("oracle_text").and_then(J::as_str).unwrap());
    o.set("oracle_text", text);
    inp.cache.insert(key(name), rec);
    let built = inp.build().cards;
    collect(&inp, &built, false, None).unwrap().into_iter().find(|c| c.name == name).unwrap()
}

/// A project of links to this one with its own baseline file, and its own decks.json when `decks` changes it.
struct Copy(PathBuf);
impl Copy {
    fn new(decks: impl FnOnce(String) -> String) -> Self {
        let out = Command::new("mktemp").args(["-d", "/tmp/adv-unread2.XXXXXXXX"]).output().unwrap();
        let dir = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
        let root = project().root.canonicalize().unwrap();
        let link = |from: PathBuf, to: PathBuf| std::os::unix::fs::symlink(from, to).unwrap();
        std::fs::create_dir_all(dir.join("code/rust/crates/cardgen/tests/fixtures")).unwrap();
        std::fs::create_dir_all(dir.join("code/data")).unwrap();
        for e in std::fs::read_dir(root.join("data")).unwrap() {
            let e = e.unwrap();
            if e.file_name() != "decks.json" {
                link(e.path(), dir.join("code/data").join(e.file_name()));
            }
        }
        let text = decks(std::fs::read_to_string(root.join("data/decks.json")).unwrap());
        std::fs::write(dir.join("code/data/decks.json"), text).unwrap();
        link(root.join("rust/crates/sim-core"), dir.join("code/rust/crates/sim-core"));
        link(root.join("../decklists"), dir.join("decklists"));
        std::fs::copy(root.join(FILE), dir.join("code").join(FILE)).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        let root = self.0.join("code");
        let mut c = Command::new(env!("CARGO_BIN_EXE_cardgen"));
        c.arg("--root").arg(root).args(["audit", "--unread"]).args(args).output().unwrap()
    }
    fn baseline(&self) -> Baseline {
        Baseline::parse(&std::fs::read_to_string(self.0.join("code").join(FILE)).unwrap()).unwrap()
    }
}
impl Drop for Copy {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn said(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

// ================================================================== a fault leaves the baseline without a decision
#[test]
#[ignore = "advt: a repaired witness's advice, --mark CARD read, drops the card's other faults unsaid, open"]
fn a_repaired_witness_does_not_take_the_other_faults_along() {
    // one fault of a card is repaired; the check says to run `--mark CARD read`; the card's audit faults are still there
    let (base, all) = (baseline(), open());
    let mut lost = vec![];
    for (name, r) in base.cards.iter().filter(|(_, r)| r.why.iter().any(|w| w.starts_with("audit "))) {
        let own: Vec<&str> = r.why.iter().filter_map(|w| w.strip_prefix("witness ")).collect();
        if own.is_empty() {
            continue;
        }
        let mut now = all.clone();
        own.iter().for_each(|w| assert!(now.remove(*w), "{name}: {w}"));
        let line = check(fixture(), &base, &now).into_iter().find(|l| l.starts_with(&format!("{name} | witness")));
        let line = line.expect("the repair is reported");
        assert!(line.contains(&format!("--mark \"{name}\" read")), "{line}");
        let named = r.why.iter().filter(|w| w.starts_with("audit ")).all(|w| line.contains(w.as_str()));
        if !named && mark(fixture(), &base, &now, name, State::Read, None).is_ok() {
            lost.push(name);
        }
    }
    assert!(lost.is_empty(), "{} cards lose unrepaired faults by the command the check prints: {lost:?}", lost.len());
}

#[test]
#[ignore = "advt: --mark CARD read or unread prints nothing about the reasons it deletes, open"]
fn the_mark_command_names_the_reasons_it_drops() {
    let reason = baseline().cards[MONDRAK].why[0].clone();
    for state in ["read", "unread"] {
        let p = Copy::new(|d| d);
        let out = p.run(&["--mark", MONDRAK, state]);
        assert!(!out.status.success() || said(&out).contains(&reason), "{state}: it says only {:?}", said(&out));
    }
}

#[test]
#[ignore = "advt: a card written on two lines (both sides of a conflict kept) is read as its last line, open"]
fn a_card_on_two_lines_is_refused() {
    // the advice for a conflict is "one line is one card: keep both sides' edits"
    let text = include_str!("fixtures/unread_known.json");
    let line = text.lines().find(|l| l.starts_with(&format!("  \"{MONDRAK}\": {{"))).unwrap();
    let theirs = format!("  \"{MONDRAK}\": {{\"state\":\"unread\",\"oracle\":\"x\"}},");
    let both = text.replacen(line, &format!("{line}\n{theirs}"), 1);
    let kept = Baseline::parse(&both).map(|b| (b.cards[MONDRAK].state, b.cards[MONDRAK].why.len()));
    assert!(matches!(kept, Err(_) | Ok((State::Faulty, 4))), "the faulty line is dropped unsaid: {kept:?}");
}

#[test]
#[ignore = "advt: an open witness that no entry names passes, so a fault dropped by hand or in a merge is unseen, open"]
fn an_open_witness_without_a_faulty_card_is_reported() {
    let (cards, open) = (fixture(), open());
    // Night's Whisper is settled by hand as `--mark` would refuse to: its witnesses are still ignored and failing
    let mut base = baseline();
    let r = base.cards.get_mut("Night's Whisper").unwrap();
    assert!(r.why.iter().any(|w| w.starts_with("witness ")));
    (r.state, r.why) = (State::Read, vec![]);
    assert!(!check(cards, &base, &open).is_empty(), "read, with an open witness of its fault");
}

#[test]
#[ignore = "advt: reasons on a card whose state is not faulty pass the check and the command deletes them, open"]
fn reasons_of_a_card_that_is_not_faulty_are_reported() {
    let mut base = baseline();
    base.cards.get_mut(MONDRAK).unwrap().state = State::Unread; // a merge took one side's state and the other's reasons
    let said = check(fixture(), &base, &open());
    let after = regenerate(fixture(), &base, &open());
    let kept = after.cards[MONDRAK].why.len();
    assert!(!said.is_empty() || kept == 4, "the check says nothing and {} reasons are gone", 4 - kept);
}

#[test]
#[ignore = "advt: a read card stays read when the check finds something new in it, open"]
fn a_read_card_with_a_new_finding_is_not_read() {
    let mut base = baseline();
    let name = "Lyra Dawnbringer";
    assert_eq!(base.cards[name].state, State::Read);
    base.strings.remove(name); // as it was before the check learnt to see this line
    assert!(check(fixture(), &base, &open()).iter().any(|l| l.starts_with(&format!("{name} | new: "))));
    let after = regenerate(fixture(), &base, &open());
    assert_ne!(after.cards[name].state, State::Read, "nobody read the new finding");
}

// ================================================================== names
#[test]
#[ignore = "advt: an entry under the full name does not count when a deck lists the front face's name, open"]
fn a_front_face_name_finds_the_cards_entry() {
    // the Godo and Winota lists (decklists/pool/retired) print "1 Shatterskull Smashing"; the kept entry is the full name
    let (front, full) = ("Shatterskull Smashing", "Shatterskull Smashing // Shatterskull, the Hammer Pass");
    let base = baseline();
    assert_eq!((base.cards[full].state, base.cards.contains_key(front)), (State::Faulty, false));
    let p = Copy::new(|d| d.replacen("\"Lyra Dawnbringer\"", &format!("\"Lyra Dawnbringer\", \"{front}\""), 1));
    let out = p.run(&["--write-baseline"]);
    assert!(out.status.success(), "{}", said(&out));
    let r = &p.baseline().cards[front];
    assert!(r.state == State::Faulty || said(&out).contains(full), "{:?}; {}", r.state, said(&out));
}

#[test]
#[ignore = "advt: --mark takes a card's name in another spelling and writes an entry no deck will ever use, open"]
fn marking_a_name_in_another_spelling_marks_that_card() {
    for name in ["counterspell", "Counterspell "] {
        let p = Copy::new(|d| d);
        let out = p.run(&["--mark", name, "faulty", "--why", "a fault"]);
        let state = p.baseline().cards["Counterspell"].state;
        assert!(!out.status.success() || state == State::Faulty, "{name:?}: {:?}, the card is {state:?}", said(&out));
    }
}

#[test]
fn marking_reads_its_arguments_right() {
    let p = Copy::new(|d| d);
    for (args, ok) in [
        (vec!["--mark", "Read the Bones", "read"], true),
        (vec!["--mark", "Read the Bones", "faulty", "--why", "unread, not read"], true),
        (vec!["--mark", "Counterspell", "faulty", "--why", "read"], true),
        (vec!["--mark", "Counterspell", "faulty"], false),
        (vec!["--mark", "Counterspell", "faulty", "--why", " "], false),
        (vec!["--mark", "Counterspell"], false),
        (vec!["--mark", "Counterspell", "read", "unread"], false),
        (vec!["--mark", "Counterspell", "read", "--why", "x"], false),
        (vec!["--mark", "No Such Card", "faulty", "--why", "x"], false),
        (vec!["--mark", "Vivi Ornitier", "read"], false),   // in no deck
        (vec!["--mark", "Night's Whisper", "read"], false), // its witnesses are open
        (vec!["--mark", "Counterspell", "read", "--mine"], false),
    ] {
        let before = p.baseline();
        let out = p.run(&args);
        assert_eq!(out.status.success(), ok, "{args:?}: {}", said(&out));
        let after = p.baseline();
        let changed: Vec<_> = after.cards.iter().filter(|(n, r)| before.cards.get(*n) != Some(*r)).collect();
        assert!(changed.iter().all(|(n, _)| ok && *n == args[1]), "{args:?}: {changed:?}");
        assert_eq!((before.cards.len(), &before.strings), (after.cards.len(), &after.strings), "{args:?}");
    }
    let b = p.baseline();
    assert_eq!(b.cards["Read the Bones"].why, ["unread, not read"]);
    assert_eq!(b.cards["Counterspell"].why, ["read"]);
}

#[test]
#[ignore = "advt: the printed `--mark CARD faulty --why` leaves the dead witness's line until the baseline is written, open"]
fn the_printed_command_settles_a_gone_witness() {
    // Night's Whisper's test was renamed: the check prints two commands, "repaired" and "if not"; the second one is run
    let (base, mut now) = (baseline(), open());
    let name = "Night's Whisper";
    now.retain(|w| !base.cards[name].why.contains(&format!("witness {w}")));
    assert!(
        check(fixture(), &base, &now)
            .iter()
            .any(|l| l.contains(&format!("`cardgen audit --unread --mark \"{name}\" faulty --why TEXT`")))
    );
    let after = mark(fixture(), &base, &now, name, State::Faulty, Some("it still loses no life")).unwrap();
    let left = check(fixture(), &after, &now);
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_read_card_that_left_changed_and_came_back_is_unread() {
    let (base, name) = (baseline(), "Counterspell");
    assert_eq!(base.cards[name].state, State::Read);
    let mut cards = fixture().clone();
    let i = cards.iter().position(|c| c.name == name).unwrap();
    let mut card = cards.remove(i);
    let out = regenerate(&cards, &base, &open());
    assert!(check(&cards, &out, &open()).is_empty());
    // unchanged, it is still read; changed meanwhile, the check says so and the command makes it unread
    cards.insert(i, card.clone());
    assert_eq!(regenerate(&cards, &out, &open()).cards[name], base.cards[name]);
    card.digest.oracle = "changed".into();
    cards[i] = card;
    let said = check(&cards, &out, &open());
    assert!(said.iter().any(|l| l.starts_with("Counterspell | changed since")), "{said:?}");
    assert_eq!(regenerate(&cards, &out, &open()).cards[name].state, State::Unread);
}

// ================================================================== what the filters hide
#[test]
#[ignore = "advt: \"Sacrifice a land\" counts as read, but no engine path can pay it (Zuran Orb, Sylvan Safekeeper), open"]
fn a_land_sacrifice_cost_is_named() {
    let base = baseline();
    let silent: Vec<&str> = fixture()
        .iter()
        .filter(|c| c.oracle.starts_with("Sacrifice a land:") && c.findings().is_empty())
        .filter(|c| base.cards[&c.name].state != State::Faulty)
        .map(|c| c.name.as_str())
        .collect();
    assert!(silent.is_empty(), "no finding and no fault: {silent:?}");
}

#[test]
#[ignore = "advt: a resolve hook that runs the compiled spell (Damn) hides the words that spell misses, open"]
fn a_hook_that_runs_the_compiled_spell_hides_no_missing_word() {
    // Beast Within's second sentence: the compiled token keeps neither "green" nor "Beast"
    let more = "Destroy target creature. Its controller creates a 3/3 green Beast creature token.";
    let green = |c: &CardText| c.missing.iter().any(|m| m.contains("\"green\""));
    let other = with_text("Beast Within", |_| more.into());
    assert!(green(&other), "control: {:?} / {:?}", other.missing, other.unread);
    let line = "Destroy target creature. A creature destroyed this way can't be regenerated.";
    // `damn_resolve` calls `dsl::resolve_spell`, so the compiled line is what runs
    let damn = with_text("Damn", |t| t.replacen(line, more, 1));
    assert!(damn.oracle.contains(more) && green(&damn), "{:?} / {:?}", damn.missing, damn.unread);
}

#[test]
#[ignore = "advt: a fetch land's two types are dropped from every line of the card, not only from its search, open"]
fn a_fetch_lands_other_lines_keep_their_words() {
    let line = "Other Island creatures you control get +1/+1 and have first strike.";
    let island = |c: &CardText| c.missing.iter().any(|m| m.starts_with("missing word: \"island\"") && m.contains(line));
    let other = with_text("Prismatic Vista", |t| format!("{t}\n{line}")); // fetches no two types: nothing is dropped
    let delta = with_text("Polluted Delta", |t| format!("{t}\n{line}"));
    assert!(island(&other), "control: {:?} / {:?}", other.missing, other.unread);
    assert!(island(&delta), "{:?} / {:?}", delta.missing, delta.unread);
}

// ================================================================== the token reader
#[test]
fn odd_rust_does_not_confuse_the_reader() {
    let p = Copy::new(|d| d);
    let dir = p.0.join("tests-only");
    let at = |text: &str| {
        let f = dir.join("rust/crates/sim-core/tests/card_text_x.rs");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
        open_tests(&dir).unwrap().into_iter().collect::<Vec<_>>()
    };
    let hit = "#[test]\n#[ignore = \"x\"]\nfn w() {}\n";
    for before in [
        "fn f<'a>(x: &'a str, c: char) -> &'a str { if c == '\"' || c == '\\'' || c == '{' { x } else { x } }\n",
        "const S: &str = r##\"#[ignore] fn no() {} \"# \"##;\n",
        "const B: &[u8] = b\"\\\"#[ignore] fn no() {}\";\nconst Q: u8 = b'\"';\n",
        "/* outer /* #[ignore] */ fn no() {} */\n",
        "macro_rules! open { ($n:ident, $w:literal, $b:expr) => { #[test] #[ignore = $w] fn $n() { $b } }; }\n",
        "#[ignore] const NOT_A_FN: u8 = 1; fn no() { 'outer: loop { break 'outer; } }\n",
        "#[allow(clippy::x)] #[should_panic(expected = \"#[ignore]\")] #[test] fn no() {}\n",
        "mod m { #[test] fn no() { let _ = \"é\\\\\"; } }\n",
    ] {
        assert_eq!(at(&format!("{before}{hit}")), ["card_text_x::w"], "{before}");
    }
    let nested = "#[test]\n#[cfg_attr(all(), ignore = \"a ] b\")]\npub(crate) async unsafe fn w() {}\n";
    assert_eq!(at(nested), ["card_text_x::w"]);
    assert_eq!(at("open!(w, \"x\", { fn inner() {} });\n"), ["card_text_x::w"]);
}

#[test]
#[ignore = "advt: a test in a module is recorded without the module, so its twin elsewhere in the file keeps it open, open"]
fn a_modules_test_is_told_from_its_twin() {
    let p = Copy::new(|d| d);
    let f = p.0.join("rust/crates/sim-core/tests/card_text_x.rs");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, "mod ai { #[test] fn w() {} }\nmod person { #[test] #[ignore] fn w() {} }\n").unwrap();
    let open = open_tests(&p.0).unwrap();
    assert!(open.iter().all(|w| w.contains("person")), "the test binary lists person::w, the check {open:?}");
}
