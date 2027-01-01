//! Mana abilities whose cost includes mana (`engine::activation`): the inventory of them against the Oracle text, and
//! what each one does for the AI and for a person tapping by hand.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::activation::activation;
use sim_core::engine::mana::{can_pay, can_pay_spell, next_turn_mana, pay, pay_spell, total_mana};
use sim_core::human::mana::{self as hm, Spending};
use sim_core::state::{DataKey, Step, Val};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn board() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g.active = Some(P0);
    g
}

fn on(g: &mut Game, name: &str) -> PermId {
    if g.db.get(card(g, name)).land { lands(g, P0, name, 1, false)[0] } else { perm(g, P0, name) }
}

fn with(names: &[&str]) -> Game {
    let mut g = board();
    for n in names {
        on(&mut g, n);
    }
    g
}

fn find(g: &Game, name: &str) -> PermId {
    let pl = g.player(P0);
    pl.lands.iter().chain(&pl.perms).copied().find(|&m| g.perm(m).name == name).unwrap()
}

/// the person taps the first source listed under a name starting with `name` for `colour`
fn tap(g: &mut Game, name: &str, colour: Option<char>) -> Option<String> {
    let s = hm::sources(g, P0);
    let id = s.iter().find(|x| x.name.starts_with(name)).unwrap_or_else(|| panic!("no source {name}: {s:?}")).id;
    hm::tap(g, P0, id as i64, colour).unwrap()
}

/// the person taps the ability of `name` that costs mana (where it has a plain one too)
fn activate(g: &mut Game, name: &str, colour: Option<char>) -> Option<String> {
    let s = hm::sources(g, P0);
    let of: Vec<_> = s.iter().filter(|x| x.name.starts_with(name)).collect();
    let id = of.last().unwrap_or_else(|| panic!("no source {name}: {s:?}")).id;
    hm::tap(g, P0, id as i64, colour).unwrap()
}

/// the person's automatic payment, then the cost out of the pool
fn auto(g: &mut Game, generic: u32, pips: &str) -> bool {
    hm::tap_to_pay(g, P0, generic, pips).unwrap() && hm::pay_from_pool(g, P0, generic, pips).is_none()
}

// ------------------------------------------------------------------ the inventory
/// an Oracle line that is a mana ability with mana in its cost: the cost has a mana symbol and the effect adds mana
/// (not a token's quoted ability); "{G}, {T}: Untap target Elf" is Wirewood Lodge's, which makes mana through it
fn costs_mana(line: &str) -> bool {
    let mut body = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => body.push(c),
            _ => {}
        }
    }
    let unquoted: String = body.split('"').step_by(2).collect();
    let Some((cost, effect)) = unquoted.split_once(':') else { return false };
    let mana = cost.split('{').skip(1).filter_map(|s| s.split_once('}').map(|x| x.0)).any(|s| {
        s != "T"
            && s != "Q"
            && s.split('/').all(|h| h == "P" || h == "X" || "WUBRGCS".contains(h) || h.parse::<u32>().is_ok())
    });
    let adds = effect.split(|c: char| !c.is_alphabetic()).any(|w| w.eq_ignore_ascii_case("add"));
    mana && adds
}

#[test]
fn every_mana_ability_with_mana_in_its_cost_has_an_activation() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/scryfall_cache.json");
    let cache: Value = serde_json::from_str(&std::fs::read_to_string(data).unwrap()).unwrap();
    let g = board();
    let faces_of: std::collections::HashMap<&str, &str> = cache
        .as_object()
        .unwrap()
        .values()
        .flat_map(|r| r["card_faces"].as_array().into_iter().flatten())
        .filter_map(|f| Some((f["name"].as_str()?, f["oracle_text"].as_str()?)))
        .collect();
    let (mut with_cost, mut no_text) = (vec![], vec![]);
    for d in g.db.iter() {
        let name = &*d.name;
        let record = &cache[name.to_lowercase().as_str()];
        let record =
            if record.is_null() { &cache[name.split(" // ").next().unwrap().to_lowercase().as_str()] } else { record };
        // (a card of two faces holds its texts on them)
        let faces = record["card_faces"].as_array().into_iter().flatten().filter_map(|f| f["oracle_text"].as_str());
        let text: Vec<&str> = record["oracle_text"].as_str().into_iter().chain(faces).collect();
        // (a back face listed as a card of its own)
        let back = faces_of.get(name).copied();
        if record.is_null() && back.is_none() {
            no_text.push(name.to_string());
            continue;
        }
        let text = text.into_iter().chain(back).collect::<Vec<_>>().join("\n");
        if text.lines().any(costs_mana) {
            with_cost.push(name.to_string());
        }
    }
    with_cost.sort();
    let lacking: Vec<&String> = with_cost.iter().filter(|n| activation(n).is_none()).collect();
    assert!(lacking.is_empty(), "no activation entry: {lacking:?}");
    // the table has nothing else but Wirewood Lodge
    let extra: Vec<&str> =
        g.db.iter()
            .map(|d| &*d.name)
            .filter(|n| activation(n).is_some() && !with_cost.iter().any(|x| x == n) && *n != "Wirewood Lodge")
            .collect();
    assert!(extra.is_empty(), "an entry the text has no such ability for: {extra:?}");
    assert!(with_cost.len() >= 40, "{}", with_cost.len());
    no_text.sort();
    // (custom or token entries with no record)
    assert!(no_text.len() <= 6, "{no_text:?}");
}

// ------------------------------------------------------------------ pairs
const PAIRS: [(&str, &str); 15] = [
    ("Azorius Signet", "WU"),
    ("Dimir Signet", "UB"),
    ("Rakdos Signet", "BR"),
    ("Boros Signet", "RW"),
    ("Orzhov Signet", "WB"),
    ("Golgari Signet", "BG"),
    ("Simic Signet", "GU"),
    ("Selesnya Signet", "GW"),
    ("Izzet Signet", "UR"),
    ("Skycloud Expanse", "WU"),
    ("Sungrass Prairie", "GW"),
    ("Ferrous Lake", "UR"),
    ("Shadowblood Ridge", "BR"),
    ("Darkwater Catacombs", "UB"),
    ("Talon Gates of Madara", ""),
];

#[test]
fn a_pair_source_makes_one_of_each_for_one() {
    for (name, pair) in PAIRS.iter().filter(|x| !x.1.is_empty()) {
        let mut g = with(&["Mountain", name]);
        assert_eq!(total_mana(&g, P0, false), 2, "{name}");
        assert!(can_pay(&g, P0, 0, pair, false), "{name}");
        assert!(can_pay(&g, P0, 2, "", false), "{name}");
        assert!(!can_pay(&g, P0, 1, pair, false), "{name}");
        let source = find(&g, name);
        let mut h = g.clone();
        assert!(pay(&mut g, P0, 0, pair, false).unwrap().ok(), "{name}");
        assert!(g.perm(source).tapped && g.perm(find(&g, "Mountain")).tapped, "{name}");
        assert_eq!(g.mana_spent, 2, "{name}");
        seat(&mut h, P0, vec![]);
        assert!(tap(&mut h, name, None).is_some(), "{name}: nothing to activate it with");
        assert_eq!(tap(&mut h, "Mountain", None), None, "{name}");
        assert_eq!(tap(&mut h, name, None), None, "{name}");
        let shown: String = "WUBRG".chars().filter(|&c| pair.contains(c)).map(|c| format!("{{{c}}}")).collect();
        assert_eq!(pool_text(&h, P0), shown, "{name}");
    }
}

// ------------------------------------------------------------------ hybrid filter lands
const HYBRID: [(&str, &str, &str); 7] = [
    ("Rugged Prairie", "Mountain", "RW"),
    ("Fetid Heath", "Swamp", "WB"),
    ("Cascade Bluffs", "Island", "UR"),
    ("Flooded Grove", "Forest", "GU"),
    ("Graven Cairns", "Swamp", "BR"),
    ("Mystic Gate", "Plains", "WU"),
    ("Twilight Mire", "Forest", "BG"),
];

#[test]
fn a_hybrid_filter_land_turns_one_of_its_colours_into_any_two_of_them() {
    for (name, payer, pair) in HYBRID {
        let (a, b) = (&pair[..1], &pair[1..]);
        let g = with(&[payer, name]);
        assert_eq!(total_mana(&g, P0, false), 2, "{name}");
        for cost in [format!("{a}{a}"), format!("{a}{b}"), format!("{b}{b}")] {
            let mut h = g.clone();
            assert!(can_pay(&h, P0, 0, &cost, false), "{name} {cost}");
            assert!(pay(&mut h, P0, 0, &cost, false).unwrap().ok(), "{name} {cost}");
            assert!(h.perm(find(&h, name)).tapped && h.perm(find(&h, payer)).tapped, "{name} {cost}");
            let mut h = g.clone();
            seat(&mut h, P0, vec![]);
            assert!(auto(&mut h, 0, &cost), "{name} {cost}");
        }
        // a colour that is neither half can't pay it: only its plain {C} is left
        let other = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
            .into_iter()
            .find(|l| {
                !pair.contains(
                    ["W", "U", "B", "R", "G"]
                        [["Plains", "Island", "Swamp", "Mountain", "Forest"].iter().position(|x| x == l).unwrap()],
                )
            })
            .unwrap();
        let g = with(&[other, name]);
        assert!(!can_pay(&g, P0, 0, &format!("{a}{a}"), false), "{name} with {other}");
        assert!(can_pay(&g, P0, 2, "", false), "{name} with {other}");
        // by hand: the person chooses the two colours
        let mut g = with(&[payer, name]);
        let (ca, cb) = (a.chars().next().unwrap(), b.chars().next().unwrap());
        seat(
            &mut g,
            P0,
            vec![by_text(if cb == 'W' {
                "W"
            } else if cb == 'U' {
                "U"
            } else if cb == 'B' {
                "B"
            } else if cb == 'R' {
                "R"
            } else {
                "G"
            })],
        );
        assert_eq!(tap(&mut g, payer, None), None, "{name}");
        assert_eq!(activate(&mut g, name, Some(ca)), None, "{name}");
        let shown = pool_text(&g, P0);
        assert!(shown.contains(&format!("{{{ca}}}")) && shown.contains(&format!("{{{cb}}}")), "{name}: {shown}");
    }
}

// ------------------------------------------------------------------ {1}: one mana of any colour
const ANY_WITH_C: [&str; 8] = [
    "Abstergo Entertainment",
    "Talon Gates of Madara",
    "The Mycosynth Gardens",
    "Conduit Pylons",
    "Crystal Grotto",
    "Hidden Grotto",
    "Surveillance Room",
    "Prismatic Lens",
];

#[test]
fn a_colour_for_one_costs_the_payer_its_mana() {
    for name in ANY_WITH_C {
        let g = with(&["Mountain", name]);
        assert_eq!(total_mana(&g, P0, false), 2, "{name}: {{R}} and its own {{C}}");
        assert!(can_pay(&g, P0, 0, "U", false), "{name}");
        assert!(can_pay(&g, P0, 0, "RC", false), "{name}");
        assert!(!can_pay(&g, P0, 1, "U", false), "{name}: the {{R}} went into it");
        let mut h = g.clone();
        assert!(pay(&mut h, P0, 0, "U", false).unwrap().ok(), "{name}");
        assert!(h.perm(find(&h, name)).tapped && h.perm(find(&h, "Mountain")).tapped, "{name}");
        assert_eq!(h.mana_spent, 1, "{name}");
        let mut h = g.clone();
        seat(&mut h, P0, vec![]);
        assert_eq!(tap(&mut h, "Mountain", None), None, "{name}");
        assert_eq!(activate(&mut h, name, Some('U')), None, "{name}");
        assert_eq!(pool_text(&h, P0), "{U}", "{name}");
        // its plain {C} costs nothing
        let mut h = g.clone();
        seat(&mut h, P0, vec![]);
        assert_eq!(tap(&mut h, name, Some('C')), None, "{name}");
        assert_eq!(pool_text(&h, P0), "{C}", "{name}");
    }
}

#[test]
fn mana_cylix_and_the_boulder_have_no_plain_mana() {
    for name in ["Mana Cylix", "Giant's Boulder"] {
        let g = with(&["Mountain", name]);
        assert_eq!(total_mana(&g, P0, false), 1, "{name}");
        assert!(can_pay(&g, P0, 0, "U", false), "{name}");
        assert!(!can_pay(&g, P0, 2, "", false), "{name}");
        let mut h = g.clone();
        seat(&mut h, P0, vec![]);
        assert!(auto(&mut h, 0, "U"), "{name}");
    }
}

#[test]
fn chromatic_star_is_sacrificed_as_a_last_resort_and_draws() {
    let mut g = with(&["Mountain", "Chromatic Star"]);
    assert_eq!(total_mana(&g, P0, false), 1);
    let hand = g.player(P0).hand.len();
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 1, "", false).unwrap().ok());
    assert!(h.perm(find(&h, "Chromatic Star")).on_bf, "a generic cost leaves the Star");
    assert!(pay(&mut g, P0, 0, "U", false).unwrap().ok());
    assert!(!g.player(P0).perms.iter().any(|&m| g.perm(m).name == "Chromatic Star"), "sacrificed");
    assert_eq!(g.player(P0).hand.len(), hand + 1, "it draws as it dies");
    // a person is asked before an automatic payment sacrifices it
    let mut g = with(&["Mountain", "Chromatic Star"]);
    seat(&mut g, P0, vec![no()]);
    assert!(!hm::tap_to_pay(&mut g, P0, 0, "U").unwrap());
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).name == "Chromatic Star"));
}

#[test]
fn hydro_channelers_mana_is_for_instants_and_sorceries() {
    let g = with(&["Mountain", "Hydro-Channeler"]);
    let (bolt, rock) = (card(&g, "Lightning Bolt"), card(&g, "Sol Ring"));
    assert!(sim_core::testkit::parts::can_pay_spell(&g, P0, bolt, 1, "U", false), "its plain {{U}}");
    assert!(sim_core::testkit::parts::can_pay_spell(&g, P0, bolt, 0, "G", false), "{{1}}: any colour");
    assert!(!sim_core::testkit::parts::can_pay_spell(&g, P0, rock, 0, "U", false));
    assert!(!can_pay(&g, P0, 0, "G", false));
    let mut h = g.clone();
    assert!(sim_core::testkit::parts::pay_spell(&mut h, P0, bolt, 0, "G", false).unwrap());
    assert!(h.perm(find(&h, "Mountain")).tapped && h.perm(find(&h, "Hydro-Channeler")).tapped);
    let mut h = g.clone();
    seat(&mut h, P0, vec![]);
    h.player_mut(P0).pool.spending = Some(Spending::Card(rock));
    assert_eq!(tap(&mut h, "Mountain", None), None);
    assert_eq!(activate(&mut h, "Hydro-Channeler", Some('G')), None);
    assert!(hm::pay_from_pool(&mut h, P0, 0, "G").is_some(), "not for an artifact");
}

#[test]
fn wickermaw_and_manaworker_filter_once_a_turn_without_tapping() {
    for name in ["Foraging Wickermaw", "Salvaged Manaworker"] {
        let mut g = with(&["Mountain", "Mountain", name]);
        assert_eq!(total_mana(&g, P0, false), 2, "{name}");
        assert!(can_pay(&g, P0, 0, "UR", false), "{name}");
        assert!(!can_pay(&g, P0, 0, "UU", false), "{name}: once");
        assert!(pay(&mut g, P0, 0, "U", false).unwrap().ok(), "{name}");
        assert!(!g.perm(find(&g, name)).tapped, "{name}: no {{T}} in the cost");
        assert!(!can_pay(&g, P0, 0, "U", false), "{name}: once each turn");
        let mut g = with(&["Mountain", "Mountain", name]);
        seat(&mut g, P0, vec![]);
        assert_eq!(tap(&mut g, "Mountain", None), None);
        assert_eq!(activate(&mut g, name, Some('U')), None, "{name}");
        assert_eq!(pool_text(&g, P0), "{U}", "{name}");
        assert_eq!(tap(&mut g, "Mountain", None), None);
        assert!(!hm::sources(&g, P0).iter().any(|s| s.name.starts_with(name)), "{name}: once each turn");
    }
}

#[test]
fn initiates_of_the_ebon_hand_turns_mana_black_three_times() {
    let mut g = with(&["Mountain", "Mountain", "Mountain", "Mountain", "Initiates of the Ebon Hand"]);
    assert_eq!(total_mana(&g, P0, false), 4);
    assert!(can_pay(&g, P0, 1, "BBB", false));
    assert!(!can_pay(&g, P0, 0, "BBBB", false), "a fourth use would cost the creature");
    assert!(pay(&mut g, P0, 1, "BBB", false).unwrap().ok());
}

#[test]
fn a_person_may_take_the_fourth_black_and_lose_the_initiates_at_the_end_step() {
    let mut g = with(&["Mountain", "Mountain", "Mountain", "Mountain", "Initiates of the Ebon Hand"]);
    let initiates = find(&g, "Initiates of the Ebon Hand");
    seat(&mut g, P0, (0..8).map(|_| pick(0)).collect());
    for _ in 0..4 {
        assert_eq!(tap(&mut g, "Mountain", None), None);
    }
    for _ in 0..4 {
        assert_eq!(tap(&mut g, "Initiates", Some('B')), None);
    }
    assert!(g.perm(initiates).on_bf, "not before the end step");
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(!g.perm(initiates).on_bf);
}

#[test]
fn bog_witch_discards_for_three_black() {
    let mut g = with(&["Swamp", "Bog Witch"]);
    assert_eq!(total_mana(&g, P0, false), 1, "no card to discard");
    hand(&mut g, P0, &["Lightning Bolt"]);
    assert_eq!(total_mana(&g, P0, false), 3);
    assert!(can_pay(&g, P0, 0, "BBB", false));
    let gy = g.player(P0).gy.len();
    assert!(pay(&mut g, P0, 0, "BBB", false).unwrap().ok());
    assert_eq!((g.player(P0).hand.len(), g.player(P0).gy.len()), (0, gy + 1));
}

#[test]
fn arena_of_glory_is_exerted_for_two_red() {
    let mut g = with(&["Mountain", "Arena of Glory"]);
    let arena = find(&g, "Arena of Glory");
    assert_eq!(total_mana(&g, P0, false), 2);
    assert!(pay(&mut g.clone(), P0, 0, "RR", false).unwrap().ok());
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 0, "RR", false).unwrap().ok());
    assert!(h.perm(arena).data.int(DataKey::Frozen) == 0, "two red without exerting it");
    seat(&mut g, P0, vec![]);
    assert_eq!(tap(&mut g, "Mountain", None), None);
    assert_eq!(activate(&mut g, "Arena of Glory", Some('R')), None);
    assert_eq!(pool_text(&g, P0), "{R}{R}");
    assert!(g.perm(arena).data.int(DataKey::Frozen) > 0, "exerted");
}

#[test]
fn castle_garenbrig_makes_six_green_for_creatures() {
    let g = with(&["Forest", "Forest", "Forest", "Forest", "Castle Garenbrig"]);
    let (bear, rock) = (card(&g, "Llanowar Elves"), card(&g, "Sol Ring"));
    assert!(sim_core::testkit::parts::can_pay_spell(&g, P0, bear, 4, "GG", false), "six for a creature");
    assert!(!sim_core::testkit::parts::can_pay_spell(&g, P0, rock, 6, "", false), "not for an artifact");
    assert!(sim_core::testkit::parts::can_pay_spell(&g, P0, rock, 5, "", false), "its plain {{G}} and four Forests");
    let mut h = g.clone();
    assert!(sim_core::testkit::parts::pay_spell(&mut h, P0, bear, 4, "GG", false).unwrap());
    let mut h = g.clone();
    seat(&mut h, P0, vec![]);
    for _ in 0..4 {
        assert_eq!(tap(&mut h, "Forest", None), None);
    }
    assert_eq!(activate(&mut h, "Castle Garenbrig", Some('G')), None);
    h.player_mut(P0).pool.spending = Some(Spending::Card(rock));
    assert!(hm::pay_from_pool(&mut h.clone(), P0, 6, "").is_some(), "not for an artifact");
    h.player_mut(P0).pool.spending = Some(Spending::Card(bear));
    assert_eq!(hm::pay_from_pool(&mut h, P0, 4, "GG"), None);
}

#[test]
fn coffers_and_stronghold_count_swamps_less_their_cost() {
    let g = with(&["Swamp", "Swamp", "Swamp", "Swamp", "Cabal Coffers"]);
    assert_eq!(total_mana(&g, P0, false), 6, "four Swamps pay {{2}} and get four back");
    assert!(can_pay(&g, P0, 0, "BBBBBB", false));
    assert!(!can_pay(&g, P0, 7, "", false));
    let mut h = g.clone();
    seat(&mut h, P0, vec![]);
    assert!(auto(&mut h, 0, "BBBBBB"));
    let g = with(&["Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Cabal Stronghold"]);
    assert_eq!(total_mana(&g, P0, false), 7, "five Swamps, {{3}}, five back");
    assert_eq!(total_mana(&with(&["Cabal Coffers"]), P0, false), 0);
    assert_eq!(total_mana(&with(&["Cabal Stronghold"]), P0, false), 1, "its {{C}}");
}

#[test]
fn nykthos_counts_devotion_to_the_chosen_colour() {
    let mut g = with(&["Swamp", "Swamp", "Nykthos, Shrine to Nyx"]);
    perm(&mut g, P0, "Gray Merchant of Asphodel");
    perm(&mut g, P0, "Gray Merchant of Asphodel");
    assert_eq!(total_mana(&g, P0, false), 4, "two Swamps into {{B}}{{B}}{{B}}{{B}}");
    assert!(can_pay(&g, P0, 0, "BBBB", false));
    assert!(!can_pay(&g, P0, 0, "UUU", false), "no devotion to blue");
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 0, "BBBB", false).unwrap().ok());
    seat(&mut g, P0, vec![]);
    assert_eq!(tap(&mut g, "Swamp", None), None);
    assert_eq!(tap(&mut g, "Swamp", None), None);
    assert_eq!(activate(&mut g, "Nykthos", Some('B')), None);
    assert_eq!(pool_text(&g, P0), "{B}{B}{B}{B}");
}

#[test]
fn three_tree_city_counts_the_chosen_type() {
    let mut g = with(&["Forest", "Forest", "Three Tree City"]);
    for _ in 0..4 {
        perm(&mut g, P0, "Llanowar Elves");
    }
    let city = find(&g, "Three Tree City");
    g.perm_mut(city).data.set(DataKey::Ctype, Val::Str(sim_core::sym::intern("elf")));
    for m in g.player(P0).perms.clone() {
        g.perm_mut(m).tapped = true;
    }
    assert_eq!(total_mana(&g, P0, false), 4, "two Forests into four");
    assert!(can_pay(&g, P0, 0, "UUUU", false));
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 0, "UUUU", false).unwrap().ok());
    seat(&mut g, P0, vec![]);
    assert_eq!(tap(&mut g, "Forest", None), None);
    assert_eq!(tap(&mut g, "Forest", None), None);
    assert_eq!(activate(&mut g, "Three Tree City", Some('U')), None);
    assert_eq!(pool_text(&g, P0), "{U}{U}{U}{U}");
}

#[test]
fn selvala_needs_green_and_makes_the_greatest_power() {
    let mut g = with(&["Forest", "Selvala, Heart of the Wilds"]);
    token(&mut g, P0, 5);
    assert_eq!(total_mana(&g, P0, false), 5);
    assert!(can_pay(&g, P0, 0, "WUBRG", false));
    let mut h = with(&["Mountain", "Selvala, Heart of the Wilds"]);
    token(&mut h, P0, 5);
    assert_eq!(total_mana(&h, P0, false), 1, "{{G}} can't be paid");
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 0, "WUBRG", false).unwrap().ok());
    seat(&mut g, P0, vec![picks(&[0]), pick(1), pick(2), pick(3), pick(4)]);
    assert_eq!(tap(&mut g, "Forest", None), None);
    assert_eq!(activate(&mut g, "Selvala", Some('W')), None);
    assert_eq!(hm::sources(&g, P0).iter().filter(|s| s.name.starts_with("Selvala")).count(), 0);
}

#[test]
fn uthros_needs_twelve_charge_and_blue() {
    let mut g = with(&["Island", "Uthros, Titanic Godcore", "Sol Ring", "Ornithopter", "Ornithopter", "Ornithopter"]);
    let uthros = find(&g, "Uthros, Titanic Godcore");
    let ring = find(&g, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    assert_eq!(total_mana(&g, P0, false), 2, "below twelve: its {{U}}");
    g.perm_mut(uthros).data.set(DataKey::Charge, Val::Int(12));
    assert_eq!(total_mana(&g, P0, false), 4, "{{U}} into {{U}} for each of four artifacts");
    assert!(can_pay(&g, P0, 0, "UUUU", false));
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 0, "UUUU", false).unwrap().ok());
}

#[test]
fn wirewood_lodge_untaps_an_elf_for_green() {
    let mut g = with(&["Forest", "Wirewood Lodge"]);
    for _ in 0..2 {
        perm(&mut g, P0, "Llanowar Elves");
    }
    let marwyn = perm(&mut g, P0, "Priest of Titania");
    assert_eq!(total_mana(&g, P0, false), 1 + 1 + 1 + 3 + 3 - 1, "the Priest twice, for {{G}}");
    let mut h = g.clone();
    assert!(pay(&mut h, P0, 7, "G", false).unwrap().ok());
    assert!(h.perm(marwyn).tapped);
    g.perm_mut(marwyn).tapped = true;
    assert_eq!(total_mana(&g, P0, false), 1 + 1 + 1 + 3 - 1, "a tapped Priest, untapped");
}

#[test]
fn wirewood_lodge_on_selvala_pays_for_both_abilities() {
    let mut g = with(&["Forest", "Forest", "Wirewood Lodge", "Selvala, Heart of the Wilds"]);
    token(&mut g, P0, 5);
    // {G} Selvala: five; {G} the Lodge untaps Selvala, {G} again: five
    assert_eq!(total_mana(&g, P0, false), 2 + 5 + 5 - 3);
    assert!(can_pay(&g, P0, 9, "", false));
    assert!(!can_pay(&g, P0, 10, "", false));
}

#[test]
fn marvin_has_selvalas_ability_and_pays_its_green() {
    let mut g = with(&["Forest", "Selvala, Heart of the Wilds", "Marvin, Murderous Mimic"]);
    token(&mut g, P0, 5);
    assert_eq!(total_mana(&g, P0, false), 1 + 4 + 4, "one {{G}} each");
    assert!(pay(&mut g, P0, 9, "", false).unwrap().ok());
    let mut h = with(&["Mountain", "Selvala, Heart of the Wilds", "Marvin, Murderous Mimic"]);
    token(&mut h, P0, 5);
    assert_eq!(total_mana(&h, P0, false), 1, "no {{G}}: neither");
}

// ------------------------------------------------------------------ with the other rules
#[test]
fn null_rod_stops_signets_and_a_next_turn_counts_them() {
    let mut g = with(&["Mountain", "Izzet Signet"]);
    assert_eq!(next_turn_mana(&g, P0), 2);
    perm(&mut g, P1, "Collector Ouphe");
    assert_eq!(total_mana(&g, P0, false), 1);
}

#[test]
fn next_turn_counts_what_an_activation_adds() {
    let g = with(&["Swamp", "Swamp", "Swamp", "Swamp", "Cabal Coffers"]);
    assert_eq!(next_turn_mana(&g, P0), 6);
}
