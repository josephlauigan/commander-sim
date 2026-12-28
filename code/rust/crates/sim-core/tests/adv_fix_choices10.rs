//! Independent round-eight review. Oracle source: code/data/scryfall_cache.json.
//! Ignored tests describe open defects and must fail when explicitly run.

use sim_core::ai::{act, brain};
use sim_core::cards::Colors;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, mana};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::impls::combos;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const EDGAR: &str = "edgar-markov-mardu-vampires";
const SISAY: &str = "sisay-legends-toolbox";

fn board(deck: &str) -> Game {
    let mut g = table_with(&[deck, "krenko-mono-red-goblins"], 1, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn person(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P, h.clone());
    h
}

#[test]
fn big_score_is_offered_with_one_real_discard_and_refused_without_one() {
    for other in [false, true] {
        let mut g = board(EDGAR);
        lands(&mut g, P, "Mountain", 4, false);
        let score = hand(&mut g, P, &["Big Score"])[0];
        if other {
            hand(&mut g, P, &["Swamp"]);
        }
        let options = brain::main_options(&mut g, P, false).unwrap();
        let offer = options.iter().find(|o| o.label == "Big Score");
        assert_eq!(offer.is_some(), other);
        if let Some(o) = offer {
            assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
            assert!(g.player(P).gy.contains(&score));
            assert_eq!(g.player(P).treasures, 2);
        }
    }
}

/// Free casts, impulse, graveyard and casts of a card copy still pay a mandatory additional cost (118.9d).
#[test]
fn the_shared_cast_entry_pays_a_sacrifice_exactly_once_in_each_zone() {
    for zone in ["hand", "exile", "gy", "escape", "lib", "copy"] {
        for human in [false, true] {
            let mut g = board("mikaeus");
            if human {
                person(&mut g);
            }
            let first = token(&mut g, P, 1);
            let second = token(&mut g, P, 1);
            let c = take(&mut g, P, "Village Rites");
            match zone {
                "hand" => g.player_mut(P).hand.push(c),
                "exile" => g.player_mut(P).exile.push(c),
                "gy" | "escape" => g.player_mut(P).gy.push(c),
                _ => {}
            }
            let out = cast::cast_card(&mut g, P, c, zone, Ctx::default()).unwrap();
            assert!(out.was_cast(), "{zone}, human {human}");
            assert_eq!(
                usize::from(g.perm(first).on_bf) + usize::from(g.perm(second).on_bf),
                1,
                "{zone}, human {human}"
            );
        }
    }
}

#[test]
fn additional_cost_is_paid_even_if_the_spell_is_countered() {
    let mut g = board("mikaeus");
    let food = token(&mut g, P, 1);
    let chalice = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(1));
    let c = hand(&mut g, P, &["Village Rites"])[0];
    let out = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert_eq!(out, cast::CastOutcome::Countered);
    assert!(!g.perm(food).on_bf);
}

#[test]
fn an_explicitly_paid_extra_cost_is_not_charged_again() {
    let mut g = board("mikaeus");
    let food = token(&mut g, P, 1);
    let c = hand(&mut g, P, &["Village Rites"])[0];
    assert!(cast::additional_cost(&mut g, P, c, false).unwrap());
    assert!(!g.perm(food).on_bf);
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx { extra_paid: true, ..Ctx::default() }).unwrap().was_cast());
}

#[test]
#[ignore = "engine audit: compiled sacrifice costs exclude the commander"]
fn a_sacrifice_cost_can_take_the_only_commander() {
    let mut g = board(SISAY);
    let m = perm(&mut g, P, "Sisay, Weatherlight Captain");
    g.perm_mut(m).is_cmd = true;
    let c = hand(&mut g, P, &["Culling the Weak"])[0];
    assert!(cast::castable(&g, P, c, "hand"), "a commander is a legal sacrifice");
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap().was_cast());
    assert!(!g.perm(m).on_bf);
}

#[test]
#[ignore = "engine audit: sacrifice-or-pay ignores Treasures"]
fn stir_up_trouble_can_take_a_treasure_instead_of_four_mana() {
    let mut g = board("mikaeus");
    g.player_mut(P).treasures = 1;
    lands(&mut g, P, "Swamp", 1, false);
    let target = perm(&mut g, Q, "Grave Titan");
    let c = hand(&mut g, P, &["Stir Up Trouble"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[target], 0, None).unwrap());
    assert!(!g.perm(target).on_bf);
    assert_eq!(g.player(P).treasures, 0);
}

#[test]
#[ignore = "engine audit: sacrifice candidates omit planeswalkers"]
fn silence_the_echo_can_take_a_planeswalker() {
    let mut g = board("mikaeus");
    let food = perm(&mut g, P, "Liliana of the Veil");
    lands(&mut g, P, "Swamp", 2, false);
    let target = perm(&mut g, Q, "Grave Titan");
    let c = hand(&mut g, P, &["Silence the Echo"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[target], 0, None).unwrap());
    assert!(!g.perm(food).on_bf);
    assert!(!g.perm(target).on_bf);
}

#[test]
#[ignore = "engine audit: tag tokens have fixed count and no Elf Warrior types"]
fn elven_ambush_makes_one_elf_warrior_for_each_elf() {
    for name in ["Elven Ambush", "Elvish Promenade"] {
        let mut g = board("marwyn-mono-green-elves");
        for elf in ["Llanowar Elves", "Elvish Mystic", "Priest of Titania"] {
            perm(&mut g, P, elf);
        }
        let c = hand(&mut g, P, &[name])[0];
        assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap().was_cast());
        let tokens: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(tokens.len(), 3, "{name}");
        for m in tokens {
            assert_eq!(sim_core::engine::values::colors_of(&g, m), Colors::from_letters("G"));
            assert!(sim_core::engine::values::has_type(&g, m, "elf"), "{name}");
            assert!(sim_core::engine::values::has_type(&g, m, "warrior"), "{name}");
        }
    }
}

fn cruise(countered: bool) -> (Game, usize) {
    let mut g = board("tatyova-simic-landfall");
    let sphere = perm(&mut g, Q, "Damping Sphere");
    let previous = card(&g, "Memnite");
    g.player_mut(P).turn_casts = Some((g.turn_stamp(), vec![previous; 2]));
    let island = card(&g, "Island");
    g.player_mut(P).gy = vec![island; 12];
    lands(&mut g, P, "Island", 1, false);
    let c = hand(&mut g, P, &["Treasure Cruise"])[0];
    let cost = mana::cost_of(&g, P, c);
    assert_eq!(cost.total(), 1);
    assert!(mana::pay_spell(&mut g, P, c, &cost, false).unwrap().ok());
    if countered {
        let chalice = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(8));
    }
    assert!(g.perm(sphere).on_bf);
    let result = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert_eq!(result, if countered { cast::CastOutcome::Countered } else { cast::CastOutcome::Resolved });
    (g, 9)
}

#[test]
fn delve_under_damping_sphere_exiles_exactly_the_generic_cost() {
    let (g, expected) = cruise(false);
    assert_eq!(g.player(P).exile.len(), expected);
    assert_eq!(g.player(P).gy.len(), 12 - expected + 1);
}

#[test]
#[ignore = "engine audit: cast-counter returns before paying delve"]
fn delve_is_paid_even_when_the_spell_is_countered() {
    let (g, expected) = cruise(true);
    assert_eq!(g.player(P).exile.len(), expected, "delve is paid while casting (702.66a)");
}

#[test]
fn querying_a_restricted_line_keeps_the_real_game_and_person_unchanged() {
    let mut g = board("kinnan-simic-mana-combo");
    lands(&mut g, P, "Island", 3, false);
    lands(&mut g, P, "Forest", 2, false);
    for name in ["Kinnan, Bonder Prodigy", "Hullbreaker Horror", "Sol Ring"] {
        perm(&mut g, P, name);
    }
    hand(&mut g, P, &["Talisman of Curiosity"]);
    perm(&mut g, Q, "Damping Sphere");
    let h = person(&mut g);
    g.player_mut(P).pool.add('U', 10);
    g.player_mut(P).pool.add('G', 10);
    g.log = Some(vec!["before".to_string()]);
    let before = (g.rng.clone(), format!("{:?}", g.players), g.log.clone(), g.work);
    let i = combos::combo_index("Hullbreaker Horror + Kinnan + two rocks cast between each other").unwrap();
    for _ in 0..3 {
        assert!(combos::ready_to_go(&g, P, i));
    }
    assert_eq!(before, (g.rng.clone(), format!("{:?}", g.players), g.log.clone(), g.work));
    assert!(h.asked().is_empty(), "a trial must not ask the real person");
}

/// Convoke can use a summoning-sick creature, but cannot use its colourless body for a coloured pip.
#[test]
fn convoke_accepts_summoning_sickness_and_respects_colours() {
    let mut g = board(SISAY);
    let m = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(m).sick = true;
    assert!(mana::can_pay(&g, P, 0, "G", true));
    assert!(!mana::can_pay(&g, P, 0, "W", true));
    assert!(mana::pay(&mut g, P, 0, "G", true).unwrap().ok());
    assert!(g.perm(m).tapped);
}

/// Nyxbloom triples the original Gravecrawler's Altar mana as well as the mana from any tokens.
#[test]
#[ignore = "engine audit: loop tax ignores the doubled original Altar mana"]
fn gravecrawler_can_pay_a_tax_from_the_tripled_altar_mana() {
    let mut g = board("teysa-orzhov-aristocrats");
    for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist", "Nyxbloom Ancient"] {
        perm(&mut g, P, n);
    }
    perm(&mut g, Q, "Sphere of Resistance");
    let i = combos::combo_index("Gravecrawler + Phyrexian Altar").unwrap();
    assert!(combos::ready_to_go(&g, P, i), "three Altar mana pay the two-mana recast");
}

#[test]
#[ignore = "engine audit: Scepter yield checks unmodified rock mana before counting doublers"]
fn scepter_can_loop_from_one_tripled_sol_ring() {
    let mut g = board("jin_gitaxias");
    let m = perm(&mut g, P, "Isochron Scepter");
    let c = take(&mut g, P, "Dramatic Reversal");
    g.player_mut(P).exile.push(c);
    g.perm_mut(m).data.set(DataKey::Imprint, Val::Card(c));
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Nyxbloom Ancient");
    hand(&mut g, P, &["Walking Ballista"]);
    perm(&mut g, Q, "Sphere of Resistance");
    lands(&mut g, P, "Island", 3, false);
    let i = combos::combo_index("Isochron Scepter").unwrap();
    assert!(combos::ready_to_go(&g, P, i), "six mana pay activation two plus copy tax one");
}
