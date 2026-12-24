//! The eighth round on copies (the seventh review: N1 to N4, O1 to O7).
//!
//! Three questions are asked of a permanent that lost its abilities, one test group each:
//! - which abilities does it have now (`Perm::ability_cd`): none;
//! - what is it (name, types, subtypes, colour, legendary): what the effect left;
//! - what would a copy, a blink or a return of it be (`Perm::cd`): the card.

use sim_core::cardcode::transform_away;
use sim_core::cards::{Colors, Types};
use sim_core::engine::{chars, values};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// Oko's +1: no Aura
fn oko(g: &mut Game, m: PermId) {
    transform_away(g, m, intern("elk")).unwrap();
}

/// the same effect from an Aura on m (Kenrith's Transformation, Reprobation, Darksteel Mutation)
fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) {
    let p = if g.perm(m).owner == P0 { P1 } else { P0 };
    let a = perm(g, p, name);
    g.perm_mut(a).attached = Some(m);
    g.auras.push(a);
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
}

fn kinds(g: &Game, m: PermId) -> (Types, Vec<&'static str>, Colors) {
    (chars::card_types(g, m), chars::subtypes(g, m), chars::colors(g, m))
}

// ---- what is it

#[test]
fn oko_makes_a_green_elk_that_keeps_its_other_types() {
    let mut g = game();
    let a = perm(&mut g, P1, "Sram, Senior Edificer");
    assert!(chars::has_subtype(&g, a, "dwarf"));
    oko(&mut g, a);
    assert_eq!(kinds(&g, a), (Types::CREATURE, vec!["elk"], Colors::from_letters("G")));
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    oko(&mut g, w);
    assert_eq!(chars::card_types(&g, w), Types::union(Types::ARTIFACT, Types::CREATURE));
}

#[test]
fn the_auras_take_the_other_card_types_too() {
    let mut g = game();
    let a = perm(&mut g, P1, "Wurmcoil Engine");
    aura(&mut g, a, "Kenrith's Transformation", "elk");
    assert_eq!(kinds(&g, a), (Types::CREATURE, vec!["elk"], Colors::from_letters("G")));
    assert!(!values::is_artifact_perm(&g, a));
    let b = perm(&mut g, P1, "Sram, Senior Edificer");
    aura(&mut g, b, "Reprobation", "coward");
    assert_eq!(kinds(&g, b), (Types::CREATURE, vec!["coward"], Colors::from_letters("W")));
    let c = perm(&mut g, P1, "Llanowar Elves");
    aura(&mut g, c, "Darksteel Mutation", "mutate");
    let art = Types::union(Types::ARTIFACT, Types::CREATURE);
    assert_eq!(kinds(&g, c), (art, vec!["insect"], Colors::from_letters("G")));
    assert!(values::is_artifact_perm(&g, c) && !chars::has_subtype(&g, c, "elf"));
}

#[test]
fn an_elk_is_no_dwarf_for_magda_and_a_tidebound_dwarf_still_is() {
    let mut g = game();
    perm(&mut g, P0, "Magda, Brazen Outlaw");
    let a = perm(&mut g, P0, "Sram, Senior Edificer");
    let base = values::epow(&g, a);
    assert_eq!(base, 3, "Magda's +1/+0");
    g.perm_mut(a).neutered = true; // Tidebinder: it loses its abilities and keeps its types
    assert_eq!(values::epow(&g, a), 3);
    g.perm_mut(a).neutered = false;
    oko(&mut g, a);
    assert_eq!(values::epow(&g, a), 3, "a 3/3 Elk, no Dwarf");
}

#[test]
fn a_tidebound_human_is_a_human_and_an_elk_is_not() {
    let mut g = game();
    let a = perm(&mut g, P0, "Mother of Runes");
    assert!(values::card_tag(&g, a, sim_core::tag::Tag::Human));
    g.perm_mut(a).neutered = true;
    assert!(values::card_tag(&g, a, sim_core::tag::Tag::Human));
    g.perm_mut(a).neutered = false;
    oko(&mut g, a);
    assert!(!values::card_tag(&g, a, sim_core::tag::Tag::Human));
}

#[test]
fn a_face_down_permanent_has_no_types_colour_or_name_of_its_card() {
    let mut g = game();
    let c = card(&g, "Sram, Senior Edificer");
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, P0, c).unwrap();
    assert_eq!(kinds(&g, m), (Types::CREATURE, vec![], Colors::NONE));
    assert!(!values::is_called(&g, m, "Sram, Senior Edificer"));
}

// ---- what would a copy, a blink or a return be

#[test]
fn a_copy_of_a_permanent_without_abilities_is_rated_as_the_card() {
    for name in ["Sol Ring", "Cursed Mirror", "Plague Stinger", "Skithiryx, the Blight Dragon", "Archon of Cruelty"] {
        let mut g = game();
        g.player_mut(P0).poison = 5;
        let a = perm(&mut g, P1, name);
        let v = values::pval_copied(&g, a);
        if g.is_creature(a) {
            oko(&mut g, a);
        } else {
            g.perm_mut(a).neutered = true;
        }
        assert_eq!(values::pval_copied(&g, a), v, "{name}");
    }
}

#[test]
fn cloud_returned_from_under_an_elk_searches_again() {
    let mut g = game();
    let a = perm(&mut g, P0, "Cloud, Midgar Mercenary");
    let eq = card(&g, "Sword of Fire and Ice");
    g.player_mut(P0).library.push(eq);
    let v = sim_core::impls::cloud::reenter_value(&g, P0, a);
    assert!(v > 0.0);
    oko(&mut g, a);
    assert_eq!(sim_core::impls::cloud::reenter_value(&g, P0, a), v);
}
