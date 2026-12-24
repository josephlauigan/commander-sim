//! Call of the Conclave ({G}{W} sorcery, "Create a 3/3 green Centaur creature token."), as the Trostani deck uses it. Every
//! expected number comes from the Oracle texts of the cards named, not from what the engine printed.

mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::values::{epow, etgh, has_type};
use sim_core::state::{Ctx, Step};

const CALL: &str = "Call of the Conclave";
const TROSTANI: &str = "Trostani, Selesnya's Voice";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    lands(&mut g, P0, "Forest", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    g
}

fn centaurs(g: &Game) -> Vec<PermId> {
    g.player(P0).perms.iter().copied().filter(|&m| g.is_creature(m) && has_type(g, m, "centaur")).collect()
}

fn cast(g: &mut Game) -> bool {
    let c = hand(g, P0, &[CALL])[0];
    let ok = cast_card(g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap();
    flush_triggers(g).unwrap();
    ok
}

/// "Create a 3/3 green Centaur creature token.": one token, 3/3, and the sorcery goes to the graveyard
#[test]
fn it_makes_a_three_three_centaur() {
    let mut g = tbl();
    assert!(cast(&mut g));
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 1);
    assert!(g.is_creature(cs[0]));
    assert_eq!((epow(&g, cs[0]), etgh(&g, cs[0])), (3, 3));
    assert!(g.player(P0).gy.contains(&card(&g, CALL)), "a sorcery: into the graveyard");
}

/// the AI's main-phase option for the card, if it offers one
fn ai_option(g: &mut Game) -> Option<sim_core::hooks::Opt> {
    sim_core::ai::brain::main_options(g, P0, false).unwrap().into_iter().find(|o| o.label.contains(CALL))
}

/// {G}{W}: with a Forest and a Plains and the card in hand the AI is offered the cast, and casting it pays both lands and
/// makes the Centaur
#[test]
fn the_ai_casts_it_with_a_forest_and_a_plains() {
    let mut g = tbl();
    hand(&mut g, P0, &[CALL]);
    let o = ai_option(&mut g).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert_eq!(centaurs(&g).len(), 1);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "both lands paid for it");
}

/// two Forests have no white mana: the AI is offered nothing
#[test]
fn it_needs_white_mana_as_well_as_green() {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    lands(&mut g, P0, "Forest", 2, false);
    hand(&mut g, P0, &[CALL]);
    assert!(ai_option(&mut g).is_none());
}

/// Trostani: "Whenever another creature you control enters, you gain life equal to that creature's toughness": 3
#[test]
fn trostani_gains_three_life() {
    let mut g = tbl();
    perm(&mut g, P0, TROSTANI);
    let before = g.player(P0).life;
    assert!(cast(&mut g));
    assert_eq!(g.player(P0).life, before + 3);
}

/// Doubling Season: "If an effect would create one or more tokens under your control, it creates twice that many": two
/// Centaurs, and Trostani gains 3 for each
#[test]
fn doubling_season_makes_two_and_trostani_gains_six() {
    let mut g = tbl();
    perm(&mut g, P0, TROSTANI);
    perm(&mut g, P0, "Doubling Season");
    let before = g.player(P0).life;
    assert!(cast(&mut g));
    assert_eq!(centaurs(&g).len(), 2);
    assert_eq!(g.player(P0).life, before + 6);
}

/// Cathars' Crusade: "Whenever a creature enters under your control, put a +1/+1 counter on each creature you control": the
/// token is a creature entering, and gets the counter itself
#[test]
fn cathars_crusade_puts_a_counter_on_the_token() {
    let mut g = tbl();
    perm(&mut g, P0, "Cathars' Crusade");
    assert!(cast(&mut g));
    let cs = centaurs(&g);
    assert_eq!(g.perm(cs[0]).plus, 1);
    assert_eq!(epow(&g, cs[0]), 4);
}

/// Black Panther: "Whenever Black Panther or another creature you control enters, put a +1/+1 counter on target land you
/// control": the token entering adds one (the Panther's own entry adds the other)
#[test]
fn black_panther_puts_a_counter_on_a_land_for_the_token() {
    let mut g = tbl();
    perm(&mut g, P0, "Black Panther, Wakandan King");
    let on = |g: &Game| g.player(P0).lands.iter().map(|&l| g.perm(l).plus).sum::<i32>();
    let before = on(&g);
    assert!(cast(&mut g));
    assert_eq!(on(&g), before + 1);
}

/// Populate: "create a token that's a copy of a creature token you control": the Centaur is a 3/3 copy
#[test]
fn populate_copies_the_centaur() {
    let mut g = tbl();
    assert!(cast(&mut g));
    sim_core::impls::zur::populate(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 2);
    assert!(cs.iter().all(|&m| (epow(&g, m), etgh(&g, m)) == (3, 3)));
}
