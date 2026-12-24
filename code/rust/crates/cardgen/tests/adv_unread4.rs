//! Fourth adversarial review of the unread-text check (`cardgen/src/unread.rs`), by a reviewer who wrote none of it. A
//! test that fails for an open defect is ignored with its reason and states what should happen; the others are attacks
//! that held.
use cardgen::data::Project;
use cardgen::export::Inputs;
use cardgen::unread::{Baseline, CardText, Reviewed, State, check, collect, mark, open_tests, regenerate, repaired};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

const FIXTURE: &str = include_str!("fixtures/unread_known.json");
/// it shares its witness with Krark-Clan Ironworks and Skullport Merchant
const CHEF: &str = "Dockside Chef";
/// marked "read"
const READ: &str = "Defense Grid";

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

fn witness_of(base: &Baseline, name: &str) -> String {
    base.cards[name].why.iter().find_map(|w| w.strip_prefix("witness ")).unwrap().into()
}

fn with_reasons(name: &str, why: &[&str]) -> Baseline {
    let mut base = baseline();
    let r = base.cards.get_mut(name).unwrap();
    (r.state, r.why) = (State::Faulty, why.iter().map(|w| w.to_string()).collect());
    base
}

#[test]
fn the_baseline_passes_its_own_check() {
    assert_eq!(check(fixture(), &baseline(), &open()), Vec::<String>::new());
}

// ================================================================== a reason or a faulty state that leaves
#[test]
#[ignore = "advt: a witness line with a capital or a second space is plain text: the check is silent and it can be taken away while its test is open, open"]
fn a_witness_line_written_a_little_differently_still_holds_its_fault() {
    // the words "witness X" written by hand with one character more, for a test two other cards also name
    let all = open();
    let test = witness_of(&baseline(), CHEF);
    let mut lost = vec![];
    for line in
        [format!("witness {test} "), format!("Witness {test}"), format!("witness  {test}"), format!("witness {test}.")]
    {
        let base = with_reasons(CHEF, &[&line]);
        let said = check(fixture(), &base, &all).iter().any(|l| l.contains(CHEF));
        if !said && repaired(fixture(), &base, &all, CHEF, &line).is_ok() {
            lost.push(line);
        }
    }
    assert!(
        lost.is_empty(),
        "{test} is open, the check says nothing of {CHEF} and its fault can be taken away: {lost:?}"
    );
}

#[test]
fn reasons_that_differ_only_in_spaces_are_two() {
    let all = open();
    let base = with_reasons(CHEF, &["rules: a fault", "rules: a  fault", "rules: a fault "]);
    let next = regenerate(fixture(), &base, &all);
    assert_eq!(next.cards[CHEF].why.len(), 3);
    let read_back = Baseline::parse(&next.render()).unwrap();
    let (after, taken) = repaired(fixture(), &read_back, &all, CHEF, "rules: a  fault").unwrap();
    assert_eq!(taken, "rules: a  fault");
    assert_eq!(after.cards[CHEF].why, ["rules: a fault", "rules: a fault "]);
    assert_eq!(after.cards[CHEF].state, State::Faulty);
}

#[test]
fn a_witness_named_twice_stays_once_and_other_text_stays() {
    let all = open();
    let test = witness_of(&baseline(), CHEF);
    let (w, gone, former) = (
        format!("witness {test}"),
        format!("witness {test} is gone: check and edit by hand"),
        format!("the fault of the former witness {test}"),
    );
    let noted = format!("{former}, and the sacrifice too");
    let base = with_reasons(CHEF, &[&gone, &former, &w, &noted, "rules: x", "rules: x"]);
    let next = regenerate(fixture(), &base, &all);
    assert_eq!(next.cards[CHEF].why, [w.as_str(), noted.as_str(), "rules: x", "rules: x"]);
    let next = mark(fixture(), &base, &all, CHEF, State::Faulty, Some("rules: y")).unwrap();
    assert_eq!(next.cards[CHEF].why, [w.as_str(), noted.as_str(), "rules: x", "rules: x", "rules: y"]);
}

#[test]
fn a_faulty_entry_in_another_letter_case_is_named() {
    let all = open();
    for other in [
        READ.to_uppercase(),
        READ.to_lowercase(),
        format!("{READ} // Back"),
        format!("{} // back", READ.to_uppercase()),
    ] {
        let mut base = baseline();
        let entry = Reviewed { state: State::Faulty, why: vec!["rules: a fault".into()], ..Default::default() };
        base.cards.insert(other.clone(), entry);
        let said = |b: &Baseline| check(fixture(), b, &all).iter().any(|l| l.contains(&other));
        assert!(said(&base), "{other}: named nowhere");
        let next = regenerate(fixture(), &base, &all);
        assert_eq!(next.cards[&other].why, ["rules: a fault"], "{other}: a written baseline keeps it");
        assert!(said(&next), "{other}: and it is still named");
    }
}

// ================================================================== the printed commands
/// a copy of the project whose baseline can be written; its folder goes with it
struct Copy {
    dir: PathBuf,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Copy {
    fn new(base: &Baseline) -> Copy {
        let dir = Command::new("mktemp").args(["-d", "/tmp/unread-adv4.XXXXXXXX"]).output().unwrap();
        let dir = PathBuf::from(String::from_utf8(dir.stdout).unwrap().trim());
        let root = project().root.canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("code/rust/crates/cardgen/tests/fixtures")).unwrap();
        for at in ["data", "rust/crates/sim-core"] {
            std::os::unix::fs::symlink(root.join(at), dir.join("code").join(at)).unwrap();
        }
        std::os::unix::fs::symlink(root.join("../decklists"), dir.join("decklists")).unwrap();
        let c = Copy { dir };
        std::fs::write(c.file(), base.render()).unwrap();
        c
    }

    fn file(&self) -> PathBuf {
        self.dir.join("code/rust/crates/cardgen/tests/fixtures/unread_known.json")
    }

    fn reasons(&self, name: &str) -> Vec<String> {
        let base = Baseline::parse(&std::fs::read_to_string(self.file()).unwrap()).unwrap();
        base.cards.get(name).map_or(vec![], |r| r.why.clone())
    }

    /// what the command prints, run as pasted into this shell
    fn paste(&self, shell: &str, command: &str) -> (bool, String) {
        let rest = command.strip_prefix("cardgen ").unwrap();
        let bin = env!("CARGO_BIN_EXE_cardgen");
        let line = format!("'{bin}' --root '{}' {rest}", self.dir.join("code").display());
        let o = Command::new(shell).args(["-c", &line]).output().unwrap();
        (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }
}

fn shells() -> Vec<&'static str> {
    ["sh", "bash", "zsh"].into_iter().filter(|s| Command::new(s).args(["-c", ":"]).output().is_ok()).collect()
}

#[test]
fn a_pasted_command_takes_an_odd_reason_in_every_shell() {
    let long = format!("rules: {}", "a long reason, with \"quotes\" and it's $HOME; ".repeat(400));
    let odd = [
        "rules: two  spaces, a tab\tand a space at the end ",
        "rules: #hash ~ * ? [a] {b,c} (d) <e> | f & g ; =ls %1 ^x^y",
        "ai: !! and !x and \"quoted\" it's",
        "--json is not read",
        long.as_str(),
    ];
    for shell in shells() {
        let mut why = odd.to_vec();
        why.push("rules: the last one");
        let copy = Copy::new(&with_reasons(CHEF, &why));
        let (ok, said) = copy.paste(shell, &format!("cardgen audit --unread --mark \"{CHEF}\" unread"));
        assert!(!ok);
        let commands: Vec<&str> = said
            .lines()
            .map(|l| l.trim_start())
            .filter(|l| l.starts_with("cardgen") && l.contains("--repaired"))
            .collect();
        assert_eq!(commands.len(), why.len(), "{shell}: {said}");
        for (c, w) in commands.iter().zip(odd) {
            let (ok, out) = copy.paste(shell, c);
            assert!(ok, "{shell}: {w:?}: {out}");
            assert!(!copy.reasons(CHEF).iter().any(|r| r == w), "{shell}: {w:?} is still there");
        }
        assert_eq!(copy.reasons(CHEF), ["rules: the last one"], "{shell}");
    }
}

#[test]
fn a_reason_with_a_newline_can_be_taken_away_by_its_command() {
    let two = "rules: the first line\nand the second";
    for shell in shells() {
        let copy = Copy::new(&with_reasons(CHEF, &[two, "rules: another"]));
        assert_eq!(copy.reasons(CHEF)[0], two, "written and read back");
        let (_, said) = copy.paste(shell, &format!("cardgen audit --unread --mark \"{CHEF}\" unread"));
        let at = said.find("cardgen audit --unread --mark \"Dockside Chef\" --repaired").unwrap();
        // the command as printed: up to the next reason
        let command = said[at..].split("\n    - ").next().unwrap();
        let (ok, out) = copy.paste(shell, command);
        assert!(ok, "{shell}: {command:?}: {out}");
        assert_eq!(copy.reasons(CHEF), ["rules: another"], "{shell}");
    }
}
