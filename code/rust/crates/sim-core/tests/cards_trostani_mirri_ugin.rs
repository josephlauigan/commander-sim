//! Mirri, Weatherlight Duelist and Ugin, the Ineffable, as the Trostani deck uses them. Their own abilities are checked in
//! `cards_legends.rs` and `cards_karn_threats.rs`; this file checks what they do beside Trostani, Doubling Season, Cathars'
//! Crusade and populate, and that the AI casts them from the deck's lands. Every expected number comes from the Oracle texts
//! of the cards named, not from what the engine printed.

mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::values::{card_name, epow, etgh};
use sim_core::hooks::Opt;
use sim_core::state::{Ctx, Step};

const MIRRI: &str = "Mirri, Weatherlight Duelist";
const UGIN: &str = "Ugin, the Ineffable";
const TROSTANI: &str = "Trostani, Selesnya's Voice";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn ai_option(g: &mut Game, name: &str) -> Option<Opt> {
    sim_core::ai::brain::main_options(g, P0, false).unwrap().into_iter().find(|o| o.label.contains(name))
}

fn on_bf(g: &Game, name: &str) -> bool {
    g.player(P0).perms.iter().any(|&m| g.perm(m).on_bf && card_name(g, m) == Some(name))
}

/// the colourless 2/2 Spirits Ugin made
fn spirits(g: &Game) -> Vec<PermId> {
    g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token && g.is_creature(m)).collect()
}

fn ugin_plus(g: &mut Game, ugin: PermId) {
    let c = g.perm(ugin).cd.unwrap();
    let f = g.registry.get(c).unwrap().options.unwrap();
    let os = f(g, ugin, P0, Some(false)).unwrap();
    let plus = os.iter().find(|o| o.label.contains("+1")).expect("the +1 is on");
    assert!(sim_core::ai::act::perform(g, P0, plus.act.as_ref().unwrap()).unwrap());
    flush_triggers(g).unwrap();
}

// ================================================================== Mirri, Weatherlight Duelist

/// {1}{G}{W}: with a Forest, a Plains and a third land the AI is offered the cast; it pays all three and gets a 3/2
#[test]
fn the_ai_casts_mirri_with_a_forest_a_plains_and_a_third_land() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 2, false);
    lands(&mut g, P0, "Plains", 1, false);
    hand(&mut g, P0, &[MIRRI]);
    let o = ai_option(&mut g, MIRRI).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(on_bf(&g, MIRRI));
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "all three lands paid for it");
    let m = g.player(P0).perms.iter().copied().find(|&m| card_name(&g, m) == Some(MIRRI)).unwrap();
    assert_eq!((epow(&g, m), etgh(&g, m)), (3, 2));
}

/// no white mana, no Mirri
#[test]
fn mirri_needs_white_mana_as_well_as_green() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 3, false);
    hand(&mut g, P0, &[MIRRI]);
    assert!(ai_option(&mut g, MIRRI).is_none());
}

/// Trostani: "Whenever another creature you control enters, you gain life equal to that creature's toughness": Mirri enters
/// with no counters, so 2
#[test]
fn trostani_gains_two_for_mirri() {
    let mut g = tbl();
    perm(&mut g, P0, TROSTANI);
    let before = g.player(P0).life;
    let c = hand(&mut g, P0, &[MIRRI])[0];
    assert!(
        cast_card(&mut g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    );
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P0).life, before + 2);
}

// ================================================================== Ugin, the Ineffable

/// {6}: with six lands the AI is offered Ugin, and the cast puts it on the battlefield with its loyalty of 4
#[test]
fn the_ai_casts_ugin_with_six_lands() {
    let mut g = tbl();
    lands(&mut g, P0, "Plains", 6, false);
    hand(&mut g, P0, &[UGIN]);
    let o = ai_option(&mut g, UGIN).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(on_bf(&g, UGIN));
    let u = g.player(P0).perms.iter().copied().find(|&m| card_name(&g, m) == Some(UGIN)).unwrap();
    assert_eq!(g.perm(u).loyalty, Some(4));
}

/// five lands are one short of {6}
#[test]
fn ugin_is_not_offered_with_five_lands() {
    let mut g = tbl();
    lands(&mut g, P0, "Plains", 5, false);
    hand(&mut g, P0, &[UGIN]);
    assert!(ai_option(&mut g, UGIN).is_none());
}

/// +1: a colourless 2/2 Spirit enters; Trostani gains its toughness, 2, and the exiled card is held for the Spirit
#[test]
fn the_spirit_gives_trostani_two_life() {
    let mut g = tbl();
    perm(&mut g, P0, TROSTANI);
    let ugin = perm(&mut g, P0, UGIN);
    let top = *g.player(P0).library.last().unwrap();
    let before = g.player(P0).life;
    ugin_plus(&mut g, ugin);
    let sp = spirits(&g);
    assert_eq!(sp.len(), 1);
    assert_eq!((epow(&g, sp[0]), etgh(&g, sp[0])), (2, 2));
    assert_eq!(g.player(P0).life, before + 2);
    assert!(g.player(P0).exile.contains(&top), "the card waits in exile for the Spirit to leave");
}

/// Doubling Season: two Spirits from the one +1, so Trostani gains 2 for each (the exiled card's return when a Spirit leaves is
/// checked in `cards_karn_threats.rs` and `adv_trostani_mirri.rs`)
#[test]
fn doubling_season_makes_two_spirits_and_trostani_gains_four() {
    let mut g = tbl();
    perm(&mut g, P0, TROSTANI);
    perm(&mut g, P0, "Doubling Season");
    let ugin = perm(&mut g, P0, UGIN);
    let before = g.player(P0).life;
    ugin_plus(&mut g, ugin);
    assert_eq!(spirits(&g).len(), 2);
    assert_eq!(g.player(P0).life, before + 4);
}

/// Cathars' Crusade: "Whenever a creature enters under your control, put a +1/+1 counter on each creature you control": the
/// Spirit gets the counter itself
#[test]
fn cathars_crusade_puts_a_counter_on_the_spirit() {
    let mut g = tbl();
    perm(&mut g, P0, "Cathars' Crusade");
    let ugin = perm(&mut g, P0, UGIN);
    ugin_plus(&mut g, ugin);
    let sp = spirits(&g);
    assert_eq!(sp.len(), 1);
    assert_eq!(g.perm(sp[0]).plus, 1);
    assert_eq!(epow(&g, sp[0]), 3);
}

/// Populate: "create a token that's a copy of a creature token you control": the Spirit is copied as a 2/2
#[test]
fn populate_copies_the_spirit() {
    let mut g = tbl();
    let ugin = perm(&mut g, P0, UGIN);
    ugin_plus(&mut g, ugin);
    sim_core::impls::zur::populate(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    let sp = spirits(&g);
    assert_eq!(sp.len(), 2);
    assert!(sp.iter().all(|&m| (epow(&g, m), etgh(&g, m)) == (2, 2)));
}

/// -3: "Destroy target permanent that's one or more colors": the AI aims at an opponent's coloured permanent, never at its
/// own engine, and never at a colourless one
#[test]
fn the_minus_three_never_aims_at_the_trostani_decks_own_engine() {
    let mut g = tbl();
    let mine = perm(&mut g, P0, "Doubling Season");
    let theirs = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P1, "Sol Ring");
    let ugin = perm(&mut g, P0, UGIN);
    let c = g.perm(ugin).cd.unwrap();
    let f = g.registry.get(c).unwrap().options.unwrap();
    let os = f(&mut g, ugin, P0, Some(false)).unwrap();
    let minus = os.iter().find(|o| o.label.contains("-3")).expect("the -3 is on");
    assert!(sim_core::ai::act::perform(&mut g, P0, minus.act.as_ref().unwrap()).unwrap());
    assert!(g.perm(mine).on_bf, "our own Doubling Season stays");
    assert!(!g.perm(theirs).on_bf, "their coloured permanent goes");
    assert!(g.perm(ring).on_bf, "a colourless one is not a target");
}
