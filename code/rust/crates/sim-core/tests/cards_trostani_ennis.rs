//! Ennis, Debate Moderator ({1}{W} Human Cleric 1/1: "When Ennis enters, exile up to one other target creature you control. Return
//! that card to the battlefield under its owner's control at the beginning of the next end step. At the beginning of your end
//! step, if one or more cards were put into exile this turn, put a +1/+1 counter on Ennis"), as the Trostani deck uses it. Ennis's
//! own rules are checked in `cards_bulk_white.rs`; this file checks what it does beside Trostani, Doubling Season and the deck's X
//! creatures, and that the AI casts it from the deck's lands. Every expected number comes from the Oracle texts of the cards named.

mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::turn;
use sim_core::engine::values::card_name;
use sim_core::engine::zones::{self, Enter};
use sim_core::hooks::Opt;
use sim_core::state::{Ctx, Step};

const ENNIS: &str = "Ennis, Debate Moderator";
const TROSTANI: &str = "Trostani, Selesnya's Voice";
const WALL: &str = "Wall of Omens";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn cast_ennis(g: &mut Game) {
    let c = hand(g, P0, &[ENNIS])[0];
    assert!(cast_card(g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap());
    flush_triggers(g).unwrap();
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && card_name(g, m) == Some(name))
}

fn ai_option(g: &mut Game) -> Option<Opt> {
    sim_core::ai::brain::main_options(g, P0, false).unwrap().into_iter().find(|o| o.label.contains("Ennis"))
}

/// {1}{W}: with a Plains and a Forest the AI is offered the cast, pays both lands and gets the 1/1
#[test]
fn the_ai_casts_ennis_with_a_plains_and_a_forest() {
    let mut g = tbl();
    lands(&mut g, P0, "Plains", 1, false);
    lands(&mut g, P0, "Forest", 1, false);
    hand(&mut g, P0, &[ENNIS]);
    let o = ai_option(&mut g).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(on_bf(&g, P0, ENNIS).is_some());
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "both lands paid for it");
}

/// no white mana, no Ennis
#[test]
fn ennis_needs_white_mana() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 2, false);
    hand(&mut g, P0, &[ENNIS]);
    assert!(ai_option(&mut g).is_none());
}

/// Trostani gains 1 for Ennis (toughness 1). Wall of Omens is exiled and comes back at the end step: Trostani gains its toughness, 4,
/// again, and its enters trigger draws a card
#[test]
fn trostani_gains_for_ennis_and_again_when_the_wall_returns() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TROSTANI);
    g.perm_mut(t).is_cmd = true; // the commander: the AI never blinks it
    let wall = perm(&mut g, P0, WALL);
    let before = g.player(P0).life;
    let hand_before = g.player(P0).hand.len();
    cast_ennis(&mut g);
    assert_eq!(g.player(P0).life, before + 1, "Ennis enters: toughness 1");
    assert!(!g.perm(wall).on_bf, "the Wall is exiled until the end step");
    turn::end_step(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert!(on_bf(&g, P0, WALL).is_some(), "the Wall returns at the beginning of the next end step");
    assert_eq!(g.player(P0).life, before + 1 + 4, "the returning Wall is another creature entering: toughness 4");
    assert_eq!(g.player(P0).hand.len(), hand_before + 1, "Wall of Omens draws a card as it enters again");
}

/// Doubling Season: "If an effect would put one or more counters on a permanent you control, it puts twice that many": the end
/// step's counter on Ennis is two
#[test]
fn doubling_season_doubles_ennis_end_step_counter() {
    let mut g = tbl();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, WALL);
    cast_ennis(&mut g);
    let ennis = on_bf(&g, P0, ENNIS).unwrap();
    turn::end_step(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(ennis).plus, 2);
}

/// the AI exiles a creature only when its coming back is worth something: a Guiding Hydra cast for X = 3 returns with no counters
/// and dies as a 1/0, and the engine values its re-entry at 0, so it stays
#[test]
fn the_ai_does_not_exile_a_hydra_with_ennis() {
    let mut g = tbl();
    let c = take(&mut g, P0, "Guiding Hydra");
    let hydra = zones::enter(&mut g, P0, c, Enter { x: 3, was_cast: true, sick: false, ..Default::default() }).unwrap();
    assert_eq!(g.perm(hydra).plus, 3);
    cast_ennis(&mut g);
    assert!(g.perm(hydra).on_bf, "the Hydra stays");
    turn::end_step(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(hydra).plus, 3, "its counters are still there");
}

/// "exile up to one other target creature you control": an opponent's creature is no target
#[test]
fn ennis_never_exiles_an_opponents_creature() {
    let mut g = tbl();
    let theirs = perm(&mut g, P1, WALL);
    cast_ennis(&mut g);
    assert!(g.perm(theirs).on_bf);
}

/// "At the beginning of your end step, if one or more cards were put into exile this turn": Ugin's +1 exiles the top card of the
/// library face down, so Ennis gets its counter even when Ennis exiled nothing itself
#[test]
fn ugin_plus_one_exiling_a_card_gives_ennis_its_counter() {
    let mut g = tbl();
    cast_ennis(&mut g);
    let ennis = on_bf(&g, P0, ENNIS).unwrap();
    let ugin = perm(&mut g, P0, "Ugin, the Ineffable");
    let c = g.perm(ugin).cd.unwrap();
    let f = g.registry.get(c).unwrap().options.unwrap();
    let os = f(&mut g, ugin, P0, Some(false)).unwrap();
    let plus = os.iter().find(|o| o.label.contains("+1")).expect("the +1 is on");
    assert!(sim_core::ai::act::perform(&mut g, P0, plus.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    turn::end_step(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(ennis).plus, 1);
}
