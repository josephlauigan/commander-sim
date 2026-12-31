//! `cardgen census`: what a deck is made of and what a package of swaps changes. A hand-built catalog whose roles are
//! pinned by `roles_overrides.toml` (one card is left to the rules so it stays unreviewed), decks and an ownership
//! file written per test. The last test reads the repository's real decks with the real catalog and is `#[ignore]`d.
//! Nothing uses the network.

use cardgen::census;
use cardgen::data::Project;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// ------------------------------------------------------------------------------------------------ the fixture

/// a catalog record; `cost` is the printed mana cost, `id` the colour identity letters
fn rec(name: &str, type_line: &str, cost: &str, cmc: f64, id: &str, text: &str) -> Value {
    json!({
        "name": name, "mana_cost": cost, "cmc": cmc, "type_line": type_line, "oracle_text": text,
        "color_identity": id.chars().map(String::from).collect::<Vec<_>>(), "keywords": [], "layout": "normal",
        "game_changer": false, "legalities": {"commander": "legal"}, "oracle_id": format!("t-{name}"),
        "released_at": "2026-01-01", "set": "tst", "rarity": "common", "reserved": false
    })
}

fn with(mut card: Value, key: &str, value: Value) -> Value {
    card[key] = value;
    card
}

fn taps(card: Value, mana: &str) -> Value {
    with(card, "produced_mana", json!(mana.chars().map(String::from).collect::<Vec<_>>()))
}

fn land(name: &str, type_line: &str, id: &str, mana: &str) -> Value {
    taps(rec(name, type_line, "", 0.0, id, ""), mana)
}

/// a card of two faces: (name, type line, cost) each
fn two(layout: &str, a: (&str, &str, &str), b: (&str, &str, &str), cmc: f64, id: &str) -> Value {
    let face = |f: (&str, &str, &str)| json!({"name": f.0, "type_line": f.1, "mana_cost": f.2, "oracle_text": ""});
    let name = format!("{} // {}", a.0, b.0);
    let mut c = rec(&name, &format!("{} // {}", a.1, b.1), "", cmc, id, "");
    c["layout"] = json!(layout);
    c["card_faces"] = json!([face(a), face(b)]);
    c
}

/// (record, roles); `None` leaves the card to the rules
fn catalog() -> Vec<(Value, Option<Vec<&'static str>>)> {
    let r = |v: Value, roles: &[&'static str]| (v, Some(roles.to_vec()));
    let spell = |n: &str, t: &str, cost: &str, cmc: f64, id: &str, roles: &[&'static str]| {
        r(rec(n, t, cost, cmc, id, "Do a thing."), roles)
    };
    let tutor = |n: &str, cost: &str, cmc: f64, what: &str| {
        let text = format!("Search your library for {what}, put it into your hand, then shuffle.");
        r(rec(n, "Sorcery", cost, cmc, "U", &text), &["tutor"])
    };
    let mut c = vec![
        spell("Cap", "Legendary Creature — Human Scout", "{1}{W}{U}", 3.0, "WU", &["draw"]),
        spell("Mate", "Legendary Creature — Bird", "{U}", 1.0, "U", &[]),
        r(taps(rec("Sol Ring", "Artifact", "{1}", 1.0, "", "{T}: Add {C}{C}."), "C"), &["ramp"]),
        r(taps(rec("Signet", "Artifact", "{2}", 2.0, "WU", "{1}, {T}: Add {W}{U}."), "WU"), &["ramp", "fixing"]),
        r(land("Plains", "Basic Land — Plains", "W", "W"), &[]),
        r(land("Island", "Basic Land — Island", "U", "U"), &[]),
        r(land("Tundra", "Land — Plains Island", "WU", "WU"), &["fixing"]),
        r(
            rec(
                "Strand",
                "Land",
                "",
                0.0,
                "",
                "{T}, Pay 1 life, Sacrifice this land: Search your library for a Plains or Island card, put it onto \
                 the battlefield, then shuffle.",
            ),
            &["fixing"],
        ),
        r(land("Seat", "Artifact Land", "U", "U"), &[]),
        r(
            taps(two("modal_dfc", ("Gate", "Sorcery", "{4}{U}{U}{U}"), ("Gate Reborn", "Land", ""), 7.0, "U"), "U"),
            &["draw"],
        ),
        r(two("split", ("Day", "Instant", "{W}"), ("Night", "Instant", "{3}{U}"), 5.0, "WU"), &["protection"]),
        spell("Swords", "Instant", "{W}", 1.0, "W", &["removal"]),
        spell("Wrath", "Sorcery", "{2}{W}{W}", 4.0, "W", &["wipe"]),
        spell("Counterspell", "Instant", "{U}{U}", 2.0, "U", &["counter"]),
        spell("Divination", "Sorcery", "{2}{U}", 3.0, "U", &["draw", "selection"]),
        spell("Hybrid Bear", "Creature — Bear", "{2}{W/U}", 3.0, "WU", &[]),
        spell("Phyrexian Probe", "Sorcery", "{U/P}", 1.0, "U", &["selection"]),
        spell("Big X", "Sorcery", "{X}{U}", 1.0, "U", &["draw"]),
        tutor("Grand Search", "{1}{U}", 2.0, "a card"),
        tutor("Creature Call", "{U}", 1.0, "a creature card"),
        tutor("Trinket Scout", "{2}{U}", 3.0, "an artifact card with mana value 1 or less"),
        tutor("Odd Seeker", "{3}{U}", 4.0, "a card that shares a color with your commander"),
        (rec("Strange Rune", "Enchantment", "{2}{U}", 3.0, "U", "Frobnicate the zorble twice."), None),
        // not in the deck
        spell("Path", "Instant", "{W}", 1.0, "W", &["removal"]),
        spell("Big Removal", "Sorcery", "{4}{W}", 5.0, "W", &["removal"]),
        spell("Séance Rite", "Enchantment", "{1}{W}", 2.0, "W", &["recursion"]),
        r(with(rec("Red Bomb", "Creature — Dragon", "{5}{R}", 6.0, "R", ""), "game_changer", json!(true)), &[]),
        r(
            with(rec("Outlawed", "Artifact", "{0}", 0.0, "", ""), "legalities", json!({"commander": "banned"})),
            &["ramp"],
        ),
        r(land("Fresh Land", "Land", "W", "W"), &[]),
        spell("Twin One // Shared", "Instant", "{W}", 1.0, "W", &[]),
    ];
    // two cards with one face name: ambiguous
    c.pop();
    for first in ["Twin One", "Twin Two"] {
        c.push(r(two("modal_dfc", (first, "Instant", "{W}"), ("Shared", "Instant", "{W}"), 1.0, "W"), &[]));
    }
    c.push(r(with(spell("Melded", "Creature", "", 8.0, "", &[]).0, "all_parts_meld", json!(true)), &[]));
    c
}

const ALPHA: [&str; 26] = [
    "Cap",
    "Sol Ring",
    "Signet",
    "Plains",
    "Plains",
    "Plains",
    "Island",
    "Island",
    "Tundra",
    "Strand",
    "Seat",
    "Gate // Gate Reborn",
    "Day // Night",
    "Swords",
    "Wrath",
    "Counterspell",
    "Divination",
    "Hybrid Bear",
    "Phyrexian Probe",
    "Big X",
    "Grand Search",
    "Creature Call",
    "Trinket Scout",
    "Odd Seeker",
    "Strange Rune",
    "Cap's Missing Copy",
];

fn alpha_cards() -> Vec<&'static str> {
    ALPHA.iter().copied().filter(|n| *n != "Cap's Missing Copy").collect()
}

const OWN: &str = r#"
version = 1
updated = "2026-12-01"
[deck.alpha]
confirmed = "2026-12-01"
have = ["Swords", "Sol Ring"]
proxy = ["Wrath"]
missing = ["Signet"]
[deck.beta]
proxy = ["Path"]
[deck.gamma]
confirmed = "2026-12-01"
have = ["Path"]
"#;

struct Env {
    root: PathBuf,
}

impl Env {
    fn new() -> Env {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "census-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let env = Env { root };
        std::fs::create_dir_all(env.knowledge()).unwrap();
        std::fs::copy(repo().join("data/knowledge/roles.toml"), env.knowledge().join("roles.toml")).unwrap();
        let cards = catalog();
        env.write_catalog(&cards.iter().map(|c| c.0.clone()).collect::<Vec<_>>());
        let overrides: String = cards
            .iter()
            .filter_map(|(c, roles)| {
                let roles = roles.as_ref()?;
                Some(format!("[[card]]\nname = {}\nroles = {}\nnote = \"test\"\n", c["name"], json!(roles)))
            })
            .collect();
        std::fs::write(env.knowledge().join("roles_overrides.toml"), overrides).unwrap();
        env.build_roles();
        env.decks();
        std::fs::write(env.root.join("data/ownership.toml"), OWN).unwrap();
        env
    }

    fn knowledge(&self) -> PathBuf {
        self.root.join("data/knowledge")
    }

    fn write_catalog(&self, cards: &[Value]) {
        let meta = json!({"schema": 1, "bulk_updated_at": "2026-12-20T09:00:00+00:00", "download_uri": "x",
            "synced": "x", "count": cards.len()});
        std::fs::write(
            self.knowledge().join("oracle.json"),
            serde_json::to_string(&json!({"meta": meta, "cards": cards})).unwrap(),
        )
        .unwrap();
    }

    fn build_roles(&self) {
        build_roles(&self.project(), &self.knowledge());
    }

    fn decks(&self) {
        let deck = |key: &str, commander: &str, cards: Vec<&str>| json!({"key": key, "commander": commander, "ident": "WU", "tiers": ["t3", "t4"], "cards": cards});
        let mut gamma = deck("gamma", "Cap", [alpha_cards(), vec!["Mate", "Path"]].concat());
        gamma["commander2"] = json!("Mate");
        let pool = json!({"key": "outside", "tier": "t2", "commander": "Cap", "ident": "WU",
            "cards": alpha_cards()});
        let mine = json!([deck("alpha", "Cap", alpha_cards()), deck("beta", "Mate", vec!["Path", "Swords"]), gamma]);
        std::fs::write(self.root.join("data/decks.json"), json!({"mine": mine, "pool": [pool]}).to_string()).unwrap();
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

fn build_roles(project: &Project, dir: &Path) {
    let args: Vec<String> = ["--rules", "--data-dir", dir.to_str().unwrap()].map(String::from).to_vec();
    cardgen::roles::command(project, &args).unwrap_or_else(|e| panic!("roles --rules: {e}"));
}

fn row<'a>(side: &'a Value, group: &str, role: &str) -> &'a Value {
    side[group].as_array().unwrap().iter().find(|r| r["role"] == role).unwrap_or_else(|| panic!("no row {role}"))
}

fn strings(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect()
}

// ------------------------------------------------------------------------------------------------ the deck

#[test]
fn the_four_odds_of_the_package_rule() {
    for (copies, percent) in [(1, 12), (4, 41), (8, 66), (9, 71)] {
        assert_eq!(census::odds(98, copies, 12), percent, "{copies} cards");
    }
    assert_eq!(census::odds(98, 0, 12), 0);
    assert_eq!(census::odds(98, 98, 12), 100);
    assert_eq!(census::odds(20, 15, 12), 100);
}

#[test]
fn header_and_library() {
    let env = Env::new();
    let j = env.json(&["--deck", "alpha"]);
    assert_eq!(j["deck"], "alpha");
    assert_eq!(j["identity"], "WU");
    assert_eq!(j["tiers"], json!(["t3", "t4"]));
    assert_eq!(j["role_table"], "rules-only");
    assert_eq!(j["catalog_date"], "2026-12-20T09:00:00+00:00");
    assert_eq!(j["commanders"][0]["name"], "Cap");
    assert_eq!(j["commanders"][0]["mana_value"], 3.0);
    // the commander is also in `cards`: it leaves the library once
    assert_eq!(j["census"]["library"], 24);
    assert_eq!(j["census"]["deck_size"], 25);
    assert_eq!(j["cards_seen"], 12);
    assert!(j.get("swaps").is_none() && j.get("ownership").is_none() && j.get("engine_status").is_none());
    let text = env.text(&["--deck", "alpha"]);
    assert!(text.starts_with("CENSUS alpha\ncommander: Cap {1}{W}{U} (mana value 3; roles: draw)"), "{text}");
    for absent in ["SWAPS", "OWNERSHIP", "ENGINE", "->"] {
        assert!(!text.contains(absent), "{absent}:\n{text}");
    }
}

#[test]
fn partner_commanders_are_both_outside_the_library() {
    let env = Env::new();
    let j = env.json(&["--deck", "gamma"]);
    assert_eq!(j["commanders"].as_array().unwrap().len(), 2);
    assert_eq!(j["census"]["library"], 25);
    assert_eq!(j["census"]["deck_size"], 27);
}

#[test]
fn roles_and_families_count_cards_once_and_keep_lands_apart() {
    let env = Env::new();
    let j = env.json(&["--deck", "alpha"]);
    let c = &j["census"];
    let mana = row(c, "families", "mana (nonlands)");
    assert_eq!(strings(&mana["cards"]), ["Signet", "Sol Ring"]);
    assert_eq!(mana["count"], 2);
    assert_eq!(mana["odds_percent"], census::odds(24, 2, 12));
    assert_eq!(strings(&row(c, "families", "mana (lands)")["cards"]), ["Strand", "Tundra"]);
    assert_eq!(strings(&row(c, "roles", "fixing (nonlands)")["cards"]), ["Signet"]);
    assert_eq!(strings(&row(c, "roles", "ramp (lands)")["cards"]), Vec::<&str>::new());
    assert_eq!(strings(&row(c, "families", "answer")["cards"]), ["Counterspell", "Swords", "Wrath"]);
    // Divination has draw and selection: once in the family
    let cards = row(c, "families", "cards");
    assert_eq!(cards["count"], 4, "{cards}");
    assert_eq!(strings(&cards["commanders"]), ["Cap"], "named apart, not counted");
    assert_eq!(strings(&c["nonland_no_role"]["cards"]), ["Hybrid Bear", "Strange Rune"]);
    assert_eq!(strings(&c["unreviewed"]), ["Strange Rune"]);
    let text = env.text(&["--deck", "alpha"]);
    assert!(text.contains("cards: Hybrid Bear; Strange Rune?"), "{text}");
    assert!(text.contains("commander (not in the odds): Cap"), "{text}");
}

#[test]
fn tutors_are_counted_apart_and_only_when_their_search_can_find_the_job() {
    let env = Env::new();
    let j = env.json(&["--deck", "alpha"]);
    let c = &j["census"];
    // removal is an instant: no creature, no artifact; only the open search finds it
    let removal = row(c, "roles", "removal");
    assert_eq!(removal["count"], 1);
    assert_eq!(removal["tutors"], 1);
    assert_eq!(strings(&removal["tutor_cards"]), ["Grand Search"]);
    assert_eq!(strings(&removal["tutor_cards_not_read"]), ["Odd Seeker"]);
    // Sol Ring is an artifact of mana value 1
    let ramp = row(c, "roles", "ramp (nonlands)");
    assert_eq!(strings(&ramp["tutor_cards"]), ["Grand Search", "Trinket Scout"]);
    // the tutors' own rows show no tutors
    assert_eq!(row(c, "roles", "tutor")["tutors"], Value::Null);
    assert_eq!(row(c, "families", "find")["count"], 4);
}

#[test]
fn curve_and_types_use_the_front_face() {
    let env = Env::new();
    let c = env.json(&["--deck", "alpha"])["census"].clone();
    assert_eq!(c["lands"], 8);
    assert_eq!(c["nonlands"], 16);
    // Day // Night counts 1 (its first half), Big X counts its X as 0, the modal card its front face
    assert_eq!(c["mana_value"], json!({"0": 0, "1": 6, "2": 3, "3": 4, "4": 2, "5": 0, "6": 0, "7+": 1}), "{c}");
    assert_eq!(c["average_mana_value"], 2.44);
    assert_eq!(c["types"]["land"], 8);
    assert_eq!(c["types"]["artifact"], 3, "Seat is an artifact and a land");
    assert_eq!(c["types"]["sorcery"], 9);
}

#[test]
fn mana_sources_and_pips() {
    let env = Env::new();
    let c = env.json(&["--deck", "alpha"])["census"].clone();
    assert_eq!(c["basic_lands"], 5);
    assert_eq!(c["nonland_ramp"], 2);
    let w = &c["sources"]["W"];
    // three Plains, Tundra and the fetch that finds them
    assert_eq!(w["lands"], 5);
    assert!(strings(&w["land_cards"]).contains(&"Strand"), "{w}");
    assert_eq!(strings(&w["nonland_cards"]), ["Signet"]);
    let u = &c["sources"]["U"];
    assert_eq!(u["lands"], 5, "two Islands, Tundra, Seat, Strand: {u}");
    assert_eq!(strings(&u["land_face_cards"]), ["Gate // Gate Reborn"]);
    assert_eq!(u["nonlands"], 1);
    assert_eq!(strings(&c["sources"]["C"]["nonland_cards"]), ["Sol Ring"]);
    // W: Day 1, Swords 1, Wrath 2, the hybrid 1 = 5; the hybrid and the Phyrexian symbols count for U
    assert_eq!(c["pips"]["W"], 5, "{}", c["pips"]);
    assert_eq!(c["pips"]["U"], 14, "{}", c["pips"]);
    let text = env.text(&["--deck", "alpha"]);
    assert!(text.contains("How a source is decided:"), "{text}");
    assert!(text.contains("{W} sources: lands 5; nonlands 1; land on another face only 0"), "{text}");
    assert!(!text.contains("{C} sources") && !text.contains("{G} sources"), "{text}");
}

#[test]
fn a_pool_deck_has_its_tier_rule_and_your_decks_have_none() {
    let env = Env::new();
    let mine = env.json(&["--deck", "alpha"]);
    assert_eq!(mine["game_changer_rule"], "no Game Changer rule is recorded for your decks");
    let pool = env.json(&["--deck", "outside"]);
    assert_eq!(pool["game_changer_rule"], "pool tier t2 allows 1 to 2");
    assert_eq!(pool["tiers"], json!(["t2"]));
}

// ------------------------------------------------------------------------------------------------ swaps

const PACKAGE: [&str; 8] =
    ["--deck", "alpha", "--swap", "Swords => Path", "--swap", "Wrath=>Big Removal", "--swap", "Plains=>seance rite"];

#[test]
fn a_package_gives_before_after_and_change() {
    let env = Env::new();
    let j = env.json(&PACKAGE);
    assert_eq!(j["before"]["library"], 24);
    assert_eq!(j["after"]["library"], 24);
    assert_eq!(j["change"]["library"], 0);
    assert_eq!(j["change"]["lands"], -1);
    assert_eq!(j["change"]["basic_lands"], -1);
    assert_eq!(j["change"]["nonlands"], 1);
    assert_eq!(j["change"]["mana_value"]["1"], 0);
    assert_eq!(j["change"]["mana_value"]["2"], 1);
    assert_eq!(j["change"]["mana_value"]["5"], 1);
    assert_eq!(j["change"]["mana_value"]["4"], -1);
    assert_eq!(j["change"]["sources"]["W"]["lands"], -1);
    let graveyard = row(&j["change"], "families", "graveyard");
    assert_eq!(graveyard["count"], 1);
    assert_eq!(graveyard["cards"]["added"], json!(["Séance Rite"]));
    assert_eq!(graveyard["odds_percent"], census::odds(24, 1, 12));
    let removal = row(&j["change"], "roles", "removal");
    assert_eq!(removal["count"], 1);
    assert_eq!(removal["cards"]["added"], json!(["Big Removal", "Path"]));
    assert_eq!(removal["cards"]["removed"], json!(["Swords"]));
    let text = env.text(&PACKAGE);
    assert!(text.contains("removal: 1 -> 2 (+1); odds 50% -> 76% (+26)"), "{text}");
    assert!(text.contains("leaves: Swords"), "{text}");
    assert!(text.contains("comes: Big Removal; Path"), "{text}");
    assert!(text.contains("lands: 8 -> 7 (-1)"), "{text}");
    assert_eq!(text, env.text(&PACKAGE), "deterministic");
    assert_eq!(env.text(&[&PACKAGE[..], &["--json"]].concat()), env.text(&[&PACKAGE[..], &["--json"]].concat()));
}

#[test]
fn the_slot_rule_names_what_fails() {
    let env = Env::new();
    let j = env.json(&PACKAGE);
    let swaps = j["swaps"].as_array().unwrap();
    assert_eq!(swaps[0]["result"], "slot swap");
    assert_eq!(swaps[0]["failed"], json!([]));
    assert_eq!(swaps[1]["result"], "slot swap", "mana value one higher is allowed: {}", swaps[1]);
    assert_eq!(swaps[2]["result"], "package");
    assert_eq!(swaps[2]["failed"], json!(["land for land (one is a land and the other is not)"]));
    let j = env.json(&["--deck", "alpha", "--swap", "Swords=>Big Removal", "--swap", "Sol Ring=>Séance Rite"]);
    assert_eq!(j["swaps"][0]["failed"], json!(["mana value (in 5 is more than out 1 plus one)"]));
    assert_eq!(j["swaps"][1]["failed"], json!(["role-family overlap (out: mana; in: graveyard)"]));
    let j = env.json(&["--deck", "alpha", "--swap", "Tundra=>Fresh Land"]);
    assert_eq!(j["swaps"][0]["result"], "slot swap");
    let text = env.text(&["--deck", "alpha", "--swap", "Strange Rune=>Path"]);
    assert!(text.contains("Strange Rune? => Path: package by the heuristic"), "{text}");
    assert!(text.contains("role-family overlap (out: no role; in: answer)"), "{text}");
    assert!(text.contains("invariants are not recorded for this deck"), "{text}");
}

#[test]
fn face_names_and_accents_work_in_a_swap() {
    let env = Env::new();
    let j = env.json(&["--deck", "alpha", "--swap", "night=>SEANCE RITE", "--swap", "Gate Reborn=>Path"]);
    assert_eq!(j["swaps"][0]["out"], "Day // Night");
    assert_eq!(j["swaps"][0]["in"], "Séance Rite");
    assert_eq!(j["swaps"][1]["out"], "Gate // Gate Reborn");
    // a modal card with a land face is a nonland by its front face
    assert_eq!(j["change"]["lands"], 0);
    assert_eq!(j["change"]["sources"]["U"]["land_faces"], -1);
}

#[test]
fn an_illegal_or_off_identity_card_is_reported_loudly() {
    let env = Env::new();
    let args = ["--deck", "alpha", "--swap", "Sol Ring=>Outlawed", "--swap", "Hybrid Bear=>Red Bomb"];
    let j = env.json(&args);
    assert_eq!(j["after"]["not_legal"], json!(["Outlawed (banned)"]));
    assert_eq!(j["after"]["outside_identity"], json!(["Red Bomb (R)"]));
    assert_eq!(j["change"]["game_changers"]["count"], 1);
    let text = env.text(&args);
    assert!(text.contains("!!not Commander-legal: 0 -> 1 (+1)"), "{text}");
    assert!(text.contains("!!outside the identity: 0 -> 1 (+1)"), "{text}");
    assert!(text.contains("Game Changers: 0 -> 1 (+1) (no Game Changer rule is recorded for your decks)"), "{text}");
}

#[test]
fn several_copies_of_a_basic_can_be_cut_and_added() {
    let env = Env::new();
    let cut = ["--deck", "alpha", "--swap", "Plains=>Path", "--swap", "Plains=>Island", "--swap", "Plains=>Island"];
    let j = env.json(&cut);
    assert_eq!(j["change"]["lands"], -1);
    assert_eq!(j["change"]["basic_lands"], -1);
    let text = env.text(&cut);
    assert!(text.contains("comes: Island x2"), "{text}");
    assert!(text.contains("in Island: basic land, never listed"), "{text}");
    let four: Vec<&str> =
        std::iter::once("--deck").chain(["alpha"]).chain(["--swap", "Plains=>Island"].repeat(4)).collect();
    env.fails(&four, "Plains is not in deck alpha");
}

#[test]
fn ownership_of_the_cards_out_and_in() {
    let env = Env::new();
    let args =
        ["--deck", "alpha", "--swap", "Swords=>Path", "--swap", "Signet=>Séance Rite", "--swap", "Plains=>Island"];
    let j = env.json(&args);
    let o = &j["ownership"];
    assert_eq!(o["confirmed"], "2026-12-01");
    assert_eq!(
        o["out"],
        json!([{"card": "Swords", "status": "have"}, {"card": "Signet", "status": "missing"},
            {"card": "Plains", "status": "basic land, never listed"}])
    );
    assert_eq!(
        o["in"][0]["held_by"],
        json!([{"deck": "beta", "status": "proxy", "confirmed": false},
            {"deck": "gamma", "status": "have", "confirmed": true}])
    );
    assert_eq!(o["in"][1]["held_by"], json!([]));
    let text = env.text(&args);
    assert!(text.contains("in Path: in beta (proxy, deck unconfirmed), gamma (have)"), "{text}");
    assert!(text.contains("in Séance Rite: in none of your decks"), "{text}");
    let pool = env.text(&["--deck", "outside", "--swap", "Swords=>Path"]);
    assert!(pool.contains("outside is not one of your decks"), "{pool}");
    std::fs::remove_file(env.root.join("data/ownership.toml")).unwrap();
    let none = env.text(&args);
    assert!(none.contains("no data/ownership.toml") && none.contains("out Swords: not recorded"), "{none}");
    std::fs::write(env.root.join("data/ownership.toml"), "not = = toml").unwrap();
    env.fails(&args, "ownership.toml");
}

#[test]
fn engine_status_comes_last_and_is_not_a_reason() {
    let env = Env::new();
    let text = env.text(&["--deck", "alpha", "--swap", "Swords=>Path"]);
    let tail = &text[text.find("ENGINE STATUS OF THE INCOMING CARDS").expect("section")..];
    assert_eq!(
        tail,
        "ENGINE STATUS OF THE INCOMING CARDS\n  Engine status is not a reason for or against a card.\n  Path: no \
         engine data in this project\n"
    );
}

// ------------------------------------------------------------------------------------------------ errors

#[test]
fn every_error_is_a_message_and_no_report() {
    let env = Env::new();
    let a = ["--deck", "alpha"];
    let swap = |v: &[&'static str]| {
        let mut args = a.to_vec();
        for s in v {
            args.extend(["--swap", *s]);
        }
        args
    };
    env.fails(&["--deck", "nope"], "unknown deck 'nope'");
    env.fails(&[], "usage: cardgen census");
    env.fails(&["--deck", "alpha", "--frob"], "unknown argument");
    env.fails(&["--deck", "alpha", "--deck", "beta"], "given twice");
    for bad in ["Swords", "=>Path", "Swords=>", "Swords=>Path=>Wrath", "Swords->Path"] {
        env.fails(&swap(&[bad]), "malformed swap");
    }
    env.fails(&swap(&["Swords=>No Such Card"]), "unknown card 'No Such Card'");
    env.fails(&swap(&["Swords=>Shared"]), "ambiguous");
    env.fails(&swap(&["Swords=>Melded"]), "meld result");
    env.fails(&swap(&["Path=>Big Removal"]), "Path is not in deck alpha");
    env.fails(&swap(&["Cap=>Path"]), "Cap is a commander of alpha");
    env.fails(&swap(&["Swords=>Wrath"]), "Wrath is already in deck alpha");
    env.fails(&swap(&["Swords=>Cap"]), "Cap is already in deck alpha");
    env.fails(&swap(&["Swords=>Path", "Wrath=>Path"]), "Path is used twice");
    env.fails(&swap(&["Swords=>Path", "Swords=>Big Removal"]), "Swords is used twice");
    env.fails(&swap(&["Swords=>Swords"]), "Swords is used twice");
    for bad in ["0", "-1", "x", "1.5"] {
        env.fails(&["--deck", "alpha", "--seen", bad], "--seen");
    }
    env.fails(&["--deck", "alpha", "--seen", "25"], "more than the 24 cards");
    assert!(env.text(&["--deck", "alpha", "--seen", "24"]).contains("24 cards seen"));
}

#[test]
fn a_missing_or_stale_catalog_or_role_table_names_the_command() {
    let env = Env::new();
    let a = ["--deck", "alpha"];
    let table = env.knowledge().join("roles.json");
    std::fs::remove_file(&table).unwrap();
    env.fails(&a, "cardgen roles --rules");
    assert!(!table.exists(), "census never builds the table");
    env.build_roles();
    env.text(&a);
    // the catalog changed after the table was built
    let mut cards: Vec<Value> = catalog().into_iter().map(|c| c.0).collect();
    cards.push(rec("Newcomer", "Artifact", "{1}", 1.0, "", ""));
    env.write_catalog(&cards);
    env.fails(&a, "cardgen roles --rules");
    // a card of the deck is newer than the catalog
    let cards: Vec<Value> = catalog().into_iter().map(|c| c.0).filter(|c| c["name"] != "Swords").collect();
    env.write_catalog(&cards);
    let overrides = env.knowledge().join("roles_overrides.toml");
    std::fs::write(&overrides, "").unwrap();
    env.build_roles();
    env.fails(&a, "cardgen bulk-sync");
    std::fs::remove_file(env.knowledge().join("oracle.json")).unwrap();
    env.fails(&a, "cardgen bulk-sync");
}

#[test]
fn the_binary_exits_non_zero_without_a_partial_report() {
    let env = Env::new();
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_cardgen"))
            .arg("--root")
            .arg(&env.root)
            .arg("census")
            .args(args)
            .arg("--data-dir")
            .arg(env.knowledge())
            .output()
            .unwrap()
    };
    let good = run(&["--deck", "alpha"]);
    assert!(good.status.success(), "{}", String::from_utf8_lossy(&good.stderr));
    assert!(String::from_utf8_lossy(&good.stdout).starts_with("CENSUS alpha"));
    let bad = run(&["--deck", "alpha", "--swap", "Swords=>No Such Card"]);
    assert!(!bad.status.success());
    assert!(bad.stdout.is_empty());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unknown card"));
}

// ------------------------------------------------------------------------------------------------ how a search is read

/// An env whose deck `alpha` is commanded by `boss`; its library is one tutor per text (`Tutor 0`, `Tutor 1`, ...) and
/// the targets, each a removal card. `spare` cards are only in the catalog.
fn searching(boss: Value, texts: &[&str], targets: &[Value], spare: &[Value]) -> Env {
    let env = Env::new();
    let tutors: Vec<Value> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| rec(&format!("Tutor {i}"), "Sorcery", "{1}{U}", 2.0, "U", text))
        .collect();
    let cards: Vec<Value> = [boss.clone()].iter().chain(&tutors).chain(targets).chain(spare).cloned().collect();
    env.write_catalog(&cards);
    let roles = |c: &Value, roles: &str| format!("[[card]]\nname = {}\nroles = {roles}\nnote = \"test\"\n", c["name"]);
    let overrides: String = std::iter::once(roles(&boss, "[\"tutor\"]"))
        .chain(tutors.iter().map(|c| roles(c, "[\"tutor\"]")))
        .chain(targets.iter().map(|c| roles(c, "[\"removal\"]")))
        .chain(spare.iter().map(|c| roles(c, "[]")))
        .collect();
    std::fs::write(env.knowledge().join("roles_overrides.toml"), overrides).unwrap();
    env.build_roles();
    let names: Vec<&Value> = std::iter::once(&boss).chain(&tutors).chain(targets).map(|c| &c["name"]).collect();
    let deck = json!({"key": "alpha", "commander": boss["name"], "ident": "WUBRG", "tiers": ["t3"], "cards": names});
    std::fs::write(env.root.join("data/decks.json"), json!({"mine": [deck], "pool": []}).to_string()).unwrap();
    env
}

fn boss(text: &str) -> Value {
    rec("Boss", "Legendary Creature — Human", "{W}{U}{B}{R}{G}", 5.0, "WUBRG", text)
}

fn removal_row(env: &Env) -> Value {
    row(&env.json(&["--deck", "alpha", "--seen", "1"])["census"], "roles", "removal").clone()
}

fn find(what: &str) -> String {
    format!("Search your library for {what}, reveal it, put it into your hand, then shuffle.")
}

/// (search, the target's type line, mana value, whether it is found, whether it is listed as not read)
#[test]
fn a_search_is_read_whole_or_listed_apart() {
    let cases: [(&str, &str, f64, bool, bool); 17] = [
        ("a creature card named Halvar, God of Battle", "Creature — God", 4.0, true, false),
        ("a card named Halvar, God of Battle or an Equipment card", "Creature — God", 4.0, true, false),
        ("a card named Grizzly or Halvar, God of Battle", "Creature — God", 4.0, true, false),
        ("a card named Nobody at All", "Creature — God", 4.0, false, true),
        ("a basic land card and a creature card", "Creature — God", 4.0, true, false),
        ("a creature card and a card with flash", "Artifact", 4.0, false, true),
        ("a card with mana value less than the Boss's power", "Creature — God", 4.0, true, false),
        ("a creature card with mana value X or less", "Creature — God", 9.0, true, false),
        ("a creature card with mana value 3 and a different name", "Creature — God", 3.0, false, true),
        (
            "an Aura card with mana value less than or equal to that Aura and with a different name",
            "Artifact",
            1.0,
            false,
            true,
        ),
        ("a creature card not named Tiamat", "Creature — God", 4.0, false, true),
        ("a creature card you own", "Creature — God", 4.0, false, true),
        ("a basic, Sphere, or Locus land card", "Land — Sphere", 0.0, true, false),
        ("a basic, Sphere, or Locus land card", "Basic Land — Island", 0.0, true, false),
        ("a basic, Sphere, or Locus land card", "Land — Gate", 0.0, false, false),
        ("a white or blue legendary creature card", "Creature — God", 4.0, false, true),
        ("a number of basic land cards equal to the difference", "Basic Land — Island", 0.0, true, false),
    ];
    let spare = [
        rec("Halvar, God of Battle", "Legendary Creature — God", "", 4.0, "", ""),
        rec("Grizzly", "Creature — Bear", "", 2.0, "", ""),
        // the subtypes of the catalog are the words a search can name
        rec("Words", "Land — Sphere Locus Gate Island", "", 0.0, "", ""),
        rec("Blade", "Artifact — Equipment", "", 1.0, "", ""),
    ];
    for (what, type_line, value, found, unread) in cases {
        let target = rec("Target", type_line, "", value, "", "");
        // a named card is one card: the target takes the name of the spare it replaces
        let (target, spare) = match (what.contains("named Halvar") || what.contains("or Halvar"), type_line) {
            (true, _) => (with(target, "name", json!("Halvar, God of Battle")), spare[1..].to_vec()),
            _ => (target, spare.to_vec()),
        };
        let r = removal_row(&searching(boss(""), &[&find(what)], &[target], &spare));
        let has = |k: &str| strings(&r[k]).contains(&"Tutor 0");
        assert_eq!((has("tutor_cards"), has("tutor_cards_not_read")), (found, unread), "{what}: {r}");
    }
}

#[test]
fn a_tutor_that_fills_the_graveyard_is_marked_and_still_counted() {
    let texts = [
        "Search your library for a card, put that card into your graveyard, then shuffle.",
        "Search your library for up to three creature cards, put them into your graveyard, then shuffle.",
        "Search your library for two cards. Put one into your hand and the other into your graveyard. Then shuffle.",
        "Search your library for a creature card, put it onto the battlefield, then shuffle.",
    ];
    let target = rec("Bear", "Creature — Bear", "{1}{U}", 2.0, "U", "");
    let env = searching(boss(&texts[0]), &texts, &[target], &[rec("Path", "Instant", "{W}", 1.0, "W", "")]);
    let r = removal_row(&env);
    assert_eq!(r["tutors"], 4, "{r}");
    assert_eq!(strings(&r["tutor_cards_to_graveyard"]), ["Tutor 0", "Tutor 1", "Boss"]);
    let text = env.text(&["--deck", "alpha", "--seen", "1"]);
    assert!(text.contains("tutors that put it into the graveyard: Tutor 0; Tutor 1; Boss"), "{text}");
}

#[test]
fn a_commander_whose_search_is_not_read_is_listed() {
    let target = rec("Bear", "Creature — Bear", "{1}{U}", 2.0, "U", "");
    let env = searching(boss(&find("a card that shares a color with this creature")), &[], &[target], &[]);
    let r = removal_row(&env);
    assert_eq!(strings(&r["commander_tutors_not_read"]), ["Boss"], "{r}");
    assert_eq!(r["commander_tutors"], json!([]));
    let text = env.text(&["--deck", "alpha", "--seen", "1"]);
    assert!(text.contains("commander whose limit was not read: Boss"), "{text}");
}

#[test]
fn colourless_symbols_are_counted_with_the_pips() {
    let thought = rec("Thought", "Instant", "{2}{C}{C}", 4.0, "", "");
    let env = searching(boss(""), &[], &[thought], &[rec("Path", "Instant", "{W}", 1.0, "W", "")]);
    let j = env.json(&["--deck", "alpha", "--seen", "1"]);
    assert_eq!(j["census"]["pips"]["C"], 2);
    let swap = ["--deck", "alpha", "--seen", "1", "--swap", "Thought=>Path"];
    let j = env.json(&swap);
    assert_eq!(
        (&j["before"]["pips"]["C"], &j["after"]["pips"]["C"], &j["change"]["pips"]["C"]),
        (&json!(2), &json!(0), &json!(-2))
    );
    let text = env.text(&swap);
    assert!(text.contains("{C} 2 -> 0 (-2)"), "{text}");
}

// ------------------------------------------------------------------------------------------------ the real decks

/// Every deck of `mine` with the real catalog. The role table is built in a scratch directory, so the test does not
/// depend on the age of the stored one and writes nothing outside it.
#[test]
#[ignore = "needs data/knowledge/oracle.json (run cardgen bulk-sync)"]
fn every_deck_of_mine_has_a_census() {
    let project = Project::new(repo());
    let source = cardgen::knowledge::knowledge_dir(&project, None).unwrap_or_else(|e| panic!("{e}"));
    let dir = std::env::temp_dir().join(format!("census-real-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(source.join("oracle.json"), dir.join("oracle.json")).unwrap();
    for f in ["roles.toml", "roles_overrides.toml"] {
        std::fs::copy(project.data("knowledge").join(f), dir.join(f)).unwrap();
    }
    build_roles(&project, &dir);
    let decks: Value = serde_json::from_str(&std::fs::read_to_string(project.data("decks.json")).unwrap()).unwrap();
    let run = |args: &[&str]| {
        let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        a.extend(["--data-dir".into(), dir.display().to_string()]);
        census::command(&project, &a).unwrap_or_else(|e| panic!("census {args:?}: {e}"))
    };
    let mine = decks["mine"].as_array().unwrap();
    assert!(!mine.is_empty());
    for d in mine {
        let key = d["key"].as_str().unwrap();
        let j: Value = serde_json::from_str(&run(&["--deck", key, "--json"])).unwrap();
        let c = &j["census"];
        let n = |v: &Value| v.as_u64().unwrap() as usize;
        assert_eq!(n(&c["deck_size"]), d["cards"].as_array().unwrap().len(), "{key}");
        assert_eq!(n(&c["library"]) + j["commanders"].as_array().unwrap().len(), n(&c["deck_size"]), "{key}");
        assert_eq!(n(&c["lands"]) + n(&c["nonlands"]), n(&c["library"]), "{key}");
        let curve: usize = c["mana_value"].as_object().unwrap().values().map(n).sum();
        assert_eq!(curve, n(&c["nonlands"]), "{key}");
        assert_eq!(c["outside_identity"], json!([]), "{key}");
        assert!(run(&["--deck", key]).contains("MANA"), "{key}");
    }
    // a card with no engine record: the first colourless legal card the engine has never seen
    let index = cardgen::knowledge::Index::load(&dir.join("oracle.json")).unwrap();
    let engine = cardgen::facts::engine_facts(&project, &index).unwrap();
    let unknown = (0..index.cards.len() as u32)
        .find(|&i| {
            let c = &index.cards[i as usize];
            c.ident == 0
                && c.legal == cardgen::knowledge::Legal::Legal
                && !c.is_meld()
                && index.lookup(&c.raw.name).len() == 1
                && cardgen::roles::is_deck_card(c)
                && !engine.status.contains_key(&i)
        })
        .expect("a card with no engine record");
    let name = index.cards[unknown as usize].raw.name.clone();
    let deck = &mine[0];
    let key = deck["key"].as_str().unwrap();
    let out = deck["cards"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|c| *c != deck["commander"].as_str().unwrap() && deck["commander2"].as_str() != Some(c));
    let swap = format!("{}=>{name}", out.unwrap());
    let text = run(&["--deck", key, "--swap", &swap]);
    assert!(text.contains(&format!("{name}: no engine record (status unknown)")), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}
