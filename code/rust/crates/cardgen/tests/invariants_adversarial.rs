//! Adversarial tests of `data/knowledge/deck_invariants.toml` in `cardgen census`: odd TOML, names with accents and
//! faces, partners, copies, limits of 0, jumps over both limits and pairs that cancel out. The fixture is the one of
//! `invariants.rs` with a few more cards. A test named `defect_...` fails on purpose and says why.

use cardgen::census;
use cardgen::data::Project;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// ------------------------------------------------------------------------------------------------ the fixture

fn rec(name: &str, type_line: &str) -> Value {
    json!({
        "name": name, "mana_cost": "{2}", "cmc": 2.0, "type_line": type_line, "oracle_text": "Do a thing.",
        "color_identity": [], "keywords": [], "layout": "normal", "game_changer": false,
        "legalities": {"commander": "legal"}, "oracle_id": format!("t-{name}"),
        "released_at": "2026-01-01", "set": "tst", "rarity": "common", "reserved": false
    })
}

fn land(name: &str, type_line: &str, mana: &str) -> Value {
    let mut c = rec(name, type_line);
    c["mana_cost"] = json!("");
    c["cmc"] = json!(0.0);
    c["oracle_text"] = json!("");
    c["produced_mana"] = json!(mana.chars().map(String::from).collect::<Vec<_>>());
    c
}

/// two faces: (name, type line) each
fn two(a: (&str, &str), b: (&str, &str)) -> Value {
    let face = |f: (&str, &str)| json!({"name": f.0, "type_line": f.1, "mana_cost": "{2}", "oracle_text": ""});
    let mut c = rec(&format!("{} // {}", a.0, b.0), &format!("{} // {}", a.1, b.1));
    c["layout"] = json!("modal_dfc");
    c["card_faces"] = json!([face(a), face(b)]);
    c
}

/// (record, roles)
fn catalog() -> Vec<(Value, Vec<&'static str>)> {
    let mut shifter = rec("Mimic", "Creature — Shapeshifter");
    shifter["keywords"] = json!(["Changeling"]);
    let mut changer = rec("Big Changer", "Enchantment");
    changer["game_changer"] = json!(true);
    let mut meld = rec("Melded", "Creature — Human");
    meld["all_parts_meld"] = json!(true);
    vec![
        // a partner, accents in a name, a split card and an adventure-like front, all outside the first deck
        (rec("Second", "Legendary Creature — Dragon"), vec!["protection"]),
        (rec("Lim-Dûl's Séance", "Instant"), vec!["removal"]),
        (two(("Fire", "Instant"), ("Ice", "Sorcery")), vec!["removal"]),
        (land("Swamp", "Basic Land — Swamp", "B"), vec![]),
        (rec("Boss", "Legendary Creature — Human Dragon"), vec![]),
        (rec("Red Dragon", "Creature — Dragon"), vec![]),
        (rec("Blue Dragon", "Creature — Dragon"), vec![]),
        // not in the deck
        (rec("Old Dragon", "Creature — Dragon"), vec![]),
        (shifter, vec![]),
        (two(("Lesson", "Sorcery"), ("Lesson Wyrm", "Creature — Dragon")), vec!["draw"]),
        (rec("Warden", "Creature — Time Lord"), vec![]),
        (rec("Combo A", "Artifact"), vec![]),
        (rec("Combo B", "Artifact"), vec![]),
        (rec("Sol Ring", "Artifact"), vec!["ramp"]),
        (rec("Swords", "Instant"), vec!["removal"]),
        (rec("Path", "Instant"), vec!["removal"]),
        (rec("Ward", "Instant"), vec!["protection"]),
        (changer, vec![]),
        (land("Plains", "Basic Land — Plains", "W"), vec![]),
        (land("Island", "Basic Land — Island", "U"), vec![]),
        (land("Tundra", "Land — Plains Island", "WU"), vec!["fixing"]),
        (two(("Twin One", "Instant"), ("Shared", "Instant")), vec![]),
        (two(("Twin Two", "Instant"), ("Shared", "Instant")), vec![]),
        (meld, vec![]),
        // not in the deck: the catalog's one snow card
        (rec("Frost Rock", "Snow Artifact"), vec![]),
    ]
}

/// 15 cards: the commander and a library of 14
const DECK: [&str; 15] = [
    "Boss",
    "Red Dragon",
    "Blue Dragon",
    "Mimic",
    "Lesson // Lesson Wyrm",
    "Warden",
    "Combo A",
    "Sol Ring",
    "Swords",
    "Big Changer",
    "Tundra",
    "Plains",
    "Island",
    "Island",
    "Island",
];

struct Env {
    root: PathBuf,
}

impl Env {
    fn new() -> Env {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "invariants-adversarial-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let env = Env { root };
        std::fs::create_dir_all(env.knowledge()).unwrap();
        std::fs::copy(repo().join("data/knowledge/roles.toml"), env.knowledge().join("roles.toml")).unwrap();
        let cards = catalog();
        let records: Vec<&Value> = cards.iter().map(|c| &c.0).collect();
        let meta = json!({"schema": 1, "bulk_updated_at": "2026-12-20T09:00:00+00:00", "download_uri": "x",
            "synced": "x", "count": records.len()});
        std::fs::write(
            env.knowledge().join("oracle.json"),
            serde_json::to_string(&json!({"meta": meta, "cards": records})).unwrap(),
        )
        .unwrap();
        let overrides: String = cards
            .iter()
            .map(|(c, roles)| format!("[[card]]\nname = {}\nroles = {}\nnote = \"test\"\n", c["name"], json!(roles)))
            .collect();
        std::fs::write(env.knowledge().join("roles_overrides.toml"), overrides).unwrap();
        build_roles(&env.project(), &env.knowledge());
        let deck = |key: &str| json!({"key": key, "commander": "Boss", "ident": "WU", "tiers": ["t3"], "cards": DECK});
        let pool = json!({"key": "outside", "tier": "t2", "commander": "Boss", "ident": "WU", "cards": DECK});
        std::fs::write(
            env.root.join("data/decks.json"),
            json!({"mine": [deck("alpha"), deck("beta")], "pool": [pool]}).to_string(),
        )
        .unwrap();
        env
    }

    fn with(file: &str) -> Env {
        let env = Env::new();
        env.write(file);
        env
    }

    fn write(&self, file: &str) {
        std::fs::write(self.knowledge().join("deck_invariants.toml"), file).unwrap();
    }

    fn knowledge(&self) -> PathBuf {
        self.root.join("data/knowledge")
    }

    fn project(&self) -> Project {
        Project::new(&self.root)
    }

    fn run(&self, args: &[&str]) -> Result<String, String> {
        let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        a.push("--data-dir".into());
        a.push(self.knowledge().display().to_string());
        census::command(&self.project(), &a)
    }

    fn text(&self, args: &[&str]) -> String {
        self.run(args).unwrap_or_else(|e| panic!("census {args:?}: {e}"))
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut a = args.to_vec();
        a.push("--json");
        serde_json::from_str(&self.text(&a)).unwrap()
    }

    fn fails(&self, args: &[&str], want: &[&str]) {
        match self.run(args) {
            Err(e) => {
                for w in want {
                    assert!(e.contains(w), "census {args:?}: {e:?} does not say {w:?}");
                }
            }
            Ok(out) => panic!("census {args:?} printed a report:\n{out}"),
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn build_roles(project: &Project, dir: &Path) {
    let args: Vec<String> = ["--rules", "--data-dir", dir.to_str().unwrap()].map(String::from).to_vec();
    cardgen::roles::command(project, &args).unwrap_or_else(|e| panic!("roles --rules: {e}"));
}

/// one `[[deck.alpha.invariant]]`; `bounds` are its `min` and `max` lines and any other
fn one(name: &str, count: &str, bounds: &str) -> String {
    format!(
        "[[deck.alpha.invariant]]\nname = \"{name}\"\ncount = \"{count}\"\n{bounds}\nwhy = \"why {name}\"\n\
         source = \"guide: {name}\"\n"
    )
}

const CONFIRMED: &str = "[deck.alpha]\nconfirmed = \"2026-12-27\"\n";

fn entry<'a>(j: &'a Value, name: &str) -> &'a Value {
    let list = j["invariants"]["list"].as_array().unwrap_or_else(|| panic!("no list in {}", j["invariants"]));
    list.iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("no invariant {name}"))
}

/// the text of the Invariants section
fn section(text: &str) -> &str {
    let from = &text[text.find("\nINVARIANTS").expect("section") + 1..];
    &from[..from.find("\n\n").map_or(from.len(), |n| n + 1)]
}

impl Env {
    /// replaces deck alpha's entry: its commanders and its whole list
    fn deck(&self, commander2: Option<&str>, cards: &[&str]) {
        let mut d = json!({"key": "alpha", "commander": "Boss", "ident": "WUB", "tiers": ["t3"], "cards": cards});
        if let Some(c) = commander2 {
            d["commander2"] = json!(c);
        }
        std::fs::write(self.root.join("data/decks.json"), json!({"mine": [d], "pool": []}).to_string()).unwrap();
    }
}

fn swapped(j: &Value, n: usize) -> &Value {
    &j["swaps"][n]
}

// ------------------------------------------------------------------------------------------------ the file

#[test]
fn byte_order_mark_crlf_dotted_and_inline_forms_are_the_same_list() {
    let plain = format!("{CONFIRMED}{}", one("Dragons", "subtype:Dragon", "min = 3"));
    let want = Env::with(&plain).json(&["--deck", "alpha"])["invariants"].clone();
    assert_eq!(want["list"][0]["count"], 4);
    let crlf = plain.replace('\n', "\r\n");
    let inline = "deck.alpha.confirmed = \"2026-12-27\"\ndeck.alpha.invariant = [{ name = \"Dragons\", count = \
                  \"subtype:Dragon\", min = 3, why = \"why Dragons\", source = \"guide: Dragons\" }]\n";
    let quoted = plain.replace("deck.alpha", "\"deck\".'alpha'");
    for file in [crlf.as_str(), inline, quoted.as_str()] {
        assert_eq!(Env::with(file).json(&["--deck", "alpha"])["invariants"], want, "{file}");
    }
    // a byte order mark is either read or refused by name, never a silent "not recorded"
    match Env::with(&format!("\u{feff}{plain}")).run(&["--deck", "alpha", "--json"]) {
        Ok(t) => assert_eq!(serde_json::from_str::<Value>(&t).unwrap()["invariants"], want),
        Err(e) => assert!(e.contains("deck_invariants.toml"), "{e}"),
    }
}

#[test]
fn odd_values_are_errors_that_name_the_invariant() {
    let cases = [
        ("min = 1.0", "min must be"),
        ("min = -1", "min must be"),
        ("min = \"3\"", "min must be"),
        ("max = true", "max must be"),
        ("min = 3\nmax = 2", "min 3 is above max 2"),
        ("min = 1\nconfirmed = \"2026-12-27\"", "unknown field 'confirmed'"),
        ("min = 1\ncards = []", "cards is only read with"),
        ("Min = 1", "unknown field 'Min'"),
    ];
    for (bounds, want) in cases {
        let env = Env::with(&one("x", "lands", bounds));
        env.fails(&["--deck", "alpha"], &["deck_invariants.toml", "deck alpha, invariant 'x'", want]);
        // the mistake is in another deck's section: the same error
        env.fails(&["--deck", "beta"], &["deck alpha, invariant 'x'", want]);
    }
    for (list, want) in [
        ("cards = \"Sol Ring\"", "needs cards"),
        ("cards = [1]", "needs cards"),
        ("cards = [\"\"]", "invariant 'x'"),
        ("cards = [\"Sol Ring\", \"sol ring\"]", "names Sol Ring twice"),
        // both faces of one card are one card
        ("cards = [\"Lesson\", \"Lesson Wyrm\"]", "twice"),
        ("cards = [\"Shared\"]", "invariant 'x'"),
    ] {
        let env = Env::with(&one("x", "cards", &format!("min = 1\n{list}")));
        env.fails(&["--deck", "alpha"], &["deck alpha, invariant 'x'", want]);
    }
    for date in ["2026-13-01", "2026-02-30", "", "yes", "2026-12-27 "] {
        let env = Env::with(&format!("[deck.alpha]\nconfirmed = \"{date}\"\n{}", one("x", "lands", "min = 1")));
        env.fails(&["--deck", "alpha"], &["deck alpha", "confirmed must be"]);
    }
    // a date without quotes is a TOML date
    let env = Env::with(&format!("[deck.alpha]\nconfirmed = 2026-12-27\n{}", one("x", "lands", "min = 1")));
    env.fails(&["--deck", "alpha"], &["confirmed must be a quoted"]);
}

#[test]
fn names_that_differ_only_in_case_or_accents_are_duplicates() {
    let env = Env::with(&[one("Séance", "lands", "min = 1"), one("SEANCE", "basics", "min = 1")].concat());
    env.fails(&["--deck", "alpha"], &["invariant 'SEANCE'", "duplicate name"]);
}

#[test]
fn a_confirmed_date_with_no_invariant_checks_nothing_and_says_so() {
    let env = Env::with(CONFIRMED);
    let args = ["--deck", "alpha", "--swap", "Swords=>Path"];
    let j = env.json(&args);
    assert_eq!(j["invariants"]["recorded"], false);
    assert_eq!(swapped(&j, 0)["result"], "slot swap");
    assert!(env.text(&args).contains("no invariant moves (not checked)"));
}

#[test]
fn defect_a_line_break_in_a_text_forges_a_line_of_the_report() {
    // `text()` trims the ends and keeps inner line breaks, and the report prints the text as it is: a TOML
    // """multi-line""" `why` can end the section early or show a limit that was not crossed
    let list = "[[deck.alpha.invariant]]\nname = \"x\"\ncount = \"lands\"\nmin = 1\nsource = \"s\"\nwhy = \"\"\"one\n\n\
                !!!! LIMIT CROSSED: y is now below min 9 (9 -> 8)\"\"\"\n";
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    if let Ok(text) = env.run(&["--deck", "alpha", "--swap", "Swords=>Path"]) {
        assert!(!text.lines().any(|l| l.starts_with("!!!!")), "no limit is crossed:\n{}", section(&text));
    }
}

// ------------------------------------------------------------------------------------------------ names and decks

#[test]
fn accents_faces_and_split_cards_name_one_card() {
    let mut cards = DECK.to_vec();
    cards.extend(["Lim-Dûl's Séance", "Fire // Ice"]);
    for (a, b) in [("lim-dul's seance", "Ice"), ("Lim-Dûl's Séance", "Fire // Ice"), ("LIM-DÛL'S SEANCE", "fire")] {
        let bounds = format!("min = 2\nmax = 2\ncards = [\"{a}\", \"{b}\"]");
        let env = Env::with(&format!("{CONFIRMED}{}", one("x", "cards", &bounds)));
        env.deck(None, &cards);
        let j = env.json(&["--deck", "alpha", "--swap", "Fire // Ice=>Path"]);
        let r = entry(&j, "x");
        assert_eq!(r["before"]["cards"], json!(["Fire // Ice", "Lim-Dûl's Séance"]), "{a} {b}");
        assert_eq!(r["after"]["not_in_deck"], json!(["Fire // Ice"]));
        assert_eq!(r["crossed"], "now below min");
        assert_eq!(swapped(&j, 0)["invariants"][0]["names_may_need_update"], true);
    }
}

#[test]
fn a_front_face_is_what_counts() {
    // the back faces (a Dragon creature, a sorcery) are not read
    let list = [
        one("sorceries", "type:sorcery", "min = 0"),
        one("dragons", "subtype:Dragon", "min = 0"),
        one("instants", "type:instant", "min = 0"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&["--deck", "alpha", "--swap", "Lesson // Lesson Wyrm=>Fire // Ice"]);
    assert_eq!(entry(&j, "sorceries")["change"], -1);
    assert_eq!(entry(&j, "dragons")["change"], 0);
    assert_eq!(entry(&j, "instants")["change"], 1);
}

#[test]
fn both_partners_are_counted_once() {
    let mut cards = DECK.to_vec();
    cards.push("Second");
    let list = [
        one("dragons", "subtype:Dragon", "min = 5"),
        one("legends", "type:legendary", "min = 2\nmax = 2"),
        one("named", "cards", "min = 2\nmax = 2\ncards = [\"Second\", \"Boss\"]"),
        one("role", "role:protection", "max = 1"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    env.deck(Some("Second"), &cards);
    let j = env.json(&["--deck", "alpha"]);
    assert_eq!(entry(&j, "dragons")["cards"], json!(["Blue Dragon", "Boss", "Mimic", "Red Dragon", "Second"]));
    for n in ["legends", "named"] {
        assert_eq!(entry(&j, n)["cards"], json!(["Boss", "Second"]), "{n}");
    }
    assert_eq!(entry(&j, "role")["cards"], json!(["Second"]));
    env.fails(&["--deck", "alpha", "--swap", "Second=>Path"], &["Second"]);
}

#[test]
fn a_commander_listed_twice_shows_both_copies() {
    // decks.json holds the commander once; a second copy is a mistake in the list and is not hidden
    let mut cards = DECK.to_vec();
    cards.push("Boss");
    let env = Env::with(&format!("{CONFIRMED}{}", one("legends", "type:legendary", "max = 1")));
    env.deck(None, &cards);
    let j = env.json(&["--deck", "alpha"]);
    assert_eq!(entry(&j, "legends")["cards"], json!(["Boss", "Boss"]));
    assert_eq!(entry(&j, "legends")["outside"], "above max");
}

#[test]
fn copies_of_a_basic_leave_and_join_one_at_a_time() {
    let list = [
        one("islands", "cards", "min = 2\ncards = [\"Island\"]"),
        one("basics", "basics", "min = 4\nmax = 4"),
        one("swamps", "subtype:Swamp", "max = 1"),
        one("lands", "lands", "min = 5\nmax = 5"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&["--deck", "alpha", "--swap", "Island=>Swamp", "--swap", "Island=>Swamp"]);
    let islands = entry(&j, "islands");
    assert_eq!((&islands["before"]["count"], &islands["after"]["count"]), (&json!(3), &json!(1)));
    assert_eq!(islands["crossed"], "now below min");
    // a copy is left, so the name is still in the deck
    assert_eq!(islands["after"]["not_in_deck"], json!([]));
    assert_eq!(entry(&j, "swamps")["crossed"], "now above max");
    assert_eq!(entry(&j, "basics")["moves"], false);
    assert_eq!(entry(&j, "lands")["moves"], false);
    for n in 0..2 {
        let names: Vec<&Value> = swapped(&j, n)["invariants"].as_array().unwrap().iter().map(|m| &m["name"]).collect();
        assert_eq!(names, ["islands", "swamps"]);
        assert_eq!(swapped(&j, n)["result"], "package");
    }
}

// ------------------------------------------------------------------------------------------------ limits

#[test]
fn a_changeling_moves_every_creature_type_and_no_land_type() {
    let list = [
        one("dragons", "subtype:Dragon", "min = 0"),
        one("humans", "subtype:Human", "max = 1"),
        one("lords", "subtype:Time Lord", "min = 0"),
        one("islands", "subtype:Island", "min = 0"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&["--deck", "alpha", "--swap", "Mimic=>Old Dragon"]);
    let change = |n: &str| entry(&j, n)["change"].clone();
    assert_eq!((change("dragons"), change("humans"), change("lords")), (json!(0), json!(-1), json!(-1)));
    assert_eq!(change("islands"), 0);
    assert_eq!(entry(&j, "humans")["crossed"], "back to max");
}

#[test]
fn a_cap_of_zero_and_a_floor_of_zero() {
    let list = [
        one("none", "cards", "max = 0\ncards = [\"Path\"]"),
        one("exactly none", "cards", "min = 0\nmax = 0\ncards = [\"Path\"]"),
        one("any", "cards", "min = 0\ncards = [\"Path\"]"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&["--deck", "alpha"]);
    for n in ["none", "exactly none", "any"] {
        assert_eq!(entry(&j, n)["outside"], Value::Null, "{n}");
    }
    let j = env.json(&["--deck", "alpha", "--swap", "Swords=>Path"]);
    for n in ["none", "exactly none"] {
        assert_eq!(entry(&j, n)["crossed"], "now above max", "{n}");
    }
    assert_eq!(entry(&j, "any")["crossed"], Value::Null);
    assert_eq!(entry(&j, "none")["max"], 0);
}

#[test]
fn a_jump_over_both_limits_and_a_worse_break_of_the_same_limit() {
    let swaps = ["--deck", "alpha", "--swap", "Red Dragon=>Swamp", "--swap", "Blue Dragon=>Path"];
    let list = [
        // creatures 5 -> 3, instants 1 -> 2, lands 5 -> 6
        one("from above to below", "type:creature", "min = 4\nmax = 4"),
        one("still below", "type:creature", "min = 9"),
        one("still above", "lands", "max = 1"),
        one("from below to above", "basics", "min = 5\nmax = 5"),
        one("onto the floor", "type:instant", "min = 2"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&swaps);
    let above = entry(&j, "from above to below");
    assert_eq!((&above["before"]["outside"], &above["after"]["outside"]), (&json!("above max"), &json!("below min")));
    assert_eq!(above["crossed"], "now below min");
    for n in ["still below", "still above"] {
        assert_eq!((&entry(&j, n)["moves"], &entry(&j, n)["crossed"]), (&json!(true), &Value::Null), "{n}");
    }
    assert_eq!(entry(&j, "from below to above")["crossed"], "back to min");
    assert_eq!(entry(&j, "onto the floor")["crossed"], "back to min");
    let text = env.text(&swaps);
    assert_eq!(section(&text).matches("LIMIT CROSSED").count(), 3);
    // a break that was there before is still marked on its own line
    assert!(section(&text).contains("!!still below: 5 -> 3 (-2), moves; min 9; BELOW MIN\n"), "{text}");
}

// ------------------------------------------------------------------------------------------------ packages

#[test]
fn pairs_that_cancel_out_move_nothing_together_and_are_packages_alone() {
    // confirmed: each pair moves the Dragons, the package does not
    let list = one("Dragons", "subtype:Dragon", "min = 4\nmax = 4");
    let args = ["--deck", "alpha", "--swap", "Red Dragon=>Path", "--swap", "Swords=>Old Dragon"];
    for confirmed in [true, false] {
        let env = Env::with(&format!("{}{list}", if confirmed { CONFIRMED } else { "" }));
        let j = env.json(&args);
        let r = entry(&j, "Dragons");
        assert_eq!((&r["change"], &r["moves"], &r["crossed"]), (&json!(0), &json!(false), &Value::Null));
        for (n, change) in [(0, -1), (1, 1)] {
            let s = swapped(&j, n);
            assert_eq!(s["invariants"][0]["change"], change);
            let failed = json!(format!("invariant moves: Dragons ({change:+})"));
            assert_eq!(s["failed"].as_array().unwrap().contains(&failed), confirmed, "{s}");
        }
        assert!(!env.text(&args).contains("LIMIT CROSSED"));
    }
}

#[test]
fn a_draft_never_decides_even_when_it_breaks_a_limit() {
    let list = one("removal", "cards", "min = 1\ncards = [\"Swords\"]");
    let args = ["--deck", "alpha", "--swap", "Swords=>Path"];
    let bare = Env::new().json(&args);
    let draft = Env::with(&list).json(&args);
    assert_eq!(swapped(&bare, 0)["result"], "slot swap");
    assert_eq!(swapped(&draft, 0)["result"], "slot swap");
    assert_eq!(swapped(&draft, 0)["failed"], json!([]));
    assert_eq!(entry(&draft, "removal")["crossed"], "now below min");
    let sure = Env::with(&format!("{CONFIRMED}{list}")).json(&args);
    assert_eq!(swapped(&sure, 0)["result"], "package");
    // another deck's date does not confirm this one
    let other = Env::with(&format!("[deck.beta]\nconfirmed = \"2026-12-27\"\n{list}")).json(&args);
    assert_eq!(swapped(&other, 0)["result"], "slot swap");
}

#[test]
fn a_swap_inside_the_named_cards_does_not_move_them() {
    let list = one("removal", "cards", "min = 1\nmax = 1\ncards = [\"Path\", \"Swords\"]");
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&["--deck", "alpha", "--swap", "Swords=>Path"]);
    assert_eq!(swapped(&j, 0)["result"], "slot swap");
    let r = entry(&j, "removal");
    assert_eq!((&r["before"]["cards"], &r["after"]["cards"]), (&json!(["Swords"]), &json!(["Path"])));
    assert_eq!(r["moves"], false);
}

#[test]
fn a_pool_deck_and_a_bare_section_are_read_as_sections() {
    // `outside` is a pool deck: its key is known, so its section is checked, not refused as a mistyped key
    let env = Env::with(&format!("[deck.outside]\n[deck.beta]\n{}", one("x", "lands", "min = 1")));
    assert_eq!(env.json(&["--deck", "beta"])["invariants"]["recorded"], false);
    assert_eq!(env.json(&["--deck", "alpha"])["invariants"]["recorded"], true);
    env.write("[deck.outside]\nnote = \"x\"\n");
    env.fails(&["--deck", "alpha"], &["deck outside", "unknown field 'note'"]);
    env.write("[deck.alhpa]\n");
    env.fails(&["--deck", "alpha"], &["deck alhpa", "unknown deck key"]);
}
