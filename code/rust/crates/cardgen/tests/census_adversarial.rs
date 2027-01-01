//! Adversarial tests of `cardgen census`, written by an independent reviewer. Every catalog here is hand-built, with
//! Oracle text, costs and colours copied from the real cards the names point to. Nothing uses the network.
//!
//! The tests named `defect_*` state the behaviour the report's own text promises ("a search limit that cannot be read is
//! listed apart, not counted") or the rules of the game require. They fail while the defect is there.

use cardgen::census;
use cardgen::data::Project;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// ------------------------------------------------------------------------------------------------ the fixture

/// a catalog record; `colours` are the card's own colours as Scryfall gives them, also used as its identity
fn card(name: &str, type_line: &str, cost: &str, cmc: f64, colours: &str, text: &str) -> Value {
    let letters: Vec<String> = colours.chars().map(String::from).collect();
    json!({
        "name": name, "mana_cost": cost, "cmc": cmc, "type_line": type_line, "oracle_text": text,
        "colors": letters, "color_identity": letters, "keywords": [], "layout": "normal", "game_changer": false,
        "legalities": {"commander": "legal"}, "oracle_id": format!("adv-{name}"), "released_at": "2026-01-01",
        "set": "tst", "rarity": "common", "reserved": false
    })
}

fn taps(mut c: Value, mana: &str) -> Value {
    c["produced_mana"] = json!(mana.chars().map(String::from).collect::<Vec<_>>());
    c
}

/// a card of two faces: (name, type line, cost, text) each
fn faces(layout: &str, a: [&str; 4], b: [&str; 4], cmc: f64, colours: &str) -> Value {
    let face = |f: [&str; 4]| json!({"name": f[0], "type_line": f[1], "mana_cost": f[2], "oracle_text": f[3]});
    let mut c = card(&format!("{} // {}", a[0], b[0]), &format!("{} // {}", a[1], b[1]), "", cmc, colours, "");
    if layout == "split" {
        c["mana_cost"] = json!(format!("{} // {}", a[2], b[2]));
    }
    c["layout"] = json!(layout);
    c["card_faces"] = json!([face(a), face(b)]);
    c
}

struct Env {
    root: PathBuf,
}

impl Env {
    /// `deck` is the library of the deck `adv` (commander: Boss, five colours); `spare` cards are only in the catalog
    fn new(deck: &[(Value, &[&str])], spare: &[(Value, &[&str])]) -> Env {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("census-adv-{}-{n}", std::process::id()));
        let env = Env { root };
        std::fs::create_dir_all(env.knowledge()).unwrap();
        std::fs::copy(repo().join("data/knowledge/roles.toml"), env.knowledge().join("roles.toml")).unwrap();
        let boss = (card("Boss", "Legendary Creature — Human", "{W}{U}{B}{R}{G}", 5.0, "WUBRG", ""), &[][..]);
        let mut cards: BTreeMap<String, (Value, Vec<&str>)> = BTreeMap::new();
        for (c, roles) in std::iter::once(&boss).chain(deck).chain(spare) {
            cards.insert(c["name"].as_str().unwrap().to_string(), (c.clone(), roles.to_vec()));
        }
        let meta = json!({"schema": 1, "bulk_updated_at": "2026-12-20T09:00:00+00:00", "download_uri": "x",
            "synced": "x", "count": cards.len()});
        let list: Vec<&Value> = cards.values().map(|c| &c.0).collect();
        std::fs::write(env.knowledge().join("oracle.json"), json!({"meta": meta, "cards": list}).to_string()).unwrap();
        let overrides: String = cards
            .iter()
            .map(|(n, (_, roles))| {
                format!("[[card]]\nname = {}\nroles = {}\nnote = \"test\"\n", json!(n), json!(roles))
            })
            .collect();
        std::fs::write(env.knowledge().join("roles_overrides.toml"), overrides).unwrap();
        let args = ["--rules", "--data-dir", env.knowledge().to_str().unwrap()].map(String::from);
        cardgen::roles::command(&env.project(), &args).unwrap_or_else(|e| panic!("roles --rules: {e}"));
        let names: Vec<&str> = deck.iter().map(|c| c.0["name"].as_str().unwrap()).chain(["Boss"]).collect();
        env.decks(&names);
        env
    }

    fn decks(&self, names: &[&str]) {
        let deck = json!({"key": "adv", "commander": "Boss", "ident": "WUBRG", "tiers": ["t4"], "cards": names});
        std::fs::write(self.root.join("data/decks.json"), json!({"mine": [deck], "pool": []}).to_string()).unwrap();
    }

    fn knowledge(&self) -> PathBuf {
        self.root.join("data/knowledge")
    }

    fn project(&self) -> Project {
        Project::new(&self.root)
    }

    fn run(&self, args: &[&str]) -> Result<String, String> {
        let dir = self.knowledge().display().to_string();
        let all: Vec<String> =
            ["--deck", "adv", "--data-dir", &dir].iter().chain(args).map(|s| s.to_string()).collect();
        census::command(&self.project(), &all)
    }

    fn text(&self, args: &[&str]) -> String {
        self.run(args).unwrap_or_else(|e| panic!("census {args:?}: {e}"))
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.text(&[args, &["--json"]].concat())).unwrap()
    }

    fn fails(&self, args: &[&str], want: &str) {
        match self.run(args) {
            Err(e) => assert!(e.contains(want), "census {args:?}: {e:?} does not say {want:?}"),
            Ok(out) => panic!("census {args:?} printed a report:\n{out}"),
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn row<'a>(side: &'a Value, group: &str, role: &str) -> &'a Value {
    side[group].as_array().unwrap().iter().find(|r| r["role"] == role).unwrap_or_else(|| panic!("no row {role}"))
}

#[derive(Debug, PartialEq)]
enum Reach {
    Finds,
    NotRead,
    CannotFind,
}
use Reach::*;

/// what the census says about one tutor and one target, the only two cards of the library
fn reach(tutor: Value, target: Value) -> Reach {
    let name = tutor["name"].clone();
    let env = Env::new(&[(tutor, &["tutor"]), (target, &["removal"])], &[]);
    let j = env.json(&["--seen", "1"]);
    let r = row(&j["census"], "roles", "removal");
    assert_eq!(r["count"], 1, "{r}");
    let has = |k: &str| r[k].as_array().unwrap().contains(&name);
    match (has("tutor_cards"), has("tutor_cards_not_read")) {
        (true, false) => Finds,
        (false, true) => NotRead,
        (false, false) => CannotFind,
        (true, true) => panic!("both: {r}"),
    }
}

fn sorcery(name: &str, text: &str) -> Value {
    card(name, "Sorcery", "{1}{U}", 2.0, "U", text)
}

// ------------------------------------------------------------------------------------------------ defects

fn urzas_saga() -> Value {
    let text = "III — Search your library for an artifact card with mana cost {0} or {1}, put it onto the battlefield, \
                then shuffle.";
    card("Urza's Saga", "Enchantment Land — Urza's Saga", "", 0.0, "", text)
}

/// Real decks (2026-12-20 list of the Jin-Gitaxias deck, broken up 2026-12-27): `census` listed Urza's Saga as a tutor for `answer`, `removal` and `counters`, where
/// Walking Ballista ({X}{X}) is the only artifact of mana value 0 or 1. The search asks for the mana cost, not the value.
#[test]
fn defect_a_mana_cost_search_is_not_a_mana_value_search() {
    let one = card("Skullclamp", "Artifact — Equipment", "{1}", 1.0, "", "");
    assert_eq!(reach(urzas_saga(), one), Finds);
    let ballista = card("Walking Ballista", "Artifact Creature — Construct", "{X}{X}", 0.0, "", "");
    let hole = card("Portable Hole", "Artifact", "{W}", 1.0, "W", "");
    let citadel = card("Darksteel Citadel", "Artifact Land", "", 0.0, "", "");
    let got = [ballista, hole, citadel].map(|c| reach(urzas_saga(), c));
    assert_eq!(got, [CannotFind, CannotFind, CannotFind], "{{X}}{{X}}, {{W}} and no mana cost are not {{0}} or {{1}}");
}

/// Transit Mage: only the first number is read
#[test]
fn defect_two_mana_values_are_both_read() {
    let mage =
        |n| sorcery(n, "Search your library for an artifact card with mana value 4 or 5, reveal it, then shuffle.");
    assert_eq!(reach(mage("Mage A"), card("Four", "Artifact", "{4}", 4.0, "", "")), Finds);
    assert_ne!(reach(mage("Mage B"), card("Five", "Artifact", "{5}", 5.0, "", "")), CannotFind);
}

/// Sunforger: `instant` belongs to both colours
#[test]
fn defect_a_noun_shared_by_two_colours_limits_both() {
    let text = "Search your library for a red or white instant card with mana value 4 or less and cast that card \
                without paying its mana cost.";
    let forge = |n| sorcery(n, text);
    assert_eq!(reach(forge("Forge A"), card("Swords", "Instant", "{W}", 1.0, "W", "")), Finds);
    assert_ne!(reach(forge("Forge B"), card("Red Creature", "Creature — Goblin", "{R}", 1.0, "R", "")), Finds);
}

/// Mystical Teachings, Axgard Armory, Search for Glory, Conflux: only the first `card` is read, the rest is dropped
/// without being listed as unread
#[test]
fn defect_a_second_card_of_the_same_search_is_not_dropped_silently() {
    let conflux = sorcery(
        "Conflux",
        "Search your library for a white card, a blue card, a black card, a red card, and a green card. Reveal those \
         cards, put them into your hand, then shuffle.",
    );
    let armory = sorcery(
        "Armory",
        "Search your library for an Aura card and/or an Equipment card, reveal them, put them into your hand, then shuffle.",
    );
    let blue = card("Counterspell", "Instant", "{U}{U}", 2.0, "U", "");
    let jitte = card("Jitte", "Legendary Artifact — Equipment", "{2}", 2.0, "", "");
    // the vocabulary of subtypes comes from the catalog, so an Aura is needed for the first word to be read
    let env = Env::new(
        &[(conflux, &["tutor"]), (armory, &["tutor"]), (blue, &["counter"]), (jitte, &["removal"])],
        &[(card("Pacifism", "Enchantment — Aura", "{1}{W}", 2.0, "W", ""), &[])],
    );
    let c = env.json(&["--seen", "1"])["census"].clone();
    let says = |role: &str, tutor: &str| {
        let r = row(&c, "roles", role);
        ["tutor_cards", "tutor_cards_not_read"].iter().any(|k| r[k].as_array().unwrap().contains(&json!(tutor)))
    };
    assert_eq!((says("counter", "Conflux"), says("removal", "Armory")), (true, true), "found, or listed as not read");
}

/// A split card in a library has both halves' mana value, colours and types (rule 709.4). The curve may count the
/// first half (the brief says so); a search may not.
#[test]
fn defect_a_search_sees_a_whole_split_card() {
    let fire = || faces("split", ["Fire", "Instant", "{1}{R}", ""], ["Ice", "Instant", "{1}{U}", ""], 4.0, "UR");
    let commit = faces("split", ["Commit", "Instant", "{3}{U}", ""], ["Memory", "Sorcery", "{4}{U}{U}", ""], 10.0, "U");
    let two = sorcery("Transmute", "Search your library for a card with mana value 2, reveal it, then shuffle.");
    let blue = sorcery("Scroll", "Search your library for a blue instant card, reveal it, then shuffle.");
    let sorceries = sorcery("Personal", "Search your library for a sorcery card, reveal it, then shuffle.");
    let got = [reach(two, fire()), reach(blue, fire()), reach(sorceries, commit)];
    assert_eq!(got, [CannotFind, Finds, Finds]);
}

/// The catalog has each card's colours; the census reads them from the mana cost, so a colour indicator is lost
/// (Pact of Negation in two of the nine decks, Dryad Arbor)
#[test]
fn defect_a_card_with_a_colour_indicator_has_its_colour() {
    let scroll =
        sorcery("Merchant Scroll", "Search your library for a blue instant card, reveal that card, then shuffle.");
    let order = sorcery("Natural Order", "Search your library for a green creature card, put it onto the battlefield.");
    let eye = sorcery("Eye", "Search your library for a colorless creature card, reveal it, then shuffle.");
    let mut pact = card("Pact of Negation", "Instant", "{0}", 0.0, "U", "");
    pact["color_indicator"] = json!(["U"]);
    let arbor = || taps(card("Dryad Arbor", "Land Creature — Forest Dryad", "", 0.0, "G", ""), "G");
    let got = [reach(scroll, pact), reach(order, arbor()), reach(eye, arbor())];
    assert_eq!(got, [Finds, Finds, CannotFind]);
}

/// Evolving Door: `that's exactly ...` is a limit, and it is read as "any creature"
#[test]
fn defect_an_unread_that_clause_is_listed_apart() {
    let text =
        "Search your library for a creature card that's exactly that many colors plus one, exile it, then shuffle.";
    let target = card("Bear", "Creature — Bear", "{1}{G}", 2.0, "G", "");
    assert_eq!(reach(sorcery("Evolving Door", text), target), NotRead);
}

// ------------------------------------------------------------------------------------------------ what holds

#[test]
fn odds_agree_with_the_exact_formula_at_every_boundary() {
    // the product of the chances to miss, from binomials: C(n-k, s) / C(n, s)
    fn ln_choose(n: usize, k: usize) -> f64 {
        (1..=k).map(|i| ((n - k + i) as f64 / i as f64).ln()).sum()
    }
    for n in [1, 2, 13, 98, 99] {
        for k in 0..=n {
            for s in 0..=n {
                let miss = if s > n - k { 0.0 } else { (ln_choose(n - k, s) - ln_choose(n, s)).exp() };
                let exact = (1.0 - miss) * 100.0;
                let got = census::odds(n, k, s) as f64;
                assert!((got - exact).abs() <= 0.5 + 1e-6, "{n} {k} {s}: {got} {exact}");
            }
        }
    }
    assert_eq!(census::odds(98, 1, 0), 0);
    assert_eq!(census::odds(98, 1, 98), 100);
    assert_eq!(census::odds(98, 1, 5000), 100);
    assert_eq!(census::odds(0, 0, 12), 0);
    assert_eq!(census::odds(5, 9, 1), 100);
}

fn sample() -> Env {
    let basic = |n: &str, t: &str, m: &str| (taps(card(n, t, "", 0.0, "", ""), m), &[][..]);
    let deck: Vec<(Value, &[&str])> = vec![
        basic("Plains", "Basic Land — Plains", "W"),
        basic("Plains", "Basic Land — Plains", "W"),
        basic("Island", "Basic Land — Island", "U"),
        (taps(card("Sol Ring", "Artifact", "{1}", 1.0, "", ""), "C"), &["ramp"]),
        (card("Lim-Dûl's Vault", "Instant", "{U}{B}", 2.0, "UB", ""), &["selection", "draw"]),
        (
            faces(
                "adventure",
                ["Giant", "Creature — Giant", "{2}{R}", ""],
                ["Stomp", "Instant — Adventure", "{1}{R}", ""],
                3.0,
                "R",
            ),
            &["removal", "wipe"],
        ),
        (card("Hydra", "Creature — Hydra", "{X}{G}{G}", 2.0, "G", ""), &[]),
        (card("Reaper", "Artifact Creature — Scarecrow", "{2/W}{G/U/P}", 3.0, "WUG", ""), &["ramp", "fixing"]),
    ];
    let spare: Vec<(Value, &[&str])> = vec![
        (taps(card("Swamp", "Basic Land — Swamp", "", 0.0, "", ""), "B"), &[]),
        (card("Bolt", "Instant", "{R}", 1.0, "R", ""), &["removal"]),
        (card("Path", "Instant", "{W}", 1.0, "W", ""), &["removal"]),
        (card("Vault", "Artifact", "{1}", 1.0, "", ""), &["ramp"]),
    ];
    Env::new(&deck, &spare)
}

#[test]
fn faces_x_costs_hybrids_and_roles_of_one_family() {
    let env = sample();
    let c = env.json(&["--seen", "3"])["census"].clone();
    assert_eq!(c["library"], 8);
    assert_eq!(c["mana_value"], json!({"0": 0, "1": 1, "2": 2, "3": 2, "4": 0, "5": 0, "6": 0, "7+": 0}));
    assert_eq!(c["pips"], json!({"W": 1, "U": 2, "B": 1, "R": 1, "G": 3}));
    assert_eq!(c["types"]["creature"], 3);
    assert_eq!(c["types"]["instant"], 1, "the adventure half is not a type of the card in the library");
    assert_eq!(c["types"]["artifact"], 2);
    assert_eq!((&c["lands"], &c["basic_lands"]), (&json!(3), &json!(3)));
    // two roles of one family: once in the family, once in each role
    for (family, count) in [("cards", 1), ("answer", 1), ("mana (nonlands)", 2), ("mana (lands)", 0)] {
        assert_eq!(row(&c, "families", family)["count"], count, "{family}");
    }
    assert_eq!(row(&c, "roles", "wipe")["count"], 1);
}

#[test]
fn swap_parsing_basics_and_chains() {
    let env = sample();
    for good in ["sol ring   =>   VAULT", "Sol Ring\u{a0}=>\u{a0}Vault", "LIM-DUL’S VAULT=>Path", "stomp=>Path"] {
        assert!(env.text(&["--seen", "1", "--swap", good]).contains("SWAPS"), "{good}");
    }
    for bad in ["", "=>", "Sol Ring= >Vault", "Sol Ring=>=>Vault", "Sol Ring=>Vault=>Path", "Sol Ring=>\u{a0}"] {
        env.fails(&["--seen", "1", "--swap", bad], "malformed swap");
    }
    let two = |a, b| ["--seen", "1", "--swap", a, "--swap", b];
    env.fails(&two("Sol Ring=>Vault", "Sol Ring=>Vault"), "used twice");
    env.fails(&two("Sol Ring=>Vault", "Vault=>Path"), "used twice");
    env.fails(&two("Giant // Stomp=>Vault", "Stomp=>Path"), "used twice");
    env.fails(&two("Sol Ring=>Swamp", "Swamp=>Path"), "Swamp is not in deck");
    env.fails(&["--seen", "1", "--swap", "Swamp=>Path"], "Swamp is not in deck");
    env.fails(&["--seen", "1", "--swap", "Boss=>Path"], "commander");
    env.fails(&["--seen", "9"], "more than the 8 cards");
    env.fails(&["--seen", "0"], "--seen");
    let j = env.json(&["--seen", "8", "--swap", "Plains=>Swamp", "--swap", "Plains=>Swamp"]);
    assert_eq!(j["after"]["sources"]["W"]["lands"], 0);
    assert_eq!(j["after"]["sources"]["B"]["lands"], 2);
    assert_eq!(j["after"]["library"], 8);
}

/// every number of the text is the number of the JSON, and `change` is `after` minus `before`
#[test]
fn text_and_json_agree_and_repeat() {
    let env = sample();
    let args = ["--seen", "3", "--swap", "Giant=>Bolt", "--swap", "Plains=>Path", "--swap", "Sol Ring=>Vault"];
    let (text, j) = (env.text(&args), env.json(&args));
    assert_eq!(text, env.text(&args));
    let n = |v: &Value| v.as_i64().unwrap();
    let show = |b: &Value, a: &Value, unit: &str| format!("{b}{unit} -> {a}{unit} ({:+})", n(a) - n(b));
    let (b, a, c) = (&j["before"], &j["after"], &j["change"]);
    for group in ["families", "roles"] {
        for (i, x) in b[group].as_array().unwrap().iter().enumerate() {
            let (y, z) = (&a[group][i], &c[group][i]);
            assert_eq!(n(&z["count"]), n(&y["count"]) - n(&x["count"]));
            if n(&x["count"]) + n(&y["count"]) > 0 {
                let line = format!(
                    "  {}: {}; odds {}",
                    x["role"].as_str().unwrap(),
                    show(&x["count"], &y["count"], ""),
                    show(&x["odds_percent"], &y["odds_percent"], "%")
                );
                assert!(text.contains(&line), "{line}\n{text}");
            }
        }
    }
    for (k, label) in [("mana_value", "  mana value "), ("types", "    ")] {
        for (key, x) in b[k].as_object().unwrap() {
            let line = format!("{label}{key}: {}", show(x, &a[k][key], ""));
            assert!(text.contains(&line), "{line}\n{text}");
        }
    }
}

/// the report never words a result as a verdict, and the engine section is the last one
#[test]
fn no_verdict_words() {
    let env = sample();
    let text = env.text(&["--seen", "3", "--swap", "Giant=>Bolt", "--swap", "Plains=>Path"]);
    let low = text.to_lowercase();
    for word in ["recommend", "should", "better", "worse", "upgrade", "downgrade", "good", "bad ", "reject", "approve"]
    {
        assert!(!low.contains(word), "{word}:\n{text}");
    }
    let engine = text.find("ENGINE STATUS").unwrap();
    assert!(["ROLES", "CURVE", "MANA", "LIMITS", "SWAPS", "OWNERSHIP"].iter().all(|s| text.find(s).unwrap() < engine));
}

#[test]
fn the_run_writes_nothing_and_an_error_prints_nothing() {
    let env = sample();
    let files = || {
        let mut out = vec![];
        for dir in [env.root.join("data"), env.knowledge()] {
            for f in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap()) {
                let m = f.metadata().unwrap();
                out.push((f.path(), m.len(), m.modified().unwrap()));
            }
        }
        out.sort();
        out
    };
    let before = files();
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_cardgen"))
            .args(["--root", env.root.to_str().unwrap(), "census", "--deck", "adv", "--data-dir"])
            .arg(env.knowledge())
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&["--seen", "1", "--swap", "Sol Ring=>Vault"]).status.success());
    for bad in [&["--seen", "0"][..], &["--seen", "1", "--swap", "x"], &["--seen", "1", "--swap", "Bolt=>Path"]] {
        let out = run(bad);
        assert_eq!(out.status.code(), Some(1), "{bad:?}");
        assert!(out.stdout.is_empty() && !out.stderr.is_empty(), "{bad:?}");
    }
    assert_eq!(files(), before);
}
