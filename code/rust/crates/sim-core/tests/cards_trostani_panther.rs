//! Black Panther, Wakandan King (impls/trostani_panther.rs): "First strike. Survey the Realm: whenever Black Panther or
//! another creature you control enters, put a +1/+1 counter on target land you control. Mine Vibranium: {3}: move all
//! +1/+1 counters from target land you control onto target creature. If one or more +1/+1 counters are moved this way, you
//! gain that much life and draw a card." Each test names the Oracle text it checks and takes its numbers from it.

use sim_core::engine::stack::{abilities_answered, flush_triggers};
use sim_core::engine::zones::{self, Tokens, make_tokens};
use sim_core::hooks::{Action, Opt};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::trostani_panther::mine_resolve;
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const PANTHER: &str = "Black Panther, Wakandan King";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g
}

/// the table can respond to an ability (an opponent's Azorius Guildmage, with no mana to use it): triggers go on the stack
fn with_responses(g: &mut Game) {
    perm(g, P1, "Azorius Guildmage");
    assert!(abilities_answered(g, None), "the stack path is in use");
}

/// the +1/+1 counters on all of p's lands
fn on_lands(g: &Game, p: PlayerId) -> i32 {
    g.player(p).lands.iter().map(|&l| g.perm(l).plus).sum()
}

fn options(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(src).cd.unwrap()).unwrap().options.unwrap();
    f(g, src, p, post).unwrap()
}

fn run(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    match o.act.clone().unwrap() {
        Action::Ability { src, f, arg } => f(g, src, p, arg).unwrap(),
        other => panic!("unexpected action {other:?}"),
    }
}

// ------------------------------------------------------------------ Survey the Realm
/// "Whenever Black Panther or another creature you control enters": Black Panther's own entry puts a counter on a land
#[test]
fn panther_entering_puts_a_counter_on_a_land() {
    for responses in [false, true] {
        let mut g = tbl();
        if responses {
            with_responses(&mut g);
        }
        lands(&mut g, P0, "Forest", 2, false);
        perm(&mut g, P0, PANTHER);
        assert_eq!(on_lands(&g, P0), 1, "one counter (responses: {responses})");
    }
}

/// "another creature you control": each creature entering under your control adds one; an opponent's adds none
#[test]
fn another_creature_adds_a_counter_and_an_opponents_does_not() {
    for responses in [false, true] {
        let mut g = tbl();
        if responses {
            with_responses(&mut g);
        }
        lands(&mut g, P0, "Forest", 2, false);
        perm(&mut g, P0, PANTHER);
        perm(&mut g, P0, "Elvish Mystic");
        assert_eq!(on_lands(&g, P0), 2, "(responses: {responses})");
        perm(&mut g, P1, "Llanowar Elves");
        assert_eq!(on_lands(&g, P0), 2, "an opponent's creature adds nothing (responses: {responses})");
        assert_eq!(on_lands(&g, P1), 0);
    }
}

/// "creature you control enters": three creature tokens entering are three triggers
#[test]
fn each_creature_token_is_a_trigger() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 2, false);
    perm(&mut g, P0, PANTHER);
    let before = on_lands(&g, P0);
    make_tokens(&mut g, P0, Tokens { sick: false, ..Tokens::new(3, 1) }).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(on_lands(&g, P0) - before, 3);
}

/// a noncreature permanent entering is no creature: no counter
#[test]
fn a_noncreature_permanent_adds_nothing() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 2, false);
    perm(&mut g, P0, PANTHER);
    let before = on_lands(&g, P0);
    perm(&mut g, P0, "Sol Ring");
    assert_eq!(on_lands(&g, P0), before);
}

/// no land, no target: the trigger does nothing (and costs nothing)
#[test]
fn with_no_land_the_trigger_does_nothing() {
    let mut g = tbl();
    perm(&mut g, P0, PANTHER);
    perm(&mut g, P0, "Elvish Mystic");
    assert_eq!(on_lands(&g, P0), 0);
}

/// Doubling Season: "If an effect would put one or more counters on a permanent you control, it puts twice that many instead"
#[test]
fn doubling_season_doubles_the_counter_on_the_land() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 2, false);
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, PANTHER);
    assert_eq!(on_lands(&g, P0), 2);
}

/// Branching Evolution: "+1/+1 counters on a creature you control": a land is no creature, so one counter
#[test]
fn branching_evolution_does_not_double_a_land() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 2, false);
    perm(&mut g, P0, "Branching Evolution");
    perm(&mut g, P0, PANTHER);
    assert_eq!(on_lands(&g, P0), 1);
}

/// the AI keeps the counters together on one land (they move together) and never on a land that fetches
#[test]
fn the_ai_stacks_counters_on_one_land_and_avoids_a_fetch_land() {
    let mut g = tbl();
    let passage = lands(&mut g, P0, "Fabled Passage", 1, false)[0];
    lands(&mut g, P0, "Forest", 2, false);
    perm(&mut g, P0, PANTHER);
    for _ in 0..3 {
        perm(&mut g, P0, "Elvish Mystic");
    }
    assert_eq!(g.perm(passage).plus, 0, "not on the fetch land");
    let most = g.player(P0).lands.iter().map(|&l| g.perm(l).plus).max().unwrap();
    assert_eq!(most, 4, "all four counters on one land");
}

// ------------------------------------------------------------------ Mine Vibranium
fn loaded_table(counters: i32) -> (Game, PermId, PermId, PermId) {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Forest", 4, false);
    let panther = perm(&mut g, P0, PANTHER);
    let bear = token(&mut g, P0, 2);
    for &l in &ls {
        g.perm_mut(l).plus = 0; // (the entry counters of the Panther and the bear)
    }
    g.perm_mut(ls[0]).plus = counters;
    (g, panther, ls[0], bear)
}

/// "Move all +1/+1 counters from target land you control onto target creature. If one or more +1/+1 counters are moved
/// this way, you gain that much life and draw a card."
#[test]
fn mine_vibranium_moves_the_counters_gains_the_life_and_draws() {
    let (mut g, panther, land, bear) = loaded_table(3);
    g.player_mut(P0).life = 20;
    let hand = g.player(P0).hand.len();
    assert_eq!(mine_resolve(&mut g, panther, P0, land, bear).unwrap(), 3);
    assert_eq!(g.perm(land).plus, 0);
    assert_eq!(g.perm(bear).plus, 3);
    assert_eq!(g.player(P0).life, 23);
    assert_eq!(g.player(P0).hand.len(), hand + 1);
}

/// moving is removing and putting (CR 122.5; Bioshift's ruling: placement effects apply): Doubling Season doubles what lands on
/// the creature, and the life is the number moved off the land
#[test]
fn doubling_season_doubles_the_counters_that_land_on_the_creature() {
    let (mut g, panther, land, bear) = loaded_table(3);
    perm(&mut g, P0, "Doubling Season");
    g.perm_mut(land).plus = 3;
    g.perm_mut(bear).plus = 0;
    g.player_mut(P0).life = 20;
    assert_eq!(mine_resolve(&mut g, panther, P0, land, bear).unwrap(), 3);
    assert_eq!(g.perm(land).plus, 0);
    assert_eq!(g.perm(bear).plus, 6);
    assert_eq!(g.player(P0).life, 23);
}

/// "If one or more counters are moved": none moved, no life and no card
#[test]
fn a_land_with_no_counters_moves_nothing_gains_nothing_and_draws_nothing() {
    let (mut g, panther, land, bear) = loaded_table(0);
    g.player_mut(P0).life = 20;
    let hand = g.player(P0).hand.len();
    assert_eq!(mine_resolve(&mut g, panther, P0, land, bear).unwrap(), 0);
    assert_eq!(g.player(P0).life, 20);
    assert_eq!(g.player(P0).hand.len(), hand);
}

/// the target creature is gone as the ability resolves: nothing moves, the land keeps its counters
#[test]
fn a_target_that_left_moves_nothing() {
    let (mut g, panther, land, bear) = loaded_table(2);
    g.perm_mut(bear).on_bf = false;
    g.player_mut(P0).life = 20;
    assert_eq!(mine_resolve(&mut g, panther, P0, land, bear).unwrap(), 0);
    assert_eq!(g.perm(land).plus, 2);
    assert_eq!(g.player(P0).life, 20);
}

/// Wildwood Scourge: "Whenever one or more +1/+1 counters are put on another non-Hydra creature you control, put a +1/+1
/// counter on this creature": moved counters are put on the creature
#[test]
fn wildwood_scourge_grows_when_counters_move_onto_another_creature() {
    let (mut g, panther, land, bear) = loaded_table(2);
    let c = take(&mut g, P0, "Wildwood Scourge");
    let scourge =
        zones::enter(&mut g, P0, c, zones::Enter { x: 2, was_cast: true, sick: false, ..Default::default() }).unwrap();
    flush_triggers(&mut g).unwrap();
    g.perm_mut(land).plus = 2; // (the Scourge entering put a counter on a land too)
    let before = g.perm(scourge).plus;
    assert_eq!(mine_resolve(&mut g, panther, P0, land, bear).unwrap(), 2);
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(scourge).plus, before + 1);
}

/// the AI: an opponent's end step, a loaded land, three mana: it pays {3}, moves the counters onto its creature
#[test]
fn the_ai_mines_at_an_opponents_end_step() {
    let (mut g, panther, land, bear) = loaded_table(3);
    g.active = Some(P1);
    g.player_mut(P0).life = 20;
    let os = options(&mut g, panther, P0, None);
    assert_eq!(os.len(), 1, "one option: {os:?}");
    assert!(run(&mut g, P0, &os[0]));
    assert_eq!(g.perm(land).plus, 0);
    // (onto its best creature: the Panther or the bear, the AI's valuation decides)
    assert_eq!(g.perm(bear).plus + g.perm(panther).plus, 3);
    assert_eq!(g.player(P0).life, 23);
    let untapped = g.player(P0).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    assert_eq!(untapped, 1, "{{3}} paid out of four lands");
}

/// the AI keeps its mana in its own turn and offers nothing without a loaded land or three mana
#[test]
fn the_ai_does_not_mine_in_its_own_turn_or_without_counters_or_mana() {
    let (mut g, panther, _land, _bear) = loaded_table(3);
    g.active = Some(P0);
    assert!(options(&mut g, panther, P0, Some(false)).is_empty(), "its own main phase");
    g.active = Some(P1);
    assert_eq!(options(&mut g, panther, P0, None).len(), 1);
    let ls: Vec<PermId> = g.player(P0).lands.clone();
    for &l in ls.iter().take(2) {
        g.perm_mut(l).tapped = true;
    }
    assert!(options(&mut g, panther, P0, None).is_empty(), "two mana is not {{3}}");
    let (mut g2, panther2, _l, _b) = loaded_table(0);
    g2.active = Some(P1);
    assert!(options(&mut g2, panther2, P0, None).is_empty(), "no counters");
}

/// Practice: a person who must order the replacement effects for the counters that land is asked once, not once to test
/// whether the move is possible and again to do it
#[test]
fn a_person_orders_the_replacement_effects_once_when_mining() {
    use sim_core::control::Answer;
    use sim_core::human::script::ScriptHuman;
    let (mut g, panther, land, bear) = loaded_table(3);
    perm(&mut g, P0, "Conclave Mentor");
    perm(&mut g, P0, "Doubling Season");
    g.perm_mut(land).plus = 3;
    g.perm_mut(bear).plus = 0;
    let h = std::sync::Arc::new(ScriptHuman::new(vec![Answer::Pick(0), Answer::Pick(0)]));
    g.humans.add(P0, h.clone());
    assert_eq!(mine_resolve(&mut g, panther, P0, land, bear).unwrap(), 3);
    assert_eq!(h.asked_kind("replacement_order").len(), 1, "one question about the order");
    assert_eq!(g.perm(bear).plus, 8, "(3 + 1) x 2 with the best order");
}
