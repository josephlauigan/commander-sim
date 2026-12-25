//! Second reading of the 177 cards the first audit called clean, by an independent reviewer. Every expectation is the
//! card's Oracle text in data/scryfall_cache.json (`says` checks the clause is still printed there). An open fault is
//! ignored with its reason and fails when it is run; the tests without `ignore` are clauses that were doubted and hold.

use sim_core::ai::brain;
use sim_core::cards::Colors;
use sim_core::control::Answer;
use sim_core::engine::zones::{self, Tokens};
use sim_core::engine::{mana, stack, turn};
use sim_core::human::script::ScriptHuman;
use sim_core::human::{human, mana as human_mana};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game_of(p: &str, q: &str) -> Game {
    let mut g = table(&[p, q]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    for s in [P, Q] {
        let lib = card(&g, "Island");
        g.player_mut(s).library = vec![lib; 30];
        g.player_mut(s).hand.clear();
    }
    g.active = Some(P);
    g
}

/// P is five colours (Arzakon), Q is Kraum and Tymna
fn game() -> Game {
    game_of("arzakon", "kraum-tymna-blue-breach-midrange")
}

fn says(name: &str, clause: &str) {
    static CACHE: OnceLock<serde_json::Value> = OnceLock::new();
    let c = CACHE.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    });
    let text = c[name.to_lowercase()]["oracle_text"].as_str().unwrap_or_else(|| panic!("no text for {name}"));
    assert!(text.contains(clause), "{name} prints {text:?}, not {clause:?}");
}

/// a person at seat s who passes priority, says yes and picks the first choice holding `want` (else the first)
fn person(g: &mut Game, s: PlayerId, want: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| !want.is_empty() && c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(s, h.clone());
    h
}

/// a person at seat s who, the first time they get priority, casts the only card in their hand at the target `want`
fn responder(g: &mut Game, s: PlayerId, want: &'static str) -> Arc<ScriptHuman> {
    let mut done = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            let first = !std::mem::replace(&mut done, true);
            Answer::Action(if first {
                serde_json::json!({"do":"cast","card":0})
            } else {
                serde_json::json!({"do":"pass"})
            })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(s, h.clone());
    h
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    use sim_core::engine::pool::Kind;
    for c in mana.chars() {
        let k = match c {
            'W' => Kind::W,
            'U' => Kind::U,
            'B' => Kind::B,
            'R' => Kind::R,
            'G' => Kind::G,
            _ => Kind::C,
        };
        g.player_mut(p).pool.add(c, 1);
        g.player_mut(p).mana.add(k, 1);
    }
}

fn elk(g: &mut Game, m: PermId) {
    sim_core::impls::rules::transform_away(g, m, "elk").unwrap();
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs; // the last is the top
}

fn labels(g: &mut Game, p: PlayerId, m: PermId) -> Vec<String> {
    human::abilities_of(g, p, m).unwrap().into_iter().map(|x| x.0).collect()
}

fn options(g: &mut Game, p: PlayerId) -> Vec<String> {
    brain::main_options(g, p, false).unwrap().into_iter().map(|o| o.label).collect()
}

fn cast_ai(g: &mut Game, p: PlayerId, name: &str) {
    let c = hand(g, p, &[name])[0];
    assert!(brain::do_cast(g, p, c, None).unwrap(), "the AI casts {name}");
    stack::settle_stack(g).unwrap();
}

fn cast_person(g: &mut Game, p: PlayerId, name: &str) {
    let c = hand(g, p, &[name])[0];
    assert_eq!(human::cast(g, p, c, "hand").unwrap(), None, "the person casts {name}");
    stack::settle_stack(g).unwrap();
}

// ================================================================== a permanent that lost its abilities
/// the mana permanents among the 177 that an Oko or a Kenrith's Transformation can turn into an Elk
const MANA: [&str; 33] = [
    "Arcane Signet",
    "Birds of Paradise",
    "Elvish Archdruid",
    "Elvish Mystic",
    "Faeburrow Elder",
    "Fyndhorn Elves",
    "Hedron Archive",
    "Ignoble Hierarch",
    "Llanowar Elves",
    "Mana Crypt",
    "Metalworker",
    "Mind Stone",
    "Mox Diamond",
    "Mox Opal",
    "Noble Hierarch",
    "Paradise Druid",
    "Priest of Titania",
    "Relic of Sauron",
    "Sol Ring",
    "Talisman of Conviction",
    "Talisman of Curiosity",
    "Talisman of Dominance",
    "Talisman of Hierarchy",
    "Talisman of Progress",
    "Talisman of Unity",
    "The Mightstone and Weakstone",
    "Thought Vessel",
    "Thran Dynamo",
    "Ur-Golem's Eye",
    "Worn Powerstone",
    "Solemn Simulacrum",
    "Wurmcoil Engine",
    "Steel Hellkite",
];

fn elk_mana(human: bool) -> Vec<&'static str> {
    MANA.into_iter()
        .filter(|name| {
            let mut g = game();
            if human {
                person(&mut g, P, "");
            }
            hand(&mut g, P, &["Sol Ring", "Sol Ring", "Badlands"]);
            let m = perm(&mut g, P, name);
            g.perm_mut(m).tapped = false;
            elk(&mut g, m);
            if human { !human_mana::sources(&g, P).is_empty() } else { mana::total_mana(&g, P, false) > 0 }
        })
        .collect()
}

#[test]
#[ignore = "card-text: 28 mana permanents that lost all abilities still make mana for the AI, open"]
fn elk_makes_no_mana_ai() {
    assert_eq!(elk_mana(false), Vec::<&str>::new(), "these lost all abilities and still make mana for the AI");
}

#[test]
#[ignore = "card-text: 28 mana permanents that lost all abilities still make mana for a person, open"]
fn elk_makes_no_mana_person() {
    assert_eq!(elk_mana(true), Vec::<&str>::new(), "these lost all abilities and still make mana for a person");
}

#[test]
#[ignore = "card-text: seven cost reducers that lost all abilities still reduce costs, open"]
fn elk_reduces_no_cost() {
    let mut bad = vec![];
    for (name, spell) in [
        ("Etherium Sculptor", "Sol Ring"),
        ("Foundry Inspector", "Sol Ring"),
        ("Dragonlord's Servant", "Thundermaw Hellkite"),
        ("Dragonspeaker Shaman", "Thundermaw Hellkite"),
        ("Jet Medallion", "Ophiomancer"),
        ("Pearl Medallion", "Test of Endurance"),
        ("Sapphire Medallion", "Fact or Fiction"),
        ("Mycosynth Golem", "Metalworker"),
        ("Defense Grid", "Sol Ring"),
    ] {
        let mut g = game();
        if name == "Defense Grid" {
            g.active = Some(Q);
        }
        let c = card(&g, spell);
        let full = mana::cost_of(&g, P, c).0;
        let m = perm(&mut g, P, name);
        assert_ne!(mana::cost_of(&g, P, c).0, full, "{name} changes the cost while it has its abilities");
        elk(&mut g, m);
        if mana::cost_of(&g, P, c).0 != full {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these lost all abilities and still change costs");
}

#[test]
#[ignore = "card-text: Bitterbloom Bearer and Smaug still trigger in the upkeep after losing all abilities, open"]
fn elk_has_no_upkeep_trigger() {
    let mut bad = vec![];
    for name in ["Bitterbloom Bearer", "Smaug the Magnificent", "Ophiomancer", "Mana Crypt", "Karn, Legacy Reforged"] {
        let mut g = game();
        let m = perm(&mut g, P, name);
        elk(&mut g, m);
        let (life, n) = (g.player(P).life, g.player(P).perms.len());
        let before = mana::total_mana(&g, P, false);
        for _ in 0..12 {
            turn::upkeep(&mut g, P).unwrap();
        }
        let x = g.player(P);
        if x.life != life || x.perms.len() != n || x.treasures > 0 || mana::total_mana(&g, P, false) != before {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these lost all abilities and still trigger in the upkeep");
}

#[test]
#[ignore = "card-text: five cards still trigger after losing all abilities, open"]
fn elk_has_no_other_trigger() {
    let mut bad = vec![];
    let mut g = game();
    let m = perm(&mut g, P, "Elas il-Kor, Sadistic Pilgrim");
    elk(&mut g, m);
    let life = g.player(P).life;
    token(&mut g, P, 1);
    if g.player(P).life != life {
        bad.push("Elas il-Kor, Sadistic Pilgrim");
    }
    let mut g = game();
    let m = perm(&mut g, P, "Archangel of Thune");
    elk(&mut g, m);
    sim_core::engine::life::gain(&mut g, P, 1).unwrap();
    if g.perm(m).plus != 0 {
        bad.push("Archangel of Thune");
    }
    let mut g = game();
    let m = perm(&mut g, P, "Tireless Tracker");
    elk(&mut g, m);
    let c = card(&g, "Forest");
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    if g.player(P).clues != 0 {
        bad.push("Tireless Tracker");
    }
    let mut g = game();
    let m = perm(&mut g, P, "Icetill Explorer");
    elk(&mut g, m);
    let c = card(&g, "Forest");
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    if !g.player(P).gy.is_empty() {
        bad.push("Icetill Explorer (landfall)");
    }
    if sim_core::cardcode::extra_lands(&g, P) != 0 {
        bad.push("Icetill Explorer (additional land)");
    }
    if sim_core::cardcode::lands_from_gy(&g, P) {
        bad.push("Icetill Explorer (graveyard)");
    }
    let mut g = game();
    let m = perm(&mut g, P, "Solemn Simulacrum");
    elk(&mut g, m);
    let n = g.player(P).hand.len();
    zones::die(&mut g, m, "destroy").unwrap();
    if g.player(P).hand.len() != n {
        bad.push("Solemn Simulacrum");
    }
    let mut g = game();
    let m = perm(&mut g, P, "Wurmcoil Engine");
    elk(&mut g, m);
    zones::die(&mut g, m, "destroy").unwrap();
    if !g.player(P).perms.is_empty() {
        bad.push("Wurmcoil Engine");
    }
    assert_eq!(bad, Vec::<&str>::new(), "these lost all abilities and still trigger or apply");
}

#[test]
#[ignore = "card-text: a person may activate 13 permanents that lost all abilities, open"]
fn elk_offers_no_ability() {
    let mut bad = vec![];
    for name in [
        "Captain Sisay",
        "Collector's Vault",
        "Conqueror's Flail",
        "Endless Atlas",
        "Garth One-Eye",
        "Hedron Archive",
        "Lathliss, Dragon Queen",
        "Mind Stone",
        "Planar Bridge",
        "Planar Portal",
        "Quicksilver Amulet",
        "Relic of Sauron",
        "Scourge of Valkas",
        "Steel Hellkite",
        "Wayfarer's Bauble",
    ] {
        let mut g = game();
        person(&mut g, P, "");
        let m = perm(&mut g, P, name);
        assert!(!labels(&mut g, P, m).is_empty(), "{name} offers its ability while it has it");
        elk(&mut g, m);
        if !labels(&mut g, P, m).is_empty() {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these lost all abilities and a person may still activate them");
}

#[test]
#[ignore = "card-text: the AI may activate six permanents that lost all abilities, open"]
fn elk_ability_is_not_an_ai_option() {
    let mut bad = vec![];
    for name in [
        "Captain Sisay",
        "Collector's Vault",
        "Conqueror's Flail",
        "Endless Atlas",
        "Garth One-Eye",
        "Hedron Archive",
        "Lathliss, Dragon Queen",
        "Mind Stone",
        "Planar Bridge",
        "Planar Portal",
        "Quicksilver Amulet",
        "Relic of Sauron",
        "Wayfarer's Bauble",
    ] {
        let mut g = game();
        lands(&mut g, P, "Mountain", 12, false);
        lands(&mut g, P, "Command Tower", 3, false);
        library(&mut g, P, &["Wurmcoil Engine", "Sol Ring", "Island", "Island", "Karn, Legacy Reforged"]);
        let m = perm(&mut g, P, name);
        token(&mut g, P, 3);
        elk(&mut g, m);
        let short = name.split(',').next().unwrap();
        for post in [false, true] {
            let os = brain::main_options(&mut g, P, post).unwrap();
            if os.iter().any(|o| o.label.contains(short) || format!("{:?}", o.act).contains(&format!("{m:?}"))) {
                bad.push(name);
                break;
            }
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these lost all abilities and the AI may still activate them");
}

// ================================================================== mana
/// {T}: Add {C} is a separate ability of the painland and of every Talisman: it pays a {C} cost
#[test]
#[ignore = "card-text: Underground River and six Talismans can't pay a {C} pip for the AI, open"]
fn colourless_pip_from_a_painland_or_talisman_ai() {
    let mut bad = vec![];
    for name in [
        "Underground River",
        "Talisman of Conviction",
        "Talisman of Curiosity",
        "Talisman of Dominance",
        "Talisman of Hierarchy",
        "Talisman of Progress",
        "Talisman of Unity",
    ] {
        says(name, "{T}: Add {C}.");
        let mut g = game();
        if name == "Underground River" {
            lands(&mut g, P, name, 1, false);
        } else {
            perm(&mut g, P, name);
        }
        if !mana::can_pay(&g, P, 0, "C", false) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these add {{C}} by their own ability and can't pay a {{C}} pip for the AI");
}

const ANY: [&str; 6] = [
    "Birds of Paradise",
    "Mox Diamond",
    "Mox Opal",
    "Paradise Druid",
    "Vivid Meadow",
    "Treasure (Dockside Extortionist)",
];

/// "one mana of any color" is not limited to the commander's colours
fn any_colour(human: bool) -> Vec<&'static str> {
    ANY.into_iter()
        .filter(|name| {
            let mut g = game_of("krenko-mono-red-goblins", "kraum-tymna-blue-breach-midrange");
            if human {
                person(&mut g, P, "");
            }
            hand(&mut g, P, &["Mountain"]);
            match *name {
                "Vivid Meadow" => {
                    lands(&mut g, P, name, 1, false);
                }
                "Mox Opal" => {
                    perm(&mut g, P, name);
                    for _ in 0..2 {
                        let m = perm(&mut g, P, "Endless Atlas");
                        g.perm_mut(m).tapped = true;
                    }
                }
                n if n.starts_with("Treasure") => zones::add_treasure(&mut g, P, 1).unwrap(),
                n => {
                    perm(&mut g, P, n);
                }
            }
            if human {
                !human_mana::sources(&g, P).iter().any(|s| s.colours.contains('U'))
            } else {
                !mana::can_pay(&g, P, 0, "U", false)
            }
        })
        .collect()
}

#[test]
#[ignore = "card-text: mana of any color is limited to the commander's identity for the AI, open"]
fn any_colour_outside_the_identity_ai() {
    assert_eq!(any_colour(false), Vec::<&str>::new(), "these add one mana of ANY color (a stolen blue spell)");
}

#[test]
#[ignore = "card-text: mana of any color is limited to the commander's identity for a person, open"]
fn any_colour_outside_the_identity_person() {
    assert_eq!(any_colour(true), Vec::<&str>::new(), "these add one mana of ANY color (a stolen blue spell)");
}

#[test]
fn relic_of_sauron_makes_any_combination() {
    for (pips, ok) in [("UU", true), ("UB", true), ("RB", true), ("RR", true), ("UW", false), ("UBR", false)] {
        let mut g = game();
        perm(&mut g, P, "Relic of Sauron");
        assert_eq!(mana::can_pay(&g, P, 0, pips, false), ok, "{pips}");
    }
}

#[test]
fn faeburrow_elder_makes_one_of_each_colour() {
    let mut g = game();
    let m = perm(&mut g, P, "Faeburrow Elder");
    assert_eq!(sim_core::engine::values::epow(&g, m), 2);
    perm(&mut g, P, "Baleful Strix");
    assert_eq!(sim_core::engine::values::epow(&g, m), 4);
    assert!(mana::can_pay(&g, P, 0, "WUBG", false));
    assert!(!mana::can_pay(&g, P, 0, "WW", false) && !mana::can_pay(&g, P, 0, "R", false));
}

#[test]
fn priest_and_archdruid_count_tokens_and_opponents() {
    let mut g = game();
    perm(&mut g, P, "Priest of Titania");
    perm(&mut g, Q, "Llanowar Elves");
    zones::make_tokens(&mut g, P, Tokens { types: vec!["elf"], ..Tokens::new(2, 1) }).unwrap();
    assert_eq!(mana::total_mana(&g, P, false), 4);
    let mut g = game();
    let a = perm(&mut g, P, "Elvish Archdruid");
    perm(&mut g, Q, "Llanowar Elves");
    let t = zones::make_tokens(&mut g, P, Tokens { types: vec!["elf"], ..Tokens::new(2, 1) }).unwrap();
    assert_eq!(mana::total_mana(&g, P, false), 3);
    assert_eq!((sim_core::engine::values::epow(&g, a), sim_core::engine::values::epow(&g, t[0])), (2, 2));
}

// ================================================================== lands a fetch land finds
fn fetched(name: &str, basics: usize) -> bool {
    let mut g = game();
    lands(&mut g, P, "Swamp", basics, false);
    let l = lands(&mut g, P, "Misty Rainforest", 1, false)[0];
    library(&mut g, P, &["Sol Ring", name]);
    turn::crack_fetch(&mut g, P, l).unwrap();
    let x = *g.player(P).lands.last().unwrap();
    assert_eq!(&*g.db.get(g.perm(x).card()).name, name, "the fetch land found it");
    g.perm(x).tapped
}

#[test]
#[ignore = "card-text: a Canopy Vista the AI fetches always enters untapped, open"]
fn canopy_vista_fetched_by_the_ai_without_basics_enters_tapped() {
    says("Canopy Vista", "enters tapped unless you control two or more basic lands");
    assert!(!fetched("Canopy Vista", 2), "untapped with two basics");
    assert!(fetched("Canopy Vista", 0), "tapped with no basic land");
}

#[test]
#[ignore = "card-text: a Prairie Stream the AI fetches always enters tapped, open"]
fn prairie_stream_fetched_by_the_ai_with_two_basics_enters_untapped() {
    says("Prairie Stream", "enters tapped unless you control two or more basic lands");
    assert!(fetched("Prairie Stream", 0), "tapped with no basic land");
    assert!(!fetched("Prairie Stream", 2), "untapped with two basics");
}

#[test]
fn undercity_sewers_surveils_when_fetched() {
    let mut g = game();
    let l = lands(&mut g, P, "Misty Rainforest", 1, false)[0];
    library(&mut g, P, &["Sol Ring", "Sol Ring", "Sol Ring", "Undercity Sewers"]);
    let h = {
        let h = person(&mut g, P, "");
        g.humans.add(P, h.clone());
        h
    };
    sim_core::human::human::use_land(&mut g, P, l).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.to_lowercase().contains("surveil")), "{:?}", h.asked());
}

// ================================================================== searches
/// "then shuffle": after the search the AI no longer knows its top card, and the library has been shuffled
/// were the cards left in the library put in another order (24 different cards: the same order is no accident)
fn shuffles(human: bool, run: &dyn Fn(&mut Game)) -> bool {
    let mut g = game();
    if human {
        person(&mut g, P, "");
    }
    library(
        &mut g,
        P,
        &[
            "Forest",
            "Karn, Legacy Reforged",
            "Sol Ring",
            "Swamp",
            "Thran Dynamo",
            "Mind Stone",
            "Worn Powerstone",
            "Mana Crypt",
            "Arcane Signet",
            "Birds of Paradise",
            "Llanowar Elves",
            "Counterspell",
            "Ponder",
            "Preordain",
            "Impulse",
            "Swords to Plowshares",
            "Dark Ritual",
            "Command Tower",
            "City of Brass",
            "Doubling Season",
            "Privileged Position",
            "Garth One-Eye",
            "Wurmcoil Engine",
            "Steel Hellkite",
        ],
    );
    let before = g.player(P).library.clone();
    run(&mut g);
    let after = g.player(P).library.clone();
    let mut at = before.iter();
    assert!(after.len() < before.len(), "a card was found");
    !after.iter().all(|c| at.any(|x| x == c)) // (not in the old order)
}

fn activate(g: &mut Game, m: PermId) {
    assert!(sim_core::dsl::activate(g, P, m, 0).unwrap());
    stack::settle_stack(g).unwrap();
}

#[test]
#[ignore = "card-text: five cards search for the AI and never shuffle, open"]
fn search_shuffles_ai() {
    let mut bad = vec![];
    let mut check = |name: &'static str, f: &dyn Fn(&mut Game)| {
        says(name, "shuffle");
        if !shuffles(false, f) {
            bad.push(name);
        }
    };
    check("Captain Sisay", &|g| {
        let m = perm(g, P, "Captain Sisay");
        activate(g, m);
    });
    check("Planar Portal", &|g| {
        lands(g, P, "Island", 6, false);
        let m = perm(g, P, "Planar Portal");
        activate(g, m);
    });
    check("Sylvan Scrying", &|g| {
        lands(g, P, "Forest", 2, false);
        cast_ai(g, P, "Sylvan Scrying");
    });
    check("Solemn Simulacrum", &|g| {
        perm(g, P, "Solemn Simulacrum");
    });
    check("Wayfarer's Bauble", &|g| {
        lands(g, P, "Forest", 2, false);
        let m = perm(g, P, "Wayfarer's Bauble");
        activate(g, m);
    });
    check("Fabricate", &|g| {
        lands(g, P, "Island", 3, false);
        cast_ai(g, P, "Fabricate");
    });
    check("Trophy Mage", &|g| {
        perm(g, P, "Trophy Mage");
    });
    check("Tribute Mage", &|g| {
        perm(g, P, "Tribute Mage");
    });
    check("Spellseeker", &|g| {
        perm(g, P, "Spellseeker");
    });
    check("Demonic Tutor", &|g| {
        lands(g, P, "Swamp", 2, false);
        cast_ai(g, P, "Demonic Tutor");
    });
    check("Gamble", &|g| {
        lands(g, P, "Mountain", 1, false);
        cast_ai(g, P, "Gamble");
    });
    assert_eq!(bad, Vec::<&str>::new(), "the library is searched and never shuffled");
}

#[test]
#[ignore = "card-text: a person's basic land search never shuffles, open"]
fn search_shuffles_person() {
    let mut bad = vec![];
    for name in [
        "Solemn Simulacrum",
        "Wayfarer's Bauble",
        "Captain Sisay",
        "Planar Portal",
        "Trophy Mage",
        "Tribute Mage",
        "Spellseeker",
    ] {
        says(name, "shuffle");
        let ok = shuffles(true, &|g| {
            pool(g, P, "CCCCCC");
            let m = perm(g, P, name);
            stack::settle_stack(g).unwrap();
            if ["Wayfarer's Bauble", "Captain Sisay", "Planar Portal"].contains(&name) {
                activate(g, m);
            }
        });
        if !ok {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "a person searched the library and it was never shuffled");
}

/// whether Q's Archivist of Oghma sees the search `name` gives P, a person or the AI
fn archivist_sees(name: &str, human: bool) -> bool {
    let mut g = game();
    perm(&mut g, Q, "Archivist of Oghma");
    let cards = ["Forest", "Counterspell", "Serra Angel", "Sol Ring", "Mind Stone", "Coalition Relic"];
    library(&mut g, P, &[&cards[..], &["Karn, Legacy Reforged"]].concat());
    let h = human.then(|| person(&mut g, P, ""));
    pool(&mut g, P, "BBBBUUUUGGGGRRCCCCCCCC");
    token(&mut g, P, 1); // something for Diabolic Intent to sacrifice
    let (life, n) = (g.player(Q).life, g.player(Q).hand.len());
    match name {
        "Captain Sisay" | "Planar Portal" => {
            let m = perm(&mut g, P, name);
            activate(&mut g, m);
        }
        "Planar Bridge" => {
            perm(&mut g, P, name);
            let i = g.player(P).perms.len() - 1;
            assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"use","perm":i})).unwrap(), None);
        }
        "Spellseeker" | "Tribute Mage" | "Trophy Mage" => {
            perm(&mut g, P, name);
        }
        _ if human => cast_person(&mut g, P, name),
        _ => cast_ai(&mut g, P, name),
    }
    stack::settle_stack(&mut g).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    if let Some(h) = h {
        assert!(!h.asked_kind("search").is_empty(), "control: {name} asks the person to search");
    }
    (g.player(Q).life, g.player(Q).hand.len()) == (life + 1, n + 1)
}

/// a search is seen by the cards that watch searches (Archivist of Oghma), whoever searches
#[test]
#[ignore = "card-text: a person's search triggers no Archivist of Oghma, open"]
fn a_persons_search_is_a_search() {
    says("Archivist of Oghma", "searches their library");
    assert!(archivist_sees("Demonic Tutor", false), "control: the AI's search");
    let cards = [
        "Captain Sisay",
        "Demonic Tutor",
        "Diabolic Intent",
        "Diabolic Tutor",
        "Fabricate",
        "Gamble",
        "Imperial Seal",
        "Intuition",
        "Mystical Tutor",
        "Planar Bridge",
        "Planar Portal",
        "Spellseeker",
        "Sylvan Scrying",
        "Tribute Mage",
        "Trophy Mage",
        "Vampiric Tutor",
        "Worldly Tutor",
    ];
    let unseen: Vec<&str> = cards.into_iter().filter(|c| !archivist_sees(c, true)).collect();
    assert!(unseen.is_empty(), "a person's search and no Archivist of Oghma trigger: {unseen:?}");
}

/// CR 701.23d: a search for "a card" with no stated quality has to find one
#[test]
#[ignore = "card-text: a search for any card offers to find nothing, open"]
fn an_unrestricted_search_must_find_a_card() {
    let mut bad = vec![];
    for name in [
        "Demonic Tutor",
        "Diabolic Intent",
        "Diabolic Tutor",
        "Gamble",
        "Imperial Seal",
        "Vampiric Tutor",
        "Planar Portal",
    ] {
        says(name, "Search your library for a card");
        let mut g = game();
        library(&mut g, P, &["Forest", "Swamp", "Sol Ring"]);
        let h = Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" || r.kind == "respond" {
                Answer::Action(serde_json::json!({"do":"pass"}))
            } else if r.kind == "search" {
                Answer::Decline
            } else if r.choices.is_empty() {
                Answer::Yes
            } else {
                Answer::Pick(0)
            }
        }));
        g.humans.add(P, h.clone());
        pool(&mut g, P, "BBBBRRCCCCCC");
        token(&mut g, P, 1);
        if name == "Planar Portal" {
            let m = perm(&mut g, P, name);
            activate(&mut g, m);
        } else {
            cast_person(&mut g, P, name);
        }
        assert!(!h.asked_kind("search").is_empty(), "{name} asked the person");
        if h.asked_kind("search").iter().any(|r| r.choices.iter().any(|c| c == "find nothing")) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these offer \"find nothing\"");
}

#[test]
#[ignore = "card-text: Intuition refuses a person two cards with one name, open"]
fn intuition_may_take_two_cards_with_one_name() {
    says("Intuition", "Search your library for three cards and reveal them");
    let mut g = game();
    library(&mut g, P, &["Island", "Island", "Island", "Island"]);
    person(&mut g, P, "Island");
    pool(&mut g, P, "UCC");
    cast_person(&mut g, P, "Intuition");
    assert_eq!(
        (g.player(P).hand.len(), g.player(P).gy.len()),
        (1, 3),
        "one Island in hand, two and Intuition in the graveyard"
    );
}

/// "a legendary card" is any card with the legendary supertype
#[test]
#[ignore = "card-text: Captain Sisay can't find legendary cards without the leg tag, open"]
fn captain_sisay_finds_every_legendary_card() {
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let mut bad = vec![];
    let mut seen = 0;
    let mut g = game();
    let m = perm(&mut g, P, "Captain Sisay");
    let names: Vec<(String, bool)> = raw
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| {
            Some((v["name"].as_str()?.to_string(), v["type_line"].as_str()?.split("//").next()?.contains("Legendary")))
        })
        .collect();
    for (n, leg) in names {
        let Some(c) = g.db.id(&n) else { continue };
        seen += leg as i32;
        g.player_mut(P).library = vec![c];
        g.player_mut(P).hand.clear();
        g.perm_mut(m).tapped = false;
        activate(&mut g, m);
        if g.player(P).hand.contains(&c) != leg {
            bad.push(n);
        }
    }
    assert!(seen > 300, "{seen} legendary cards");
    bad.sort();
    assert_eq!(bad, Vec::<String>::new());
}

// ================================================================== counting artifacts
fn incubators(g: &mut Game, p: PlayerId) {
    g.player_mut(p).incubator = 2; // one Incubator token with two +1/+1 counters: an artifact
}

#[test]
#[ignore = "card-text: Dockside Extortionist doesn't count an Incubator token, open"]
fn dockside_counts_an_incubator_token() {
    let mut g = game();
    incubators(&mut g, Q);
    perm(&mut g, P, "Dockside Extortionist");
    assert_eq!(g.player(P).treasures, 1, "an Incubator token is an artifact an opponent controls");
}

#[test]
#[ignore = "card-text: Karn doesn't count an Incubator token, open"]
fn karn_counts_an_incubator_token() {
    let mut g = game();
    incubators(&mut g, P);
    perm(&mut g, P, "Karn, Legacy Reforged");
    turn::upkeep(&mut g, P).unwrap();
    let c = card(&g, "Mind Stone");
    assert!(mana::can_pay_spell(&g, P, c, 2, "", false), "Karn and the Incubator: {{C}}{{C}}");
}

#[test]
#[ignore = "card-text: Mox Opal doesn't count an Incubator token, open"]
fn mox_opal_counts_an_incubator_token() {
    let mut g = game();
    incubators(&mut g, P);
    perm(&mut g, P, "Mox Opal");
    let m = perm(&mut g, P, "Endless Atlas");
    g.perm_mut(m).tapped = true;
    assert_eq!(mana::total_mana(&g, P, false), 1, "Opal, Atlas and the Incubator are three artifacts");
}

#[test]
fn karn_counts_every_other_artifact() {
    let mut g = game();
    perm(&mut g, P, "Karn, Legacy Reforged");
    lands(&mut g, P, "Darksteel Citadel", 1, true);
    zones::make_tokens(&mut g, P, Tokens { types: vec!["artifact"], ..Tokens::new(1, 1) }).unwrap();
    let pl = g.player_mut(P);
    (pl.treasures, pl.foods, pl.clues, pl.bloods) = (1, 1, 1, 1);
    pl.tapped_treasures = 1;
    turn::upkeep(&mut g, P).unwrap();
    let c = card(&g, "Mind Stone");
    assert!(mana::can_pay_spell(&g, P, c, 7, "", false) && !mana::can_pay_spell(&g, P, c, 8, "", false));
}

fn hellkite(x: i64, human: bool) -> (Game, PermId) {
    let mut g = game();
    let m = perm(&mut g, P, "Steel Hellkite");
    let t = token(&mut g, Q, 2);
    let pl = g.player_mut(Q);
    (pl.treasures, pl.foods, pl.clues, pl.bloods) = (3, 1, 1, 1);
    let st = g.turn_stamp();
    g.perm_mut(m).data.set(DataKey::Hit, Val::List(vec![Val::Stamp(st), Val::Player(Q)]));
    if human {
        person(&mut g, P, "{X}");
        let i = g.player(P).perms.iter().position(|y| *y == m).unwrap();
        assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"use","perm":i})).unwrap(), None);
    } else {
        let imp = g.registry.get(card(&g, "Steel Hellkite")).copied().unwrap();
        let _ = x;
        let os = imp.options.unwrap()(&mut g, m, P, Some(true)).unwrap();
        if let Some(a) = os.into_iter().next().and_then(|o| o.act) {
            sim_core::ai::act::perform(&mut g, P, &a).unwrap();
        }
    }
    stack::settle_stack(&mut g).unwrap();
    (g, t)
}

#[test]
#[ignore = "card-text: Steel Hellkite with X = 0 leaves Treasure, Food, Clue and Blood, open"]
fn steel_hellkite_at_zero_destroys_artifact_tokens() {
    says("Steel Hellkite", "Destroy each nonland permanent with mana value X");
    let (g, t) = hellkite(0, true);
    assert!(!g.perm(t).on_bf, "the creature token has mana value 0");
    let q = g.player(Q);
    assert_eq!(
        (q.treasures, q.foods, q.clues, q.bloods),
        (0, 0, 0, 0),
        "so have Treasure, Food, Clue and Blood tokens"
    );
}

// ================================================================== triggers and responses
/// Thassa's Oracle reads devotion and library as its trigger resolves
#[test]
#[ignore = "card-text: Thassa's Oracle reads devotion before the responses for the AI, open"]
fn oracle_ai_does_not_win_when_its_devotion_is_gone() {
    says("Thassa's Oracle", "where X is your devotion to blue");
    let mut g = game();
    g.active = Some(Q);
    library(&mut g, Q, &["Island", "Island"]);
    hand(&mut g, P, &["Swords to Plowshares"]);
    pool(&mut g, P, "W");
    let h = responder(&mut g, P, "Thassa's Oracle");
    let c = card(&g, "Thassa's Oracle");
    zones::enter(&mut g, Q, c, Default::default()).unwrap();
    assert!(g.player(Q).exile.contains(&c), "the Oracle was exiled in response: {:?}", h.asked());
    assert!(!g.over, "devotion 0 is less than the two cards in the library: no win");
}

#[test]
#[ignore = "card-text: Karn counts artifacts before the responses, open"]
fn karn_counts_as_the_trigger_resolves() {
    says("Karn, Legacy Reforged", "add {C} for each artifact you control");
    let mut g = game();
    perm(&mut g, Q, "Karn, Legacy Reforged");
    zones::make_tokens(&mut g, Q, Tokens { types: vec!["artifact"], ..Tokens::new(1, 1) }).unwrap();
    g.active = Some(Q);
    hand(&mut g, P, &["Swords to Plowshares"]);
    pool(&mut g, P, "W");
    responder(&mut g, P, "Karn");
    turn::upkeep(&mut g, Q).unwrap();
    assert_eq!(g.player(Q).perms.len(), 1, "Karn was exiled in response");
    let c = card(&g, "Mind Stone");
    assert!(
        mana::can_pay_spell(&g, Q, c, 1, "", false) && !mana::can_pay_spell(&g, Q, c, 2, "", false),
        "one artifact is left"
    );
}

/// the AI at seat p uses the loyalty ability whose option label ends with `delta`
fn use_walker(g: &mut Game, p: PlayerId, m: PermId, delta: &str) {
    let f = g.registry.get(g.perm(m).card()).copied().unwrap().options.unwrap();
    let o = f(g, m, p, Some(false)).unwrap().into_iter().find(|o| o.label.ends_with(delta)).expect("offered");
    assert!(sim_core::ai::act::perform(g, p, &o.act.unwrap()).unwrap());
    stack::settle_stack(g).unwrap();
}

#[test]
#[ignore = "card-text: Ugin's -3 chooses its target at resolution for the AI, open"]
fn ugin_ai_names_his_target_when_he_is_activated() {
    says("Ugin, the Ineffable", "Destroy target permanent");
    let mut g = game();
    g.active = Some(Q);
    let u = perm(&mut g, Q, "Ugin, the Ineffable");
    g.perm_mut(u).loyalty = Some(4);
    let big = perm(&mut g, P, "Lathliss, Dragon Queen");
    let second = perm(&mut g, P, "Archangel of Thune");
    hand(&mut g, P, &["Swords to Plowshares"]);
    pool(&mut g, P, "W");
    responder(&mut g, P, "Lathliss");
    use_walker(&mut g, Q, u, "-3");
    assert!(!g.perm(big).on_bf);
    assert!(g.perm(second).on_bf, "Ugin's one target was exiled in response; he may not turn to another permanent");
}

#[test]
#[ignore = "card-text: Unwinding Clock leaves the stun counter of a stunned artifact, open"]
fn unwinding_clock_removes_a_stun_counter() {
    says("Unwinding Clock", "Untap all artifacts you control during each other player's untap step");
    let mut g = game();
    perm(&mut g, P, "Unwinding Clock");
    let ring = perm(&mut g, P, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    g.perm_mut(ring).data.set(DataKey::Stun, Val::Int(1));
    turn::step_start(&mut g, Q).unwrap();
    assert!(g.perm(ring).tapped);
    assert_eq!(g.perm(ring).data.int(DataKey::Stun), 0, "a stun counter is removed instead of untapping");
}

/// Korvold is there first: entering after the Remora, his own enters trigger would sacrifice it before the upkeep
fn remora_leaves_in_the_upkeep(human: bool) {
    says("Mystic Remora", "Cumulative upkeep {1}");
    let mut g = game();
    let k = perm(&mut g, P, "Korvold, Fae-Cursed King");
    if human {
        person(&mut g, P, "");
    }
    perm(&mut g, P, "Mystic Remora");
    let (n, h) = (g.perm(k).plus, g.player(P).hand.len());
    turn::upkeep(&mut g, P).unwrap(); // no mana: the cumulative upkeep is not paid
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P).gy.iter().any(|&c| &*g.db.get(c).name == "Mystic Remora"), "control: it left in this upkeep");
    assert_eq!((g.perm(k).plus, g.player(P).hand.len()), (n + 1, h + 1), "Korvold sees the sacrifice");
}

#[test]
#[ignore = "card-text: Mystic Remora leaves without being sacrificed, open"]
fn mystic_remora_is_sacrificed() {
    remora_leaves_in_the_upkeep(false);
}

#[test]
#[ignore = "card-text: a person's Mystic Remora leaves without being sacrificed, open"]
fn mystic_remora_is_sacrificed_for_a_person() {
    remora_leaves_in_the_upkeep(true);
}

/// Blood Artist sees every creature that dies at the same time as it does
#[test]
#[ignore = "card-text: Doomwake Giant kills one creature at a time, open"]
fn doomwake_giant_kills_at_the_same_time() {
    let mut g = game();
    perm(&mut g, Q, "Blood Artist"); // 0/1
    token(&mut g, Q, 1);
    token(&mut g, Q, 1);
    let life = g.player(Q).life;
    perm(&mut g, P, "Doomwake Giant");
    assert!(g.player(Q).perms.iter().all(|&m| !g.perm(m).on_bf), "all three have toughness 0");
    assert_eq!(g.player(Q).life, life + 3, "three creatures died together");
}

#[test]
#[ignore = "card-text: Thundermaw Hellkite kills one creature at a time, open"]
fn thundermaw_hellkite_kills_at_the_same_time() {
    let mut g = game();
    let a = perm(&mut g, Q, "Blood Artist");
    g.perm_mut(a).fly = true;
    zones::make_tokens(&mut g, Q, Tokens { fly: true, ..Tokens::new(2, 1) }).unwrap();
    let life = g.player(Q).life;
    perm(&mut g, P, "Thundermaw Hellkite");
    assert_eq!(g.player(Q).life, life + 3, "three creatures died together");
}

#[test]
#[ignore = "card-text: the Conqueror and Blight-Priest loop stops by itself, open"]
fn conqueror_and_blight_priest_do_not_stop() {
    says("Bloodthirsty Conqueror", "you gain that much life");
    says("Marauding Blight-Priest", "each opponent loses 1 life");
    let mut g = game();
    perm(&mut g, P, "Bloodthirsty Conqueror");
    perm(&mut g, P, "Marauding Blight-Priest");
    sim_core::engine::life::gain(&mut g, P, 1).unwrap();
    assert!(
        g.over || !g.player(Q).alive || g.player(Q).life <= 0,
        "Bloodthirsty Conqueror and Marauding Blight-Priest: Q still has {} life",
        g.player(Q).life
    );
}

// ================================================================== Elesh Norn
fn etb_count(names: &[(&str, PlayerId)], act: &dyn Fn(&mut Game), read: &dyn Fn(&Game) -> i32) -> i32 {
    let mut g = game();
    for &(n, p) in names {
        perm(&mut g, p, n);
    }
    let a = read(&g);
    act(&mut g);
    read(&g) - a
}

#[test]
fn elesh_norn_doubles_and_blanks_enters_triggers() {
    const N: &str = "Elesh Norn, Mother of Machines";
    type Case = (&'static str, Box<dyn Fn(&mut Game)>, Box<dyn Fn(&Game) -> i32>);
    let enter = |n: &'static str| -> Box<dyn Fn(&mut Game)> {
        Box::new(move |g| {
            perm(g, P, n);
        })
    };
    let land = |n: &'static str| -> Box<dyn Fn(&mut Game)> {
        Box::new(move |g| {
            let c = card(g, n);
            turn::play_land_card(g, P, c, "hand").unwrap();
        })
    };
    let cases: Vec<Case> = vec![
        ("Baleful Strix", enter("Baleful Strix"), Box::new(|g| g.player(P).hand.len() as i32)),
        ("Spirited Companion", enter("Spirited Companion"), Box::new(|g| g.player(P).hand.len() as i32)),
        ("Dark Matter Manipulator", enter("Dark Matter Manipulator"), Box::new(|g| g.player(P).gy.len() as i32 / 3)),
        ("Solemn Simulacrum", enter("Solemn Simulacrum"), Box::new(|g| g.player(P).lands.len() as i32)),
        (
            "The Mightstone and Weakstone",
            enter("The Mightstone and Weakstone"),
            Box::new(|g| g.player(P).hand.len() as i32 / 2),
        ),
        ("Foot Headquarters", land("Foot Headquarters"), Box::new(|g| g.player(P).life)),
    ];
    let mut bad = vec![];
    for (name, act, read) in &cases {
        let got = [etb_count(&[], act, read), etb_count(&[(N, P)], act, read), etb_count(&[(N, Q)], act, read)];
        if got != [1, 2, 0] {
            bad.push((*name, got));
        }
    }
    let track: (Box<dyn Fn(&mut Game)>, Box<dyn Fn(&Game) -> i32>) =
        (land("Forest"), Box::new(|g| g.player(P).clues as i32));
    let got = [
        etb_count(&[("Tireless Tracker", P)], &track.0, &track.1),
        etb_count(&[("Tireless Tracker", P), (N, P)], &track.0, &track.1),
        etb_count(&[("Tireless Tracker", P), (N, Q)], &track.0, &track.1),
    ];
    if got != [1, 2, 0] {
        bad.push(("Tireless Tracker (landfall)", got));
    }
    let mill: Box<dyn Fn(&Game) -> i32> = Box::new(|g| g.player(P).gy.len() as i32);
    let got = [
        etb_count(&[("Icetill Explorer", P)], &track.0, &mill),
        etb_count(&[("Icetill Explorer", P), (N, P)], &track.0, &mill),
        etb_count(&[("Icetill Explorer", P), (N, Q)], &track.0, &mill),
    ];
    if got != [1, 2, 0] {
        bad.push(("Icetill Explorer (landfall)", got));
    }
    assert_eq!(bad, vec![], "[alone, with your Elesh Norn, with an opponent's]");
}

// ================================================================== the rest
#[test]
fn a_person_is_asked_about_solemn() {
    says("Solemn Simulacrum", "you may draw a card");
    let mut g = game();
    library(&mut g, P, &["Forest", "Island", "Swamp"]);
    let h = person(&mut g, P, "");
    let m = perm(&mut g, P, "Solemn Simulacrum");
    let n = h.asked().len();
    assert!(n >= 1, "which basic land, if any");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(h.asked().len() > n, "\"you may draw a card\" is the person's choice: {:?}", h.asked());
}

#[test]
#[ignore = "card-text: Command Beacon never offers the second partner, open"]
fn command_beacon_offers_either_partner() {
    says("Command Beacon", "Put your commander into your hand");
    let mut g = game_of("kraum-tymna-blue-breach-midrange", "arzakon");
    let l = lands(&mut g, P, "Command Beacon", 1, false)[0];
    let h = person(&mut g, P, "Tymna");
    human::use_land(&mut g, P, l).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let hand: Vec<String> = g.player(P).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    assert_eq!(hand, ["Tymna the Weaver"], "the person picks the commander: {:?}", h.asked());
}

#[test]
fn swords_gains_life_for_the_controller_of_a_token_or_own_creature() {
    let mut g = game();
    person(&mut g, P, "Wurmcoil");
    let m = perm(&mut g, P, "Wurmcoil Engine");
    let life = g.player(P).life;
    pool(&mut g, P, "W");
    cast_person(&mut g, P, "Swords to Plowshares");
    assert!(!g.perm(m).on_bf);
    assert_eq!(g.player(P).life, life + 6);
    // a token's controller, mine or an opponent's, gains its power as it is
    for owner in [P, Q] {
        let mut g = game();
        let t = token(&mut g, owner, 3);
        g.perm_mut(t).plus = 2;
        assert_eq!(sim_core::engine::values::epow(&g, t), 5);
        let before = [P, Q].map(|p| g.player(p).life);
        lands(&mut g, P, "Plains", 1, false);
        let c = hand(&mut g, P, &["Swords to Plowshares"])[0];
        assert!(brain::cast_removal(&mut g, P, c, &[t], 0, None).unwrap());
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(t).on_bf);
        let gained = [P, Q].map(|p| if p == owner { 5 } else { 0 });
        assert_eq!([P, Q].map(|p| g.player(p).life), [before[0] + gained[0], before[1] + gained[1]]);
    }
}

#[test]
fn doubling_season_doubles_entering_loyalty_and_not_a_cost() {
    let mut g = game();
    perm(&mut g, P, "Doubling Season");
    let u = perm(&mut g, P, "Ugin, the Ineffable");
    assert_eq!(g.perm(u).loyalty, Some(8));
    use_walker(&mut g, P, u, "+1");
    assert_eq!(g.perm(u).loyalty, Some(9), "the loyalty cost is not an effect");
    zones::add_treasure(&mut g, P, 1).unwrap();
    assert_eq!(g.player(P).treasures, 2);
}

#[test]
fn privileged_position_covers_lands_and_tokens() {
    let mut g = game();
    perm(&mut g, P, "Privileged Position");
    let t = token(&mut g, P, 1);
    let l = lands(&mut g, P, "Forest", 1, false)[0];
    for m in [t, l] {
        assert!(sim_core::engine::values::untargetable(&g, m));
    }
}

#[test]
#[ignore = "card-text: the AI holds Garth's copies to sorcery timing, open"]
fn garth_ai_may_make_any_copy_at_instant_speed() {
    says("Garth One-Eye", "You may cast the copy");
    let mut g = game();
    let m = perm(&mut g, P, "Garth One-Eye");
    lands(&mut g, P, "Mountain", 6, false);
    let imp = g.registry.get(card(&g, "Garth One-Eye")).copied().unwrap();
    g.active = Some(P);
    let main = imp.options.unwrap()(&mut g, m, P, Some(false)).unwrap();
    assert!(main.iter().any(|o| o.label.contains("Shivan Dragon")), "offered in the main phase");
    g.active = Some(Q);
    let os = imp.options.unwrap()(&mut g, m, P, None).unwrap();
    assert!(
        os.iter().any(|o| o.label.contains("Shivan Dragon")),
        "the copy is cast while Garth's ability resolves, so its card type's timing does not matter: {:?}",
        os.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
}

#[test]
fn metalworker_may_attack_for_a_person() {
    let mut g = game();
    let m = perm(&mut g, P, "Metalworker");
    person(&mut g, P, "");
    assert!(sim_core::human::combat::attack_candidates(&g, P).contains(&m), "nothing in its text stops it attacking");
}

#[test]
fn guardian_project_reads_tokens_and_graveyard() {
    let mut g = game();
    perm(&mut g, P, "Guardian Project");
    let n = g.player(P).hand.len();
    perm(&mut g, P, "Llanowar Elves");
    assert_eq!(g.player(P).hand.len(), n + 1);
    perm(&mut g, P, "Llanowar Elves");
    assert_eq!(g.player(P).hand.len(), n + 1);
    token(&mut g, P, 1);
    assert_eq!(g.player(P).hand.len(), n + 1);
    // a creature card in your graveyard with that name stops the draw; one in an opponent's does not
    says("Guardian Project", "a creature card in your graveyard");
    for (gy, draws) in [(Some(P), 0), (Some(Q), 1), (None, 1)] {
        let mut g = game();
        perm(&mut g, P, "Guardian Project");
        let c = card(&g, "Llanowar Elves");
        if let Some(p) = gy {
            g.player_mut(p).gy.push(c);
        }
        perm(&mut g, Q, "Llanowar Elves");
        let n = g.player(P).hand.len();
        perm(&mut g, P, "Llanowar Elves");
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.player(P).hand.len(), n + draws, "graveyard of {gy:?}");
    }
}

#[test]
fn all_is_dust_takes_coloured_tokens_and_leaves_colourless() {
    let mut g = game();
    let keep = perm(&mut g, Q, "Darksteel Colossus");
    let go = perm(&mut g, Q, "Avacyn, Angel of Hope");
    let t = zones::make_tokens(&mut g, Q, Tokens { color: Some(Colors::from_letters("W")), ..Tokens::new(1, 1) })
        .unwrap()[0];
    let c = zones::make_tokens(&mut g, Q, Tokens { color: Some(Colors::NONE), ..Tokens::new(1, 1) }).unwrap()[0];
    lands(&mut g, P, "Wastes", 7, false);
    cast_ai(&mut g, P, "All Is Dust");
    assert!(g.perm(keep).on_bf && g.perm(c).on_bf && !g.perm(go).on_bf && !g.perm(t).on_bf);
}

#[test]
fn windfall_leaves_an_exiled_playable_card_alone() {
    let mut g = game();
    let imp = card(&g, "Lightning Bolt");
    g.player_mut(P).hand.push(imp);
    g.player_mut(P).impulse.push(imp);
    hand(&mut g, Q, &["Sol Ring", "Mind Stone"]);
    lands(&mut g, P, "Island", 3, false);
    cast_ai(&mut g, P, "Windfall");
    assert!(!g.player(P).gy.contains(&imp));
    assert_eq!(sim_core::engine::values::hand_count(&g, P), 2);
}

#[test]
#[ignore = "card-text: The Mightstone and Weakstone's mana is unrestricted for a person, open"]
fn mightstone_mana_casts_no_nonartifact_spell_for_a_person() {
    says("The Mightstone and Weakstone", "This mana can't be spent to cast nonartifact spells");
    let mut g = game();
    let m = perm(&mut g, P, "The Mightstone and Weakstone");
    person(&mut g, P, "");
    let i = human_mana::sources(&g, P).iter().find(|s| s.name.contains("Mightstone")).expect("a mana source").id as i64;
    assert_eq!(human_mana::tap(&mut g, P, i, None).unwrap(), None);
    assert!(g.perm(m).tapped);
    let pool = &g.player(P).pool;
    assert_eq!((pool.art, pool.m[5]), (2, 0), "{{C}}{{C}} kept apart from mana that casts anything");
}

#[test]
#[ignore = "card-text: Noble and Ignoble Hierarch give exalted after losing all abilities, open"]
fn elk_gives_no_exalted() {
    says("Noble Hierarch", "Exalted");
    let mut bad = vec![];
    for name in ["Noble Hierarch", "Ignoble Hierarch"] {
        let mut g = game();
        let h = perm(&mut g, P, name);
        elk(&mut g, h);
        let a = token(&mut g, P, 2);
        sim_core::cardcode::keyword_attack(&mut g, P, &[a], Q).unwrap();
        if sim_core::engine::values::epow(&g, a) != 2 {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these lost exalted and still give +1/+1");
}

#[test]
fn exalted_adds_one_for_each_source_and_only_to_a_lone_attacker() {
    let mut g = game();
    perm(&mut g, P, "Noble Hierarch");
    perm(&mut g, P, "Ignoble Hierarch");
    let (a, b) = (token(&mut g, P, 2), token(&mut g, P, 2));
    sim_core::cardcode::keyword_attack(&mut g, P, &[a, b], Q).unwrap();
    assert_eq!(sim_core::engine::values::epow(&g, a), 2);
    sim_core::cardcode::keyword_attack(&mut g, P, &[a], Q).unwrap();
    assert_eq!(sim_core::engine::values::epow(&g, a), 4);
}

// ================================================================== clauses doubted that hold
#[test]
fn rituals_make_their_mana() {
    let made = |name: &str, gy: &[&str], theirs: &[&str]| {
        let mut g = game();
        for (s, cs) in [(P, gy), (Q, theirs)] {
            for n in cs {
                let c = card(&g, n);
                g.player_mut(s).gy.push(c);
            }
        }
        person(&mut g, P, "");
        pool(&mut g, P, "BBRR");
        let before = g.player(P).pool.total() + g.player(P).mana.total();
        cast_person(&mut g, P, name);
        let cost = g.db.get(card(&g, name)).cmc;
        (g.player(P).pool.total() + g.player(P).mana.total()) as i64 - before as i64 + cost as i64
    };
    assert_eq!(made("Dark Ritual", &[], &[]), 3);
    assert_eq!(made("Cabal Ritual", &[], &[]), 3);
    assert_eq!(made("Cabal Ritual", &["Island"; 7], &[]), 5, "threshold");
    assert_eq!(made("Rite of Flame", &[], &[]), 2);
    assert_eq!(made("Rite of Flame", &["Rite of Flame"], &["Rite of Flame"]), 4, "each graveyard");
}

#[test]
fn unexpected_windfall_draws_two_and_makes_two_treasures() {
    for human in [false, true] {
        let mut g = game();
        hand(&mut g, P, &["Island"]);
        lands(&mut g, P, "Mountain", 4, false);
        let c = hand(&mut g, P, &["Unexpected Windfall"])[0];
        if human {
            person(&mut g, P, "Island");
            pool(&mut g, P, "RRCC");
            assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
        } else {
            assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        }
        stack::settle_stack(&mut g).unwrap();
        let pl = g.player(P);
        assert_eq!((pl.hand.len(), pl.gy.len(), pl.treasures), (2, 2, 2), "person: {human}");
    }
}

#[test]
fn dark_matter_manipulator_grows_for_every_seven_cards() {
    says("Dark Matter Manipulator", "+2/+0 for every seven cards in your graveyard");
    let mut g = game();
    let m = perm(&mut g, P, "Dark Matter Manipulator");
    let c = card(&g, "Island");
    for (n, want) in [(0, 1), (6, 1), (7, 3), (13, 3), (14, 5)] {
        g.player_mut(P).gy = vec![c; n];
        assert_eq!(sim_core::engine::values::epow(&g, m), want, "{n} cards");
    }
}

#[test]
fn vivid_meadow_makes_other_colours_twice() {
    let mut g = game();
    let c = hand(&mut g, P, &["Vivid Meadow"])[0];
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    let l = *g.player(P).lands.last().unwrap();
    assert!(g.perm(l).tapped);
    for want in [true, true, false] {
        g.perm_mut(l).tapped = false;
        assert_eq!(mana::can_pay(&g, P, 0, "R", false), want, "a charge counter for each red mana");
        if want {
            assert!(mana::pay(&mut g, P, 0, "R", false).unwrap());
        }
    }
    assert!(mana::can_pay(&g, P, 0, "W", false), "white needs no counter");
}

#[test]
fn overkill_kills_an_indestructible_creature() {
    let mut g = game();
    let m = perm(&mut g, Q, "Blightsteel Colossus");
    lands(&mut g, P, "Swamp", 5, false);
    let c = hand(&mut g, P, &["Overkill"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[m], 0, Some("shrink9999")).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(m).on_bf);
}

#[test]
fn enters_scry_surveil_and_life_lands() {
    let mut g = game();
    let c = hand(&mut g, P, &["Foot Headquarters"])[0];
    let life = g.player(P).life;
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).life, life + 1);
    for (name, clause) in
        [("Temple of Silence", "scry 1"), ("Zhalfirin Void", "scry 1"), ("Undercity Sewers", "surveil 1")]
    {
        says(name, clause);
        let word = clause.split(' ').next().unwrap();
        let mut g = game();
        let h = person(&mut g, P, "");
        let c = hand(&mut g, P, &[name])[0];
        turn::play_land_card(&mut g, P, c, "hand").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(h.asked().iter().any(|r| r.prompt.to_lowercase().contains(word)), "{name}: {:?}", h.asked());
    }
}

// ================================================================== found while judging the witnesses and the check
/// not among the 177: planeswalkers in three decks whose loyalty abilities are all compiled and never listed for a person
#[test]
#[ignore = "card-text: three planeswalkers offer a person no loyalty ability, open"]
fn a_person_may_use_every_planeswalker() {
    let mut bad = vec![];
    for (name, costs) in [
        ("Elspeth Tirel", ["+2:", "−2:", "−5:"]),
        ("Elspeth, Storm Slayer", ["+1:", "0:", "−3:"]),
        ("Sarkhan, Dragonsoul", ["+2:", "−3:", "−9:"]),
    ] {
        for cost in costs {
            says(name, cost);
        }
        let mut g = game();
        person(&mut g, P, "");
        perm(&mut g, Q, "Wurmcoil Engine"); // a target for each ability that needs one
        token(&mut g, P, 1);
        let m = perm(&mut g, P, name);
        g.perm_mut(m).loyalty = Some(20);
        let offered = labels(&mut g, P, m).len();
        if offered != costs.len() {
            bad.push((name, offered));
        }
    }
    assert!(bad.is_empty(), "offered instead of all three: {bad:?}");
}

/// not among the 177, and silent in the unread-text check: the compiled keyword keeps no "nontoken"
#[test]
#[ignore = "card-text: Always Watching gives tokens vigilance, open"]
fn always_watching_gives_tokens_no_vigilance() {
    says("Always Watching", "Nontoken creatures you control get +1/+1 and have vigilance");
    let mut g = game();
    perm(&mut g, P, "Always Watching");
    let (t, c) = (token(&mut g, P, 2), perm(&mut g, P, "Llanowar Elves"));
    assert!(sim_core::engine::combat::kw(&g, c, "vigilance"), "a card has it");
    assert_eq!(sim_core::engine::values::epow(&g, t), 2, "no +1/+1 for a token");
    assert!(!sim_core::engine::combat::kw(&g, t, "vigilance"), "a token has no vigilance from it");
}

/// not among the 177, and silent in the unread-text check: the token's colour and type are gone
#[test]
#[ignore = "card-text: Beast Within's token is not a green Beast, open"]
fn beast_within_makes_a_green_beast() {
    says("Beast Within", "creates a 3/3 green Beast creature token");
    let mut g = game();
    let m = perm(&mut g, Q, "Sol Ring");
    lands(&mut g, P, "Forest", 3, false);
    let c = hand(&mut g, P, &["Beast Within"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[m], 0, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let t = g.player(Q).perms.iter().copied().find(|&x| g.perm(x).token).expect("a token");
    assert!(g.perm(t).ttypes.contains(&"beast"), "a Beast: {:?}", g.perm(t).ttypes);
    assert_eq!(sim_core::engine::values::colors_of(&g, t), Colors::from_letters("G"));
}
