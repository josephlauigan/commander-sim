//! Diamond Mare (impls/sheoldred.rs): "As this creature enters, choose a color. Whenever you cast a spell of the chosen
//! color, you gain 1 life." Seat 0 plays the sheoldred deck (mono-black), seat 1 the seph deck. Every expectation is
//! written from the Oracle text.

use sim_core::control::{Answer, Request};
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::{cast, stack, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const MARE: &str = "Diamond Mare";

fn game() -> Game {
    table(&["sheoldred", "seph"])
}

fn game3() -> Game {
    table(&["sheoldred", "seph", "cloud"])
}

fn life_of(g: &Game, p: PlayerId) -> i32 {
    g.player(p).life
}

/// cast a card from the hand (the cast is free here: payment has finished by the time `cast_card` runs)
fn cast_spell(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = hand(g, p, &[name])[0];
    assert!(
        cast::cast_card(g, p, c, "hand", ctx).map(sim_core::engine::cast::CastOutcome::resolved).unwrap(),
        "{name} was cast"
    );
    c
}

/// the color the Mare (or Clone) of the permanent m chose
fn chosen(g: &Game, m: PermId) -> String {
    match g.perm(m).data.get(DataKey::ChosenColor) {
        Some(Val::Str(s)) => s.to_string(),
        other => panic!("no color chosen: {other:?}"),
    }
}

/// make the AI's pick red: only red nonland cards in the library, hand and graveyard, a non-red commander out of the
/// command zone
fn only_red_cards(g: &mut Game, p: PlayerId) {
    let pl = g.player_mut(p);
    pl.library.clear();
    pl.hand.clear();
    pl.gy.clear();
    pl.cmd_in_zone = false;
    hand(g, p, &["Shivan Dragon", "Shivan Dragon", "Dark Ritual"]);
}

/// a person at seat p who answers each prompt by `f` (None: decline)
fn person(g: &mut Game, p: PlayerId, f: impl FnMut(&Request) -> Option<Answer> + Send + 'static) -> Arc<ScriptHuman> {
    let mut f = f;
    let h = Arc::new(ScriptHuman::from_fn(move |r| f(r).unwrap_or(Answer::Decline)));
    g.humans.add(p, h.clone());
    h
}

// ------------------------------------------------------------------ the choice
#[test]
fn the_ai_chooses_black_in_the_black_list() {
    let mut g = game();
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "B", "most of the sheoldred list's nonland spells are black");
}

#[test]
fn the_ai_chooses_the_color_most_of_its_nonland_spells_have() {
    let mut g = game();
    only_red_cards(&mut g, P0);
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "R", "two red spells to one black");
}

#[test]
fn a_person_is_offered_five_colors_and_the_ai_color_is_the_default() {
    let mut g = game();
    let h = person(&mut g, P0, |_| None);
    let m = perm(&mut g, P0, MARE);
    let asked = h.asked_kind("choose");
    assert!(!asked.is_empty(), "the person is asked as it enters (a non-answer is asked again)");
    assert!(asked.iter().all(|r| r.choices == asked[0].choices));
    let mut offered = asked[0].choices.clone();
    assert_eq!(offered[0], "black", "the AI's color is the first, so the default");
    offered.sort();
    assert_eq!(offered, ["black", "blue", "green", "red", "white"]);
    assert_eq!(chosen(&g, m), "B", "an answer the person doesn't give falls back to the default");
}

#[test]
fn a_person_chooses_red_and_red_spells_gain_life_but_black_ones_do_not() {
    let mut g = game();
    person(&mut g, P0, |r| r.choices.iter().position(|c| c == "red").map(Answer::Pick).filter(|_| r.kind == "choose"));
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "R");
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 40, "a black spell: no life");
    cast_spell(&mut g, P0, "Shivan Dragon", Ctx::default());
    assert_eq!(life_of(&g, P0), 41, "a red spell: 1 life");
}

// ------------------------------------------------------------------ the trigger
#[test]
fn casting_a_black_spell_gains_one_life() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 41);
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 42, "each spell");
    assert_eq!(life_of(&g, P1), 40);
}

#[test]
fn the_life_is_gained_before_the_spell_resolves_so_foolish_fate_is_infused() {
    for with_mare in [true, false] {
        let mut g = game();
        if with_mare {
            perm(&mut g, P0, MARE);
        }
        let t = token(&mut g, P1, 1);
        cast_spell(&mut g, P0, "Foolish Fate", Ctx { target: Some(t), ..Ctx::default() });
        assert!(!g.perm(t).on_bf, "destroyed");
        assert_eq!(
            life_of(&g, P1),
            if with_mare { 37 } else { 40 },
            "infusion: the Mare's trigger resolved first (Mare out: {with_mare})"
        );
    }
}

#[test]
fn a_black_spell_turns_on_witch_of_the_moors_without_sheoldred() {
    for with_mare in [true, false] {
        let mut g = game();
        perm(&mut g, P0, "Witch of the Moors");
        if with_mare {
            perm(&mut g, P0, MARE);
        }
        let victim = token(&mut g, P1, 1);
        cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
        turn::end_step(&mut g, P0).unwrap();
        assert_eq!(
            g.perm(victim).on_bf,
            !with_mare,
            "the edict happens only if life was gained (Mare out: {with_mare})"
        );
    }
}

#[test]
fn a_colorless_spell_gains_nothing() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    cast_spell(&mut g, P0, "Sol Ring", Ctx::default());
    assert_eq!(life_of(&g, P0), 40);
}

#[test]
fn an_opponents_black_spell_gains_nothing() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    cast_spell(&mut g, P1, "Dark Ritual", Ctx::default());
    assert_eq!((life_of(&g, P0), life_of(&g, P1)), (40, 40));
}

#[test]
fn a_commander_cast_from_the_command_zone_triggers_it() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    set_commander(&mut g, P0, "Sheoldred, the Apocalypse");
    let c = g.player(P0).cmd;
    assert!(
        cast::cast_card(&mut g, P0, c, "cmd", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert_eq!(life_of(&g, P0), 41, "Sheoldred is a black spell");
}

#[test]
fn a_spell_cast_from_the_graveyard_triggers_it() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    let c = take(&mut g, P0, "Dark Ritual");
    g.player_mut(P0).gy.push(c);
    assert!(
        cast::cast_card(&mut g, P0, c, "gy", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert_eq!(life_of(&g, P0), 41);
}

#[test]
fn profane_tutors_free_suspend_cast_triggers_it() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    let c = take(&mut g, P0, "Profane Tutor");
    let pl = g.player_mut(P0);
    pl.exile.push(c);
    pl.suspended.push((c, 1)); // one time counter left: it comes off and the card is cast without paying
    sim_core::impls::legends::suspend_upkeep(&mut g, P0).unwrap();
    assert!(g.player(P0).suspended.is_empty(), "cast");
    assert_eq!(life_of(&g, P0), 41, "Profane Tutor is black though it has no mana cost");
}

#[test]
fn a_copy_of_a_spell_is_not_cast_so_it_does_not_trigger() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    let c = hand(&mut g, P0, &["Dark Ritual"])[0];
    let before = life_of(&g, P0);
    cast::copy_spell(&mut g, P0, c, None, false).unwrap();
    assert_eq!(life_of(&g, P0), before, "a copy of a spell is created, not cast");
}

// ------------------------------------------------------------------ what the life gain feeds
#[test]
fn vito_drains_the_opponent_for_each_black_spell() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    perm(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 41);
    assert_eq!(life_of(&g, P1), 39, "Vito: target opponent loses the life gained");
}

#[test]
fn marauding_blight_priest_drains_each_opponent() {
    let mut g = game3();
    perm(&mut g, P0, MARE);
    perm(&mut g, P0, "Marauding Blight-Priest");
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!((life_of(&g, P0), life_of(&g, P1), life_of(&g, P2)), (41, 39, 39));
}

#[test]
fn exquisite_blood_and_sanguine_bond_loop_ends_without_a_panic() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    perm(&mut g, P0, "Exquisite Blood");
    perm(&mut g, P0, "Sanguine Bond");
    let ritual = hand(&mut g, P0, &["Dark Ritual"])[0];
    let _ = cast::cast_card(&mut g, P0, ritual, "hand", Ctx::default()).unwrap(); // (the game ends inside the cast)
    assert!(!g.player(P1).alive, "the black spell started the loop, and it runs until the opponent is dead");
    assert!(life_of(&g, P0) > 40);
    assert_eq!(g.resolving, 0, "the loop holds nothing back");
}

#[test]
fn nothing_is_gained_and_no_bond_trigger_fires_when_life_cannot_be_gained() {
    let mut g = game();
    perm(&mut g, P1, "Erebos, God of the Dead"); // "Your opponents can't gain life"
    perm(&mut g, P0, MARE);
    perm(&mut g, P0, "Sanguine Bond");
    perm(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 40, "no gain");
    assert_eq!(life_of(&g, P1), 40, "no Bond or Vito trigger");
}

// ------------------------------------------------------------------ as it enters, copies, control
#[test]
fn an_opponents_elesh_norn_and_hushbringer_do_not_stop_the_choice() {
    let mut g = game();
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    perm(&mut g, P1, "Hushbringer");
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "B", "choosing as it enters is not a triggered ability");
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 41, "and the cast trigger is not an enters trigger");
}

#[test]
fn a_clone_chooses_its_own_color() {
    let mut g = game();
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "B");
    only_red_cards(&mut g, P0);
    // Clever Impersonator: the engine's copier of any nonland permanent (the card "Clone" has no card code)
    let mares_before = g.player(P0).perms.clone();
    perm(&mut g, P0, "Clever Impersonator");
    let k = *g.player(P0).perms.iter().find(|x| !mares_before.contains(x)).expect("the copy entered");
    assert_eq!(&*g.perm(k).name, MARE, "the copier copied the only other permanent");
    assert_eq!(chosen(&g, k), "R", "the Clone's own choice");
    assert_eq!(chosen(&g, m), "B", "the Mare keeps its own");
    // a black spell triggers only the Mare, a red one only the Clone
    let before = life_of(&g, P0);
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), before + 1);
    cast_spell(&mut g, P0, "Shivan Dragon", Ctx::default());
    assert_eq!(life_of(&g, P0), before + 2);
}

#[test]
fn a_blinked_mare_chooses_again() {
    let mut g = game();
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "B");
    let c = g.perm(m).cd.unwrap();
    zones::exile_perm(&mut g, m).unwrap();
    only_red_cards(&mut g, P0);
    let m2 = zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    assert_eq!(chosen(&g, m2), "R", "a new object chooses again");
}

#[test]
fn the_life_is_gained_even_if_the_mare_left_with_the_trigger_on_the_stack() {
    let mut g = game();
    let m = perm(&mut g, P0, MARE);
    g.resolving += 1; // triggers wait on the stack instead of resolving at once
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(g.trig_queue.iter().filter(|t| t.src == Some(m)).count(), 1, "the trigger is waiting");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf);
    g.resolving -= 1;
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(life_of(&g, P0), 41, "the trigger does not depend on the Mare staying");
}

#[test]
fn a_stolen_mare_triggers_for_its_new_controller() {
    let mut g = game();
    let m = perm(&mut g, P0, MARE);
    assert!(gain_control(&mut g, P1, m, Duration::Permanent));
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 40, "its owner no longer controls it");
    cast_spell(&mut g, P1, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P1), 41, "its controller gains, for the color its owner chose");
}

#[test]
fn a_phased_out_mare_does_not_trigger() {
    let mut g = game();
    let m = perm(&mut g, P0, MARE);
    g.perm_mut(m).phased = true;
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(life_of(&g, P0), 40);
}

#[test]
fn the_gain_is_recorded_for_the_infusion_cards_this_turn() {
    let mut g = game();
    perm(&mut g, P0, MARE);
    assert!(g.player(P0).gained_turn.is_none());
    cast_spell(&mut g, P0, "Dark Ritual", Ctx::default());
    assert_eq!(g.player(P0).gained_turn.map(|t| t.1), Some(1), "1 life gained this turn");
}
