//! Second adversarial pass on `cardgen census`, by an independent reviewer: how a tutor's search is read after the fixes
//! of the first review. Every catalog here is hand-built, with Oracle text copied from the real cards the names point to.
//! Nothing uses the network.
//!
//! The tests named `defect_*` state what the report's own text promises, or what the rules of the game say. They fail
//! while the defect is there.

use cardgen::census;
use cardgen::data::Project;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

type Entry = (Value, &'static [&'static str]);

fn card(name: &str, type_line: &str, cost: &str, cmc: f64, colours: &str, text: &str) -> Value {
    let letters: Vec<String> = colours.chars().map(String::from).collect();
    json!({
        "name": name, "mana_cost": cost, "cmc": cmc, "type_line": type_line, "oracle_text": text,
        "colors": letters, "color_identity": letters, "keywords": [], "layout": "normal", "game_changer": false,
        "legalities": {"commander": "legal"}, "oracle_id": format!("adv2-{name}"), "released_at": "2026-01-01",
        "set": "tst", "rarity": "common", "reserved": false
    })
}

/// a card of two faces, (name, type line, cost, colours) each; as in the catalog, a transform or modal card has its
/// colours on the faces only and any other layout has them on the card (`whole`)
fn faces(layout: &str, a: [&str; 4], b: [&str; 4], cmc: f64, whole: &str) -> Value {
    let letters = |s: &str| s.chars().map(String::from).collect::<Vec<_>>();
    let on_faces = matches!(layout, "transform" | "modal_dfc");
    let face = |f: [&str; 4]| {
        let mut v = json!({"name": f[0], "type_line": f[1], "mana_cost": f[2], "oracle_text": ""});
        if on_faces {
            v["colors"] = json!(letters(f[3]));
        }
        v
    };
    let mut c = card(&format!("{} // {}", a[0], b[0]), &format!("{} // {}", a[1], b[1]), "", cmc, whole, "");
    if on_faces {
        c.as_object_mut().unwrap().remove("colors");
    }
    c["layout"] = json!(layout);
    c["card_faces"] = json!([face(a), face(b)]);
    c
}

struct Env {
    root: PathBuf,
}

impl Env {
    /// `deck` is the library of the deck `adv`, commanded by `boss`; `spare` cards are only in the catalog
    fn new(boss: Entry, deck: &[Entry], spare: &[Entry]) -> Env {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let env = Env { root: std::env::temp_dir().join(format!("census-adv2-{}-{n}", std::process::id())) };
        std::fs::create_dir_all(env.knowledge()).unwrap();
        let rules = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/knowledge/roles.toml");
        std::fs::copy(rules, env.knowledge().join("roles.toml")).unwrap();
        let name = |c: &Entry| c.0["name"].as_str().unwrap().to_string();
        let cards: BTreeMap<String, &Entry> =
            std::iter::once(&boss).chain(deck).chain(spare).map(|c| (name(c), c)).collect();
        let meta = json!({"schema": 1, "bulk_updated_at": "2026-12-20T09:00:00+00:00", "download_uri": "x",
            "synced": "x", "count": cards.len()});
        let list: Vec<&Value> = cards.values().map(|c| &c.0).collect();
        std::fs::write(env.knowledge().join("oracle.json"), json!({"meta": meta, "cards": list}).to_string()).unwrap();
        let overrides: String = cards
            .iter()
            .map(|(n, c)| format!("[[card]]\nname = {}\nroles = {}\nnote = \"test\"\n", json!(n), json!(c.1)))
            .collect();
        std::fs::write(env.knowledge().join("roles_overrides.toml"), overrides).unwrap();
        let args = ["--rules", "--data-dir", env.knowledge().to_str().unwrap()].map(String::from);
        cardgen::roles::command(&Project::new(&env.root), &args).unwrap_or_else(|e| panic!("roles --rules: {e}"));
        let names: Vec<String> = deck.iter().chain([&boss]).map(name).collect();
        let deck = json!({"key": "adv", "commander": name(&boss), "ident": "WUBRG", "tiers": ["t4"], "cards": names});
        std::fs::write(env.root.join("data/decks.json"), json!({"mine": [deck], "pool": []}).to_string()).unwrap();
        env
    }

    fn knowledge(&self) -> PathBuf {
        self.root.join("data/knowledge")
    }

    fn text(&self, args: &[&str]) -> String {
        let dir = self.knowledge().display().to_string();
        let all: Vec<String> =
            ["--deck", "adv", "--seen", "1", "--data-dir", &dir].iter().chain(args).map(|s| s.to_string()).collect();
        census::command(&Project::new(&self.root), &all).unwrap_or_else(|e| panic!("census {args:?}: {e}"))
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.text(&[args, &["--json"]].concat())).unwrap()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn boss() -> Entry {
    (card("Boss", "Legendary Creature — Human", "{W}{U}{B}{R}{G}", 5.0, "WUBRG", ""), &[])
}

/// cards whose subtypes and names a search can use
fn spare() -> Vec<Entry> {
    vec![
        (card("Words", "Creature — Elf Goblin Dragon God", "{9}", 9.0, "", ""), &[]),
        (card("More Words", "Artifact — Equipment Vehicle", "{9}", 9.0, "", ""), &[]),
        (card("Fire", "Sorcery", "{R}", 1.0, "R", ""), &[]),
    ]
}

fn removal(side: &Value) -> Value {
    side["roles"].as_array().unwrap().iter().find(|r| r["role"] == "removal").unwrap().clone()
}

fn has(row: &Value, key: &str, name: &str) -> bool {
    row[key].as_array().unwrap().contains(&json!(name))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Reach {
    Finds,
    NotRead,
    CannotFind,
}
use Reach::*;

/// the removal row of a library of one tutor (`Seeker`, with this text) and one target
fn seek(text: &str, target: &Value) -> Value {
    let seeker = (card("Seeker", "Sorcery", "{1}{U}", 2.0, "U", text), &["tutor"][..]);
    let env = Env::new(boss(), &[seeker, (target.clone(), &["removal"])], &spare());
    removal(&env.json(&[])["census"])
}

fn reach(text: &str, target: &Value) -> Reach {
    let r = seek(text, target);
    match (has(&r, "tutor_cards", "Seeker"), has(&r, "tutor_cards_not_read", "Seeker")) {
        (true, false) => Finds,
        (false, true) => NotRead,
        (false, false) => CannotFind,
        (true, true) => panic!("both: {r}"),
    }
}

fn find(what: &str) -> String {
    format!("Search your library for {what}, reveal it, put it into your hand, then shuffle.")
}

// ------------------------------------------------------------------------------------------------ defects

/// Firemind's Foresight finds an instant of mana value 3, one of 2 and one of 1. Only the first is read, and the other
/// two are dropped without the card being listed as not read.
#[test]
fn defect_a_search_that_is_repeated_is_not_dropped_silently() {
    let foresight = "Search your library for an instant card with mana value 3, reveal it, and put it into your hand. \
                     Then repeat this process for instant cards with mana values 2 and 1. Then shuffle.";
    let instant = |v: f64| card("Target", "Instant", &format!("{{{v}}}"), v, "", "");
    assert_eq!(reach(foresight, &instant(3.0)), Finds);
    let got = [reach(foresight, &instant(2.0)), reach(foresight, &instant(1.0))];
    assert!(!got.contains(&CannotFind), "mana values 2 and 1: {got:?}, expected found or not read");
}

/// Lotuslight Dancers puts all it finds into the graveyard, but in a second sentence, so it is not marked. The report
/// says that such a tutor is "counted and marked".
#[test]
fn defect_a_graveyard_named_in_the_next_sentence_is_marked() {
    let dancers = "Lifelink\nWhen this creature enters, search your library for a black card, a green card, and a blue \
                   card. Put those cards into your graveyard, then shuffle.";
    let r = seek(dancers, &card("Target", "Instant", "{B}", 1.0, "B", ""));
    assert!(has(&r, "tutor_cards", "Seeker"), "{r}");
    assert!(has(&r, "tutor_cards_to_graveyard", "Seeker"), "{r}");
}

/// Rule 702.73a: a card with changeling is every creature type, in a library too
#[test]
fn defect_a_subtype_search_finds_a_changeling() {
    let mut outcast = card(
        "Changeling Outcast",
        "Creature — Shapeshifter",
        "{B}",
        1.0,
        "B",
        "Changeling (This card is every creature type.)",
    );
    outcast["keywords"] = json!(["Changeling"]);
    assert_ne!(reach(&find("a Goblin card"), &outcast), CannotFind);
}

// ------------------------------------------------------------------------------------------------ what holds

#[test]
fn wording_that_could_mislead_the_reader() {
    let creature = |v: f64| card("Target", "Creature — Bear", "{G}", v, "G", "");
    let legend = card("Target", "Legendary Creature — God", "{W}", 1.0, "W", "");
    let artifact = card("Target", "Artifact", "{4}", 4.0, "", "");
    let blue_sorcery = card("Target", "Sorcery", "{U}", 1.0, "U", "");
    let cases: [(&str, &Value, Reach); 16] = [
        // a name that is only partly in the catalog (`Fire` is) is not that shorter name
        ("a card named Fire Covenant", &creature(1.0), NotRead),
        ("a card named Fire or Target", &creature(1.0), Finds),
        ("a card named Fire", &creature(1.0), CannotFind),
        ("a card named Fire and a creature card", &creature(1.0), Finds),
        // a lower limit that is variable, or a limit of another kind
        ("a creature card with mana value X or greater", &creature(1.0), NotRead),
        ("any number of creature cards with total mana value 6 or less", &creature(1.0), NotRead),
        ("a creature card with power 2 or less", &creature(1.0), NotRead),
        // each card of a search keeps its own limit
        ("a God card or a creature card with mana value 1 or less", &creature(1.0), Finds),
        ("a God card or a creature card with mana value 1 or less", &creature(2.0), CannotFind),
        ("an artifact card with mana value 4 or 5", &artifact, Finds),
        // adjectives
        ("a blue instant and/or sorcery card", &blue_sorcery, Finds),
        ("a red instant and/or sorcery card", &blue_sorcery, CannotFind),
        ("a legendary artifact or creature card", &legend, Finds),
        ("a nonlegendary creature card", &legend, CannotFind),
        ("a red or white creature card", &creature(1.0), CannotFind),
        ("a red or white creature card", &legend, Finds),
    ];
    for (what, target, want) in cases {
        assert_eq!(reach(&find(what), target), want, "{what}: {target}");
    }
}

#[test]
fn faces_of_a_card_in_a_library() {
    let modal = faces("modal_dfc", ["Front", "Creature — Elf", "{G}", "G"], ["Back", "Sorcery", "{U}", "U"], 1.0, "");
    let turned = faces("transform", ["Day", "Artifact", "{2}", ""], ["Night", "Creature — God", "", "R"], 2.0, "");
    let split = faces("split", ["Left", "Instant", "{1}", ""], ["Right", "Sorcery", "{U}", "U"], 2.0, "U");
    let cases = [
        ("a green card", &modal, Finds),
        ("a blue card", &modal, CannotFind),
        ("a sorcery card", &modal, CannotFind),
        ("a card named Back", &modal, CannotFind),
        ("a red card", &turned, CannotFind),
        ("a God card", &turned, CannotFind),
        ("a card named Right", &split, Finds),
        ("a card named Left", &split, Finds),
        ("a blue instant card", &split, Finds),
        ("a sorcery card with mana value 2", &split, Finds),
        ("a card with mana value 1", &split, CannotFind),
        ("an artifact card with mana cost {0} or {1}", &split, CannotFind),
    ];
    for (what, target, want) in cases {
        assert_eq!(reach(&find(what), target), want, "{what}: {}", target["name"]);
    }
}

/// two searches of one sentence, and of one card, each with its own destination
#[test]
fn several_searches_keep_their_own_limits() {
    let two = "Search your library for a creature card, reveal it, then search your library for an artifact card, put \
               it into your hand, then shuffle.";
    let target = |t: &str| card("Target", t, "{1}", 1.0, "", "");
    assert_eq!(reach(two, &target("Creature — Bear")), Finds);
    assert_eq!(reach(two, &target("Artifact")), Finds);
    assert_eq!(reach(two, &target("Enchantment")), CannotFind);
    let modes = "Search your library for a creature card, put it into your graveyard, then shuffle.\n\
                 Search your library for an artifact card, put it into your hand, then shuffle.";
    let marked = |t: &str| has(&seek(modes, &target(t)), "tutor_cards_to_graveyard", "Seeker");
    assert!(marked("Creature — Bear"));
    assert!(!marked("Artifact"), "found only by the search that puts it into the hand");
    assert!(!marked("Artifact Creature — Bear"), "one of its searches does not use the graveyard");
}

/// the graveyard mark, the unread commander and the {C} symbols over a swap, in the text and in the JSON
#[test]
fn new_fields_over_a_swap() {
    let commander = card(
        "Boss",
        "Legendary Creature — Human",
        "{C}",
        1.0,
        "",
        "Search your library for a card that shares a color with this creature, reveal it, then shuffle.",
    );
    let entomb = "Search your library for a card, put that card into your graveyard, then shuffle.";
    let deck: [Entry; 3] = [
        (card("Entomb", "Instant", "{B}", 1.0, "B", entomb), &["tutor"]),
        (card("Bolt", "Instant", "{R}", 1.0, "R", ""), &["removal"]),
        (card("Rock", "Artifact", "{1}", 1.0, "", ""), &[]),
    ];
    let thought: Entry = (card("Thought", "Instant", "{2}{C}{C/W}", 4.0, "W", ""), &["removal"]);
    let grand: Entry = (card("Grand", "Sorcery", "{1}{B}", 2.0, "B", &find("a card")), &["tutor"]);
    let env = Env::new((commander, &["tutor"]), &deck, &[thought, grand]);
    let alone = env.json(&[]);
    assert_eq!(alone["census"]["pips"].get("C"), None, "a commander's cost is not in the pips");
    let args = ["--swap", "Rock=>Thought", "--swap", "Entomb=>Grand"];
    let j = env.json(&args);
    let of = |side: &str| (removal(&j[side])["tutor_cards_to_graveyard"].clone(), j[side]["pips"]["C"].clone());
    assert_eq!(of("before"), (json!(["Entomb"]), json!(0)));
    assert_eq!(of("after"), (json!([]), json!(2)));
    assert_eq!(of("change"), (json!({"added": [], "removed": ["Entomb"]}), json!(2)));
    assert_eq!(removal(&j["after"])["commander_tutors_not_read"], json!(["Boss"]));
    let text = env.text(&args);
    let mark = "      tutors that put it into the graveyard: Entomb\n        leaves: Entomb\n";
    for want in [mark, "      commander whose limit was not read: Boss\n", "{C} 0 -> 2 (+2)"] {
        assert!(text.contains(want), "{want}\n{text}");
    }
}

// ------------------------------------------------------------------------- the limits of the three fixes above

/// a changeling is every creature type, and no other subtype
#[test]
fn a_changeling_is_not_an_equipment_or_a_basic_land() {
    let mut outcast = card("Changeling Outcast", "Creature — Shapeshifter", "{B}", 1.0, "B", "Changeling");
    outcast["keywords"] = json!(["Changeling"]);
    for what in ["an Equipment card", "an Aura card", "a Forest card"] {
        assert_ne!(reach(&find(what), &outcast), Finds, "{what}");
    }
}

/// one card to the hand and the other to the graveyard (Final Parting) is not a graveyard tutor
#[test]
fn a_next_sentence_that_names_the_hand_too_is_not_marked() {
    let parting =
        "Search your library for two cards. Put one into your hand and the other into your graveyard. Then shuffle.";
    let r = seek(parting, &card("Target", "Instant", "{B}", 1.0, "B", ""));
    assert!(has(&r, "tutor_cards", "Seeker"), "{r}");
    assert!(!has(&r, "tutor_cards_to_graveyard", "Seeker"), "{r}");
}
