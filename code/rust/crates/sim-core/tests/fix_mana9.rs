//! The eighth mana repair (fix-mana-sources-2026-12-22): the brief's items 1 to 13. The first section is the mana half
//! of the card-text review (card_text_challenge.rs: F5 mana, F6, F7, F8), carried over with its assertions unchanged.

use sim_core::control::Answer;
use sim_core::engine::zones::{self, Tokens};
use sim_core::engine::{mana, turn};
use sim_core::human::mana as human_mana;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

// ================================================================== carried over from card_text_challenge.rs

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
fn elk_makes_no_mana_ai() {
    assert_eq!(elk_mana(false), Vec::<&str>::new(), "these lost all abilities and still make mana for the AI");
}

#[test]
fn elk_makes_no_mana_person() {
    assert_eq!(elk_mana(true), Vec::<&str>::new(), "these lost all abilities and still make mana for a person");
}

/// {T}: Add {C} is a separate ability of the painland and of every Talisman: it pays a {C} cost
#[test]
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
fn any_colour_outside_the_identity_ai() {
    assert_eq!(any_colour(false), Vec::<&str>::new(), "these add one mana of ANY color (a stolen blue spell)");
}

#[test]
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

#[test]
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
