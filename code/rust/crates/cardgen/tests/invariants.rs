//! `cardgen census` and `data/knowledge/deck_invariants.toml`: the counts a deck's plan relies on. A hand-built catalog
//! with pinned roles, and a deck list and an invariants file written per test. The last test reads the repository's
//! tracked file with the real catalog and is `#[ignore]`d. Nothing uses the network.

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
            "invariants-test-{}-{}",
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

// ------------------------------------------------------------------------------------------------ counting

#[test]
fn every_count_form() {
    // (count, extra lines, counted cards)
    let cases: [(&str, &str, &[&str]); 13] = [
        ("subtype:Dragon", "", &["Blue Dragon", "Boss", "Mimic", "Red Dragon"]),
        ("subtype:time lord", "", &["Mimic", "Warden"]),
        ("type:creature", "", &["Blue Dragon", "Boss", "Mimic", "Red Dragon", "Warden"]),
        ("type:legendary", "", &["Boss"]),
        ("role:removal", "", &["Swords"]),
        ("family:mana", "", &["Sol Ring", "Tundra"]),
        ("family:protection", "", &[]),
        ("lands", "", &["Island", "Island", "Island", "Plains", "Tundra"]),
        ("basics", "", &["Island", "Island", "Island", "Plains"]),
        ("nonbasic-lands", "", &["Tundra"]),
        ("game-changers", "", &["Big Changer"]),
        ("cards", "cards = [\"Combo A\", \"Combo B\"]", &["Combo A"]),
        // every copy of a named card; a face name stands for the card
        ("cards", "cards = [\"island\", \"Lesson Wyrm\"]", &["Island", "Island", "Island", "Lesson // Lesson Wyrm"]),
    ];
    for (count, extra, cards) in cases {
        let env = Env::with(&format!("{CONFIRMED}{}", one("x", count, &format!("min = 0\n{extra}"))));
        let j = env.json(&["--deck", "alpha"]);
        let r = entry(&j, "x");
        // `Time Lord` is a creature type, so the changeling has it too
        assert_eq!(r["cards"], json!(cards), "{count} {extra}: {r}");
        assert_eq!(r["count"], cards.len(), "{count}");
        assert_eq!(r["counted"], count);
        assert_eq!(r["outside"], Value::Null);
        assert!(r.get("before").is_none() && r.get("moves").is_none(), "{r}");
    }
}

#[test]
fn type_reads_any_word_before_the_dash_of_the_front_face() {
    // (word, counted cards): supertypes too; `sorcery` is the front of Lesson, its creature back face is not read
    let cases: [(&str, &[&str]); 5] = [
        ("Legendary", &["Boss"]),
        ("basic", &["Island", "Island", "Island", "Plains"]),
        // a word of the catalog that no card of the deck has
        ("snow", &[]),
        ("sorcery", &["Lesson // Lesson Wyrm"]),
        ("artifact", &["Combo A", "Sol Ring"]),
    ];
    for (word, cards) in cases {
        let env = Env::with(&format!("{CONFIRMED}{}", one("x", &format!("type:{word}"), "min = 0")));
        assert_eq!(entry(&env.json(&["--deck", "alpha"]), "x")["cards"], json!(cards), "{word}");
    }
    // a subtype, and a word no card has: neither is before a dash
    for word in ["dragon", "kindred", "legend", ""] {
        let env = Env::with(&format!("{CONFIRMED}{}", one("x", &format!("type:{word}"), "min = 0")));
        env.fails(&["--deck", "alpha"], &["deck alpha, invariant 'x': unknown count form 'type:"]);
    }
}

#[test]
fn a_confirmed_list_and_a_draft_say_so_and_give_why_and_source() {
    let list = [
        one("Dragons", "subtype:Dragon", "min = 6"),
        one("Combo", "cards", "min = 2\nmax = 2\ncards = [\"Combo A\", \"Combo B\"]"),
        one("Lands", "lands", "max = 4"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let j = env.json(&["--deck", "alpha"]);
    assert_eq!(j["invariants"]["recorded"], true);
    assert_eq!(j["invariants"]["confirmed"], "2026-12-27");
    assert_eq!(j["invariants"]["status"], "confirmed 2026-12-27");
    let dragons = entry(&j, "Dragons");
    assert_eq!((&dragons["min"], &dragons["max"]), (&json!(6), &Value::Null));
    assert_eq!((&dragons["why"], &dragons["source"]), (&json!("why Dragons"), &json!("guide: Dragons")));
    assert_eq!(dragons["outside"], "below min");
    assert_eq!(entry(&j, "Combo")["not_in_deck"], json!(["Combo B"]));
    assert_eq!(entry(&j, "Lands")["outside"], "above max");
    let text = env.text(&["--deck", "alpha"]);
    assert_eq!(
        section(&text),
        "INVARIANTS (data/knowledge/deck_invariants.toml; commanders included, every copy counted)\n  \
         confirmed 2026-12-27\n\
         !!Dragons: 4; min 6; BELOW MIN\n      counted: subtype:Dragon\n      why: why Dragons\n      \
         source: guide: Dragons\n      cards: Blue Dragon; Boss; Mimic; Red Dragon\n\
         !!Combo: 1; min 2, max 2; BELOW MIN\n      counted: cards\n      why: why Combo\n      source: guide: Combo\n      \
         cards: Combo A\n      not in the deck: Combo B\n\
         !!Lands: 5; max 4; ABOVE MAX\n      counted: lands\n      why: why Lands\n      source: guide: Lands\n      \
         cards: Island x3; Plains; Tundra\n"
    );
    env.write(&format!("[deck.alpha]\n{}", one("Dragons", "subtype:Dragon", "min = 1")));
    let j = env.json(&["--deck", "alpha"]);
    assert_eq!(j["invariants"]["confirmed"], Value::Null);
    assert_eq!(j["invariants"]["status"], "draft, not confirmed by JD");
    let text = env.text(&["--deck", "alpha"]);
    assert!(text.contains("  draft, not confirmed by JD\n  Dragons: 4; min 1\n"), "{text}");
}

#[test]
fn the_text_has_what_the_json_has() {
    let list = [
        one("Dragons", "subtype:Dragon", "min = 4"),
        one("Basics", "basics", "min = 1\nmax = 9"),
        one("Combo", "cards", "min = 1\ncards = [\"Combo A\", \"Combo B\"]"),
    ]
    .concat();
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let args = ["--deck", "alpha", "--swap", "Island=>Old Dragon", "--swap", "Combo A=>Combo B"];
    let (j, text) = (env.json(&args), env.text(&args));
    let s = section(&text);
    for r in j["invariants"]["list"].as_array().unwrap() {
        let (b, a) = (r["before"]["count"].as_i64().unwrap(), r["after"]["count"].as_i64().unwrap());
        assert_eq!(r["change"].as_i64().unwrap(), a - b);
        assert_eq!(r["moves"], a != b);
        let moves = if a == b { "" } else { ", moves" };
        let head = format!("{}: {b} -> {a} ({:+}){moves};", r["name"].as_str().unwrap(), a - b);
        assert!(s.contains(&head), "{head}:\n{s}");
        for field in ["why", "source", "counted"] {
            assert!(s.contains(&format!("{field}: {}", r[field].as_str().unwrap())), "{field}:\n{s}");
        }
        for side in ["before", "after"] {
            for c in r[side]["cards"].as_array().unwrap() {
                assert!(s.contains(c.as_str().unwrap()), "{side} {c}:\n{s}");
            }
        }
    }
    assert!(s.contains("not in the deck: Combo B\n      not in the deck after the package: Combo A\n"), "{s}");
    assert_eq!(text, env.text(&args), "deterministic");
    let json = [&args[..], &["--json"]].concat();
    assert_eq!(env.text(&json), env.text(&json), "deterministic");
}

#[test]
fn commanders_and_copies_of_basics_are_counted() {
    let list = [one("Humans", "subtype:Human", "min = 1"), one("Islands", "cards", "min = 3\ncards = [\"Island\"]")];
    let env = Env::with(&format!("{CONFIRMED}{}", list.concat()));
    let j = env.json(&["--deck", "alpha", "--swap", "Island=>Path", "--swap", "Island=>Ward"]);
    // the commander is in no library count, and it is in this one
    assert_eq!(entry(&j, "Humans")["before"]["cards"], json!(["Boss", "Mimic"]));
    let islands = entry(&j, "Islands");
    assert_eq!(islands["before"]["count"], 3);
    assert_eq!(islands["after"]["count"], 1);
    assert_eq!(islands["change"], -2);
    let text = env.text(&["--deck", "alpha", "--swap", "Island=>Path"]);
    assert!(text.contains("cards: Island x3\n        leaves: Island\n"), "{text}");
}

// ------------------------------------------------------------------------------------------------ flags

#[test]
fn a_count_that_moves_and_a_limit_that_is_crossed_are_two_flags() {
    let dragons = |bounds: &str| Env::with(&format!("{CONFIRMED}{}", one("Dragons", "subtype:Dragon", bounds)));
    let cut = "Red Dragon=>Path";
    let add = "Swords=>Old Dragon";
    // (limits, swap, change, crossed, the loud line)
    let cases: [(&str, &str, i64, Option<&str>, &str); 7] = [
        ("min = 2", cut, -1, None, ""),
        ("min = 4", cut, -1, Some("now below min"), "!!!! LIMIT CROSSED: Dragons is now below min 4 (4 -> 3)"),
        ("max = 4", add, 1, Some("now above max"), "!!!! LIMIT CROSSED: Dragons is now above max 4 (4 -> 5)"),
        ("min = 5", add, 1, Some("back to min"), "!!!! LIMIT CROSSED: Dragons is back to min 5 (4 -> 5)"),
        ("max = 3", cut, -1, Some("back to max"), "!!!! LIMIT CROSSED: Dragons is back to max 3 (4 -> 3)"),
        // already outside and further out: flagged as outside, nothing is crossed
        ("min = 9", cut, -1, None, ""),
        ("min = 4", "Swords=>Path", 0, None, ""),
    ];
    for (bounds, swap, change, crossed, loud) in cases {
        let env = dragons(bounds);
        let args = ["--deck", "alpha", "--swap", swap];
        let j = env.json(&args);
        let r = entry(&j, "Dragons");
        assert_eq!(r["change"], change, "{bounds} {swap}: {r}");
        assert_eq!(r["moves"], change != 0);
        assert_eq!(r["crossed"], json!(crossed), "{bounds} {swap}: {r}");
        let text = env.text(&args);
        let s = section(&text);
        assert_eq!(s.contains(", moves"), change != 0, "{bounds} {swap}:\n{s}");
        match crossed {
            Some(_) => assert!(s.contains(loud), "{bounds} {swap}:\n{s}"),
            None => assert!(!s.contains("CROSSED"), "{bounds} {swap}:\n{s}"),
        }
        let outside = r["after"]["outside"] != Value::Null;
        assert_eq!(s.contains("!!Dragons:"), outside, "{bounds} {swap}:\n{s}");
    }
}

// ------------------------------------------------------------------------------------------------ the slot rule

#[test]
fn a_confirmed_invariant_makes_a_pair_a_package() {
    let env = Env::with(&format!("{CONFIRMED}{}", one("Answers", "family:answer", "min = 1")));
    // Swords => Path keeps the count
    let args = ["--deck", "alpha", "--swap", "Swords=>Path", "--swap", "Red Dragon=>Old Dragon"];
    let j = env.json(&args);
    for s in j["swaps"].as_array().unwrap() {
        assert!(s.get("invariants").is_none(), "{s}");
    }
    assert_eq!(j["swaps"][0]["result"], "slot swap");
    assert!(j["slot_rule"].as_str().unwrap().ends_with("no confirmed invariant moves"), "{}", j["slot_rule"]);

    env.write(&format!("{CONFIRMED}{}", one("Dragons", "subtype:Dragon", "min = 1")));
    // nonland for nonland, same mana value, both without a role: only the invariant and the families decide
    let args = ["--deck", "alpha", "--swap", "Red Dragon=>Combo B"];
    let j = env.json(&args);
    let swap = &j["swaps"][0];
    assert_eq!(swap["result"], "package");
    let failed: Vec<&str> = swap["failed"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert!(failed.contains(&"invariant moves: Dragons (-1)"), "{swap}");
    assert_eq!(
        swap["invariants"],
        json!([{"name": "Dragons", "change": -1, "draft": false, "names_may_need_update": false}])
    );
    assert!(env.text(&args).contains("      fails: invariant moves: Dragons (-1)\n"));
}

#[test]
fn a_draft_invariant_is_shown_and_does_not_decide() {
    let env = Env::with(&format!("[deck.alpha]\n{}", one("Mana", "family:mana", "min = 2")));
    // land for land passes the rest of the rule, so only the invariant could make this pair a package
    let args = ["--deck", "alpha", "--swap", "Tundra=>Plains"];
    let j = env.json(&args);
    let swap = &j["swaps"][0];
    assert_eq!(swap["result"], "slot swap", "{swap}");
    assert_eq!(swap["failed"], json!([]));
    assert_eq!(
        swap["invariants"],
        json!([{"name": "Mana", "change": -1, "draft": true, "names_may_need_update": false}])
    );
    let text = env.text(&args);
    assert!(text.contains("      draft invariant, does not decide: Mana (-1)\n"), "{text}");
    assert!(text.contains("LIMIT CROSSED: Mana is now below min 2 (2 -> 1)"), "a draft's limits are flagged: {text}");
    assert!(text.contains("this list is a draft: shown, not deciding"), "{text}");
    env.write(&format!("{CONFIRMED}{}", one("Mana", "family:mana", "min = 2")));
    let j = env.json(&args);
    assert_eq!(j["swaps"][0]["result"], "package");
    assert_eq!(j["swaps"][0]["failed"], json!(["invariant moves: Mana (-1)"]));
}

#[test]
fn a_list_of_names_may_need_an_update() {
    let list = one("Combo", "cards", "min = 1\ncards = [\"Combo A\", \"Combo B\"]");
    let env = Env::with(&format!("{CONFIRMED}{list}"));
    let args = ["--deck", "alpha", "--swap", "Combo A=>Ward"];
    let j = env.json(&args);
    assert_eq!(j["swaps"][0]["invariants"][0]["names_may_need_update"], true);
    let text = env.text(&args);
    let note = "the list of names of Combo may need an update: Ward is not among them and may do the same job (not \
                judged)";
    assert!(text.contains(note), "{text}");
    // the other piece is among the names: the count stays and nothing is said
    let args = ["--deck", "alpha", "--swap", "Combo A=>Combo B"];
    assert!(env.json(&args)["swaps"][0].get("invariants").is_none());
    assert!(!env.text(&args).contains("may need an update"));
    // a named card that comes in needs no update
    let args = ["--deck", "alpha", "--swap", "Swords=>Combo B"];
    let j = env.json(&args);
    assert_eq!(j["swaps"][0]["invariants"][0]["change"], 1);
    assert!(!env.text(&args).contains("may need an update"));
}

#[test]
fn each_pair_is_judged_on_its_own() {
    let env = Env::with(&format!("{CONFIRMED}{}", one("Dragons", "subtype:Dragon", "min = 4")));
    let args = ["--deck", "alpha", "--swap", "Red Dragon=>Combo B", "--swap", "Swords=>Old Dragon"];
    let j = env.json(&args);
    let r = entry(&j, "Dragons");
    assert_eq!((&r["change"], &r["moves"], &r["crossed"]), (&json!(0), &json!(false), &Value::Null));
    assert_eq!(j["swaps"][0]["invariants"][0]["change"], -1);
    assert_eq!(j["swaps"][1]["invariants"][0]["change"], 1);
    assert_eq!(j["swaps"][0]["result"], "package");
    assert_eq!(j["swaps"][1]["result"], "package");
}

// ------------------------------------------------------------------------------------------------ no list

#[test]
fn a_deck_with_no_list_reads_the_guide_and_is_never_an_error() {
    let env = Env::new();
    let swap = ["--deck", "alpha", "--swap", "Swords=>Path"];
    let other = one("x", "lands", "min = 1").replace("deck.alpha", "deck.beta");
    let files: [Option<&str>; 5] =
        [None, Some(""), Some("# only a comment\n"), Some(&other), Some("[deck.alpha]\nconfirmed = \"2026-12-27\"\n")];
    for file in files {
        if let Some(f) = file {
            env.write(f);
        }
        for args in [&["--deck", "alpha"][..], &swap[..], &["--deck", "outside"][..]] {
            let j = env.json(args);
            assert_eq!(j["invariants"]["recorded"], false, "{file:?}");
            let note = j["invariants"]["note"].as_str().unwrap();
            assert!(note.starts_with("invariants are not recorded for this deck"), "{note}");
            assert!(note.contains("from the deck guide"), "{note}");
            assert_eq!(section(&env.text(args)), format!("INVARIANTS\n  {note}\n"));
        }
        let j = env.json(&swap);
        assert!(j["swaps"][0].get("invariants").is_none());
        assert!(j["slot_rule"].as_str().unwrap().ends_with("no invariant moves (not checked)"));
    }
}

// ------------------------------------------------------------------------------------------------ errors

#[test]
fn every_error_names_the_deck_and_the_invariant_and_prints_no_report() {
    let env = Env::new();
    let args = ["--deck", "alpha"];
    let check = |file: String, want: &[&str]| {
        env.write(&file);
        env.fails(&args, &[&["deck_invariants.toml"][..], want].concat());
    };
    let bad = |count: &str, bounds: &str, want: &str| {
        check(one("Bad", count, bounds), &["deck alpha, invariant 'Bad': ", want]);
    };
    check("[deck.alpha\n".into(), &["malformed TOML"]);
    check(format!("{CONFIRMED}{CONFIRMED}"), &["malformed TOML"]);
    check("version = 1\n".into(), &["unknown field 'version'"]);
    check("deck = 3\n".into(), &["deck must be a table"]);
    check("[deck.alpha]\nconfirm = \"2026-12-27\"\n".into(), &["deck alpha: unknown field 'confirm'"]);
    check("[deck]\nalpha = 1\n".into(), &["deck alpha: must be a table"]);
    check("[deck.alpha]\ninvariant = 1\n".into(), &["deck alpha: invariant must be"]);
    for date in ["\"2026-02-30\"", "\"soon\"", "2026-12-27", "1"] {
        check(format!("[deck.alpha]\nconfirmed = {date}\n"), &["deck alpha: confirmed must be"]);
    }
    check("[deck.scion]\n".into(), &["deck scion: unknown deck key"]);
    check("[deck.Alpha]\n".into(), &["deck Alpha: unknown deck key"]);
    bad("lands", "min = 1\nlimit = 2", "unknown field 'limit'");
    bad("lands", "", "no min and no max");
    bad("lands", "min = 3\nmax = 2", "min 3 is above max 2");
    bad("lands", "min = -1", "min must be a whole number");
    bad("lands", "max = 1.5", "max must be a whole number");
    bad("lands", "max = \"2\"", "max must be a whole number");
    for count in ["dragons", "lands:2", "subtype", "cards:x", "Lands"] {
        bad(count, "min = 1", &format!("unknown count form '{count}'"));
    }
    bad("subtype:Dragons", "min = 1", "no card of the catalog has the subtype 'dragons'");
    bad("subtype:", "min = 1", "subtype ''");
    bad("type:goblin", "min = 1", "unknown count form 'type:goblin'");
    bad("role:dragons", "min = 1", "unknown role 'dragons'");
    bad("family:tutor", "min = 1", "unknown role family 'tutor'");
    bad("family:dragons", "min = 1", "unknown role family 'dragons'");
    bad("cards", "min = 1", "needs cards");
    bad("cards", "min = 1\ncards = []", "needs cards");
    bad("cards", "min = 1\ncards = [1]", "needs cards");
    bad("cards", "min = 1\ncards = \"Sol Ring\"", "needs cards");
    bad("cards", "min = 1\ncards = [\"No Such Card\"]", "unknown card 'No Such Card'");
    bad("cards", "min = 1\ncards = [\"Shared\"]", "'Shared' is ambiguous");
    bad("cards", "min = 1\ncards = [\"Melded\"]", "meld result");
    bad("cards", "min = 1\ncards = [\"Lesson\", \"Lesson Wyrm\"]", "names Lesson // Lesson Wyrm twice");
    bad("lands", "min = 1\ncards = [\"Sol Ring\"]", "cards is only read");
    check(
        format!("{}{}", one("Twice", "lands", "min = 1"), one("twice", "basics", "min = 1")),
        &["deck alpha, invariant 'twice': duplicate name"],
    );
    let full = one("Bad", "lands", "min = 1");
    for field in ["count", "why", "source"] {
        let file: String = full.lines().filter(|l| !l.starts_with(field)).map(|l| format!("{l}\n")).collect();
        check(file, &["deck alpha, invariant 'Bad': ", &format!("{field} is missing")]);
    }
    let unnamed: String = full.lines().filter(|l| !l.starts_with("name")).map(|l| format!("{l}\n")).collect();
    check(unnamed, &["deck alpha, invariant 1: name is missing"]);
    check(full.replace("why Bad", " "), &["why must be a text"]);
    // another deck's section is checked too
    check(full.replace("deck.alpha", "deck.beta").replace("lands", "nothing"), &["deck beta, invariant 'Bad'"]);
    std::fs::remove_file(env.knowledge().join("deck_invariants.toml")).unwrap();
    std::fs::create_dir(env.knowledge().join("deck_invariants.toml")).unwrap();
    env.fails(&args, &["deck_invariants.toml"]);
}

#[test]
fn the_binary_exits_non_zero_without_a_partial_report() {
    let env = Env::with(&one("Bad", "lands", ""));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cardgen"))
        .arg("--root")
        .arg(&env.root)
        .args(["census", "--deck", "alpha", "--data-dir"])
        .arg(env.knowledge())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("deck alpha, invariant 'Bad': no min and no max"), "{err}");
}

// ------------------------------------------------------------------------------------------------ the tracked file

/// The repository's own file with the real catalog: it loads (so every key and name resolves), and every deck it lists
/// meets its own limits.
#[test]
#[ignore = "needs data/knowledge/oracle.json (run cardgen bulk-sync)"]
fn the_tracked_file_resolves_and_every_deck_meets_its_limits() {
    let project = Project::new(repo());
    let source = cardgen::knowledge::knowledge_dir(&project, None).unwrap_or_else(|e| panic!("{e}"));
    let dir = std::env::temp_dir().join(format!("invariants-real-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(source.join("oracle.json"), dir.join("oracle.json")).unwrap();
    for f in ["roles.toml", "roles_overrides.toml"] {
        std::fs::copy(project.data("knowledge").join(f), dir.join(f)).unwrap();
    }
    build_roles(&project, &dir);
    let file: toml::Table =
        std::fs::read_to_string(project.data("knowledge/deck_invariants.toml")).unwrap().parse().unwrap();
    let listed: Vec<&String> = file.get("deck").and_then(|d| d.as_table()).into_iter().flat_map(|t| t.keys()).collect();
    let run = |key: &str| -> Value {
        let args = ["--deck", key, "--json", "--data-dir", dir.to_str().unwrap()].map(String::from);
        let out = census::command(&project, &args).unwrap_or_else(|e| panic!("census {key}: {e}"));
        serde_json::from_str(&out).unwrap()
    };
    // the whole file is read for any deck, so it is checked even when it lists none
    let decks: Value = serde_json::from_str(&std::fs::read_to_string(project.data("decks.json")).unwrap()).unwrap();
    run(decks["mine"][0]["key"].as_str().unwrap());
    for key in listed {
        let j = run(key);
        for r in j["invariants"]["list"].as_array().into_iter().flatten() {
            assert_eq!(r["outside"], Value::Null, "{key}: {r}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
