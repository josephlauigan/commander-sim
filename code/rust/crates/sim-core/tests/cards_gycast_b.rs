//! Casting from a graveyard by permission (--- gycast, P2b): Emet-Selch's trigger, Vohar, Vodalian Desecrator, Bösium Strip
//! (its chain and the order cards arrive in), Dralnu, Lich Lord, and the X drains cast from the graveyard. Each test states the
//! Oracle-correct result. The person's prompts are in `practice_gycast.rs`; the census of the two decks is `gycast_census.rs`.

mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::engine::gycast::{self, Gyp, Way};
use sim_core::engine::{life, stack, zones};
use sim_core::hooks::Opt;
use sim_core::ids::CardId;
use sim_core::state::Step;
use std::sync::Arc;

const EMET: &str = "Emet-Selch of the Third Seat";
const VOHAR: &str = "Vohar, Vodalian Desecrator";
const STRIP: &str = "Bösium Strip";
const DRALNU: &str = "Dralnu, Lich Lord";
const EXSANGUINATE: &str = "Exsanguinate";

/// P0 is the Y'shtola seat: its plan casts the X drains (`plays`), so the AI's graveyard twin of the hand option is on
fn game() -> Game {
    let mut g = table(&["yshtola", "bontu", "ulamog"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn grave(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    zones::put_in_gy(g, p, c);
    c
}

fn settle(g: &mut Game) {
    stack::flush_triggers(g).unwrap();
    stack::settle_stack(g).unwrap();
}

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

fn in_exile(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).exile.contains(&c)
}

/// the AI's hook options with this label word
fn opt_with(g: &mut Game, p: PlayerId, word: &str) -> Option<Opt> {
    let s = brain::Situation::new(g, p);
    brain::hook_options(g, p, &s, Some(false)).unwrap().into_iter().find(|o| o.label.contains(word))
}

fn play(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

/// a kill for the drain: P1 at 5 life, and P0 with n untapped Swamps
fn drain_table(n: usize) -> Game {
    let mut g = game();
    g.player_mut(P1).life = 5;
    lands(&mut g, P0, "Swamp", n, false);
    g
}

// ------------------------------------------------------------------ Emet-Selch's trigger

#[test]
fn emet_selch_casts_a_sorcery_from_the_graveyard_on_an_opponents_turn_and_it_is_exiled() {
    let mut g = drain_table(5);
    perm(&mut g, P0, EMET);
    let ex = grave(&mut g, P0, EXSANGUINATE);
    g.active = Some(P1); // an opponent's turn: a sorcery is fine, the trigger ignores type timing
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    settle(&mut g);
    assert!(in_exile(&g, P0, ex), "exiled instead of reaching the graveyard");
    assert!(!in_gy(&g, P0, ex));
    // {2} less: BB and X = 5 with five lands, and P1 (5 life after the first loss) is drained dead
    assert_eq!(g.player(P2).life, 40 - 5, "X = 5 from five lands: each opponent loses 5");
    assert!(g.player(P1).life <= 0 || !g.player(P1).alive);
}

#[test]
fn emet_selch_is_not_triggered_by_its_own_controller_or_with_no_instant_or_sorcery_to_cast() {
    let mut g = drain_table(5);
    perm(&mut g, P0, EMET);
    let ex = grave(&mut g, P0, EXSANGUINATE);
    life::lose_life(&mut g, P0, 1, Some(P1), "drain", None).unwrap();
    settle(&mut g);
    assert!(in_gy(&g, P0, ex), "its controller losing life is not an opponent losing life");
    let mut g = drain_table(5);
    perm(&mut g, P0, EMET);
    grave(&mut g, P0, "Burnished Hart"); // a creature card: no target
    g.resolving += 1; // hold the queue so it can be read
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    g.resolving -= 1;
    assert!(g.trig_queue.is_empty(), "nothing to cast: the trigger is not queued");
}

#[test]
fn emet_selch_triggers_once_for_opponents_losing_life_together_and_once_each_turn() {
    let mut g = drain_table(5);
    let emet = perm(&mut g, P0, EMET);
    grave(&mut g, P0, EXSANGUINATE);
    g.resolving += 1; // the losses of one effect, the queue held
    for q in [P1, P2] {
        life::lose_life(&mut g, q, 1, Some(P0), "drain", None).unwrap();
    }
    assert_eq!(g.trig_queue.len(), 1, "one trigger for the opponents who lose life together");
    g.resolving -= 1;
    settle(&mut g);
    assert!(gycast::used_this_turn(&g, emet), "the cast used this Emet-Selch's permission");
    // a later event the same turn: the permission is spent, so the trigger is not queued
    g.tick().unwrap();
    g.resolving += 1;
    life::lose_life(&mut g, P2, 1, Some(P0), "drain", None).unwrap();
    g.resolving -= 1;
    assert!(g.trig_queue.is_empty(), "once each turn");
}

#[test]
fn emet_selchs_trigger_resolves_after_it_has_left_the_battlefield() {
    let mut g = drain_table(6);
    let emet = perm(&mut g, P0, EMET);
    let ex = grave(&mut g, P0, EXSANGUINATE);
    g.resolving += 1;
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap(); // P1: 4 life
    g.resolving -= 1;
    assert_eq!(g.trig_queue.len(), 1);
    zones::die(&mut g, emet, "destroy").unwrap();
    settle(&mut g);
    assert!(in_exile(&g, P0, ex), "the trigger was already on its way: no {{2}} discount, X = 4 from six lands, a kill");
}

// ------------------------------------------------------------------ Vohar, Vodalian Desecrator

#[test]
fn vohar_loots_and_drains_one_for_an_instant_or_sorcery_discarded() {
    let mut g = game();
    perm(&mut g, P0, VOHAR);
    // the card drawn and the card held are the same instant: whichever is discarded is an instant
    let (hand, top) = (hand(&mut g, P0, &["Dark Ritual"])[0], take(&mut g, P0, "Dark Ritual"));
    g.player_mut(P0).library.push(top);
    let o = opt_with(&mut g, P0, "Vohar: loot").expect("offered");
    assert!(play(&mut g, P0, &o));
    assert_eq!(g.player(P0).hand.len(), 1, "drew one, discarded one");
    assert!(in_gy(&g, P0, hand));
    assert_eq!((g.player(P1).life, g.player(P2).life, g.player(P0).life), (39, 39, 41), "each opponent loses 1, you gain 1");
}

#[test]
fn vohar_discarding_a_land_drains_nothing() {
    let mut g = game();
    perm(&mut g, P0, VOHAR);
    hand(&mut g, P0, &["Island"]);
    let top = take(&mut g, P0, "Island");
    g.player_mut(P0).library.push(top);
    let o = opt_with(&mut g, P0, "Vohar: loot").expect("offered");
    assert!(play(&mut g, P0, &o));
    assert_eq!((g.player(P1).life, g.player(P2).life, g.player(P0).life), (40, 40, 40), "a land: no drain");
}

#[test]
fn vohars_sacrifice_lets_the_named_card_be_cast_this_turn_and_it_is_exiled() {
    let mut g = drain_table(9);
    let v = perm(&mut g, P0, VOHAR);
    let ex = grave(&mut g, P0, EXSANGUINATE);
    assert!(gycast::ways(&g, P0, ex).is_empty(), "no permission yet");
    let o = opt_with(&mut g, P0, "Vohar: {2}").expect("offered: a kill is worth more than the sacrifice");
    assert!(play(&mut g, P0, &o));
    assert!(!g.perm(v).on_bf, "sacrificed as the cost");
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 2, "{{2}} paid");
    let w = gycast::ways(&g, P0, ex);
    assert!(matches!(w.as_slice(), [w] if w.way == Way::Grant && w.gy_exile), "granted, exiled afterwards: {w:?}");
    assert!(matches!(gycast::gyp(&g, P0, ex), Some(Gyp::Way(_))));
    assert!(gycast::ai_cast_gyp(&mut g, P0, ex).unwrap(), "cast for its mana cost");
    settle(&mut g);
    assert!(in_exile(&g, P0, ex) && !in_gy(&g, P0, ex));
    assert_eq!(g.player(P2).life, 40 - 5, "X = 5 from the seven lands left (BB and five)");
}

// ------------------------------------------------------------------ Bösium Strip

#[test]
fn bosium_strips_permission_is_the_top_card_and_the_next_is_the_new_top_once_it_is_cast() {
    let mut g = game();
    let ex = grave(&mut g, P0, EXSANGUINATE);
    let ritual = grave(&mut g, P0, "Dark Ritual"); // the top
    g.player_mut(P0).strip_turn = Some(g.turn_stamp()); // activated this turn; no Strip on the battlefield needed after that
    let w = gycast::ways(&g, P0, ritual);
    assert!(matches!(w.as_slice(), [w] if w.way == Way::StripTop && w.gy_exile), "{w:?}");
    assert!(gycast::ways(&g, P0, ex).is_empty(), "only the top card");
    g.player_mut(P0).gy.pop(); // the top card is on the stack
    assert_eq!(gycast::ways(&g, P0, ex).len(), 1, "the chain: the next card is the top now");
    grave(&mut g, P0, "Island");
    assert!(gycast::ways(&g, P0, ex).is_empty(), "a land on top: nothing under it is castable");
}

#[test]
fn bosium_strip_is_activated_for_a_card_worth_casting_and_the_cast_is_exiled() {
    let mut g = drain_table(9);
    let strip = perm(&mut g, P0, STRIP);
    let ex = grave(&mut g, P0, EXSANGUINATE);
    let o = opt_with(&mut g, P0, "Bösium Strip").expect("offered: the top card is a kill");
    assert!(play(&mut g, P0, &o));
    assert!(g.perm(strip).tapped);
    assert_eq!(g.player(P0).strip_turn, Some(g.turn_stamp()));
    assert!(gycast::ai_cast_gyp(&mut g, P0, ex).unwrap());
    settle(&mut g);
    assert!(in_exile(&g, P0, ex), "exiled instead of reaching a graveyard");
    assert!(opt_with(&mut g, P0, "Bösium Strip").is_none(), "tapped and used");
}

/// the cards arrive in a graveyard together: the owner of a Strip chooses the order, the AI putting the best card on top
fn mill_three(strip: bool) -> (Game, CardId) {
    let mut g = drain_table(9);
    if strip {
        perm(&mut g, P0, STRIP);
    }
    let ex = take(&mut g, P0, EXSANGUINATE);
    let (island, swamp) = (take(&mut g, P0, "Island"), take(&mut g, P0, "Swamp"));
    g.player_mut(P0).library.extend([island, swamp, ex]); // the top of the library is the end: Exsanguinate, Swamp, Island
    zones::mill(&mut g, P0, 3).unwrap();
    (g, ex)
}

#[test]
fn a_mill_puts_the_card_the_strip_owner_wants_on_top_of_the_graveyard() {
    let (g, ex) = mill_three(true);
    assert_eq!(g.player(P0).gy.last(), Some(&ex), "the drain is on top: the AI orders the milled cards");
    let (g, ex) = mill_three(false);
    assert_ne!(g.player(P0).gy.last(), Some(&ex), "without a Strip the engine's order stands (limit GYC-L2)");
}

// ------------------------------------------------------------------ Dralnu, Lich Lord

#[test]
fn dralnu_gives_an_instant_or_sorcery_flashback_this_turn_and_it_is_cast_for_its_mana_cost() {
    let mut g = drain_table(9);
    let d = perm(&mut g, P0, DRALNU);
    let ex = grave(&mut g, P0, EXSANGUINATE);
    assert!(gycast::gyp(&g, P0, ex).is_none());
    let o = opt_with(&mut g, P0, "Dralnu").expect("offered: a kill");
    assert!(play(&mut g, P0, &o));
    assert!(g.perm(d).tapped);
    assert_eq!(sim_core::impls::snapcaster::marked(&g, P0), vec![ex], "Snapcaster's mark");
    assert_eq!(gycast::gyp(&g, P0, ex), Some(Gyp::Mark));
    assert!(gycast::ai_cast_gyp(&mut g, P0, ex).unwrap());
    settle(&mut g);
    assert!(in_exile(&g, P0, ex), "a flashback cast is exiled");
    assert_eq!(g.player(P2).life, 40 - 9, "X = 9 from nine lands");
}
