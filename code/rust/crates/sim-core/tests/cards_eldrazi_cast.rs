//! The Eldrazi cast and enters creatures of the molecule_man deck (impls/eldrazi_cast.rs): Thought-Knot Seer, Oblivion Sower,
//! Desolation Twin, Matter Reshaper and Ulamog, the Ceaseless Hunger. Each clause of the Oracle text on a hand-built
//! position, and the AI's provisional rules. A person's choices are in `practice_eldrazi_cast.rs`.
//!
//! Every test that guards a rule names the mutation it must catch (`MUTATION:`); the builder applied each one, saw the
//! named test fail and reverted it.

use sim_core::engine::control::{self, Duration};
use sim_core::engine::values::{card_name, hand_proper};
use sim_core::engine::{cast, combat, removal, tutors, zones};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::eldrazi_cast;
use sim_core::state::{Ctx, Game};
use sim_core::tag::Tag;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const TKS: &str = "Thought-Knot Seer";
const SOWER: &str = "Oblivion Sower";
const TWIN: &str = "Desolation Twin";
const RESHAPER: &str = "Matter Reshaper";
const HUNGER: &str = "Ulamog, the Ceaseless Hunger";
const ELESH: &str = "Elesh Norn, Mother of Machines";

/// seat 0 plays the molecule_man deck, three opponents
fn tbl() -> Game {
    let mut g = table(&["molecule_man", "tymna_esior", "seph", "kefka"]);
    g.log = Some(vec![]);
    g
}

/// seat 0 against one opponent: the only legal target opponent is P1
fn duel() -> Game {
    let mut g = table(&["molecule_man", "tymna_esior"]);
    g.log = Some(vec![]);
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .chain(g.player(p).lands.iter())
        .copied()
        .filter(|&m| card_name(g, m) == Some(name))
        .collect()
}

fn log_has(g: &Game, s: &str) -> bool {
    g.log.as_ref().unwrap().iter().any(|l| l.contains(s))
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

/// p's hand is exactly these cards
fn set_hand(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<CardId> {
    g.player_mut(p).hand.clear();
    hand(g, p, names)
}

/// the top of p's library, top card first (the top is the end of the `Vec`)
fn set_top(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| take(g, p, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(p).library.push(c);
    }
}

fn hand_names(g: &Game, p: PlayerId) -> Vec<String> {
    hand_proper(g, p).iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn exile_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).exile.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn cast_from_hand(g: &mut Game, p: PlayerId, name: &str) -> bool {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
}

/// mana in p's pool
fn pool(g: &mut Game, p: PlayerId, mana: &[(char, u32)]) {
    for &(c, n) in mana {
        g.player_mut(p).pool.add(c, n);
    }
}

fn kill(g: &mut Game, m: PermId) {
    removal::apply_removal(g, Some(P1), m, "destroy", None).unwrap();
}

/// p's commander is on the battlefield
fn commander_out(g: &mut Game, p: PlayerId) -> PermId {
    let c = g.player(p).cmd;
    g.player_mut(p).set_cmd_zone(c, false);
    let m = perm(g, p, &g.db.get(c).name.to_string());
    g.perm_mut(m).is_cmd = true;
    m
}

// ======================================================== Thought-Knot Seer: the enters trigger
#[test]
fn tks_exiles_the_best_nonland_card_and_leaves_lands() {
    // MUTATION: exiling into the caster's exile; allowing lands; picking by minimum
    let mut g = duel();
    set_hand(&mut g, P1, &["Island", "Island", "Sol Ring", "Lyra Dawnbringer"]);
    let (ring, lyra) = (card(&g, "Sol Ring"), card(&g, "Lyra Dawnbringer"));
    let (wr, wl) = (tutors::card_worth(&g, P1, ring, false), tutors::card_worth(&g, P1, lyra, false));
    assert!(wr != wl, "the position must tell the two apart: {wr} {wl}");
    let best = if wr > wl { "Sol Ring" } else { "Lyra Dawnbringer" };
    let worst = if wr > wl { "Lyra Dawnbringer" } else { "Sol Ring" };
    perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1), vec![best.to_string()], "{:?}", g.log);
    assert!(exile_names(&g, P0).is_empty(), "the opponent's exile, not the caster's");
    let h = hand_names(&g, P1);
    assert_eq!(h.iter().filter(|n| *n == "Island").count(), 2, "lands stay: {h:?}");
    assert!(h.contains(&worst.to_string()) && !h.contains(&best.to_string()));
    assert!(log_has(&g, "reveals their hand"), "the whole hand is revealed in the log");
}

#[test]
fn tks_all_land_hand_exiles_nothing() {
    // MUTATION: picking any card
    let mut g = duel();
    set_hand(&mut g, P1, &["Island", "Forest", "Plains"]);
    perm(&mut g, P0, TKS);
    assert!(exile_names(&g, P1).is_empty() && hand_names(&g, P1).len() == 3, "{:?}", g.log);
}

#[test]
fn tks_impulse_card_held_in_hand_is_not_chosen() {
    // MUTATION: using `hand` instead of `hand_proper`. The held-as-exiled card is the one the AI would otherwise take
    let mut g = duel();
    let cs = set_hand(&mut g, P1, &["Lyra Dawnbringer", "Sol Ring"]);
    let (wl, wr) = (tutors::card_worth(&g, P1, cs[0], false), tutors::card_worth(&g, P1, cs[1], false));
    assert!(wl != wr, "the position must tell the two apart: {wl} {wr}");
    let (held, kept) = if wl > wr { (cs[0], "Sol Ring") } else { (cs[1], "Lyra Dawnbringer") };
    // held in the hand only as an exiled card that may be played (an impulse mark): not in the hand for the rules
    g.player_mut(P1).impulse.push(held);
    perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1), vec![kept.to_string()], "{:?}", g.log);
    assert!(
        g.player(P1).hand.contains(&held) && g.player(P1).impulse.contains(&held),
        "the impulse card and its mark remain"
    );
}

#[test]
fn tks_same_id_real_and_impulse_copy_removes_the_real_one() {
    // MUTATION: removing the last occurrence of the id (the first is the real one: `hand_proper` hides the last)
    let mut g = duel();
    let cs = set_hand(&mut g, P1, &["Sol Ring", "Forest", "Sol Ring"]);
    g.player_mut(P1).impulse.push(cs[2]);
    assert_eq!(hand_proper(&g, P1).len(), 2);
    perm(&mut g, P0, TKS);
    let raw: Vec<String> = g.player(P1).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    assert_eq!(raw, vec!["Forest".to_string(), "Sol Ring".to_string()], "the first copy left the hand: {:?}", g.log);
    assert_eq!(hand_proper(&g, P1).len(), 1, "the copy that stays is the exiled one, which is not in the real hand");
    assert_eq!(g.player(P1).impulse.len(), 1, "and its mark is unchanged");
    assert_eq!(exile_names(&g, P1), vec!["Sol Ring".to_string()]);
}

#[test]
fn tks_exiled_commander_goes_to_command_zone() {
    // the F2 class: a commander card leaving a hand goes to the command zone
    let mut g = duel();
    set_hand(&mut g, P1, &["Island"]);
    let c = g.player(P1).cmd;
    g.player_mut(P1).set_cmd_zone(c, false);
    g.player_mut(P1).hand.push(c);
    perm(&mut g, P0, TKS);
    assert!(g.player(P1).cmd_zone_of(c), "{:?}", g.log);
    assert!(!g.player(P1).hand.contains(&c) && !g.player(P1).exile.contains(&c));
}

#[test]
fn tks_recheck_target_opponent_gone() {
    // the target opponent is chosen as the trigger goes on the stack; a person (P1) answers it with Teferi's Protection
    // (protection from everything), so the target is illegal as it resolves and nothing is exiled (CR 608.2b)
    // MUTATION: drop the `recheck` call in `target_window` (shared code: the test proves the hook relies on it)
    use std::sync::Mutex;
    let mut g = duel();
    g.force_stack_path = true;
    set_hand(&mut g, P1, &["Teferi's Protection", "Sol Ring"]);
    pool(&mut g, P1, &[('W', 3)]);
    let first = Mutex::new(Some(serde_json::json!({"do": "cast", "card": 0})));
    let h =
        std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(move |r: &sim_core::control::Request| {
            if &*r.kind == "priority" {
                return sim_core::control::Answer::Action(
                    first.lock().unwrap().take().unwrap_or_else(|| serde_json::json!({"do": "pass"})),
                );
            }
            if r.choices.is_empty() { sim_core::control::Answer::Yes } else { sim_core::control::Answer::Pick(0) }
        }));
    g.humans.add(P1, h);
    let ring = card(&g, "Sol Ring");
    perm(&mut g, P0, TKS);
    assert!(g.player(P1).hand.contains(&ring), "nothing was exiled: {:?}", g.log);
    assert!(exile_names(&g, P1).iter().all(|n| n != "Sol Ring"), "{:?}", exile_names(&g, P1));
}

#[test]
fn tks_dead_target_opponent_does_nothing() {
    let mut g = duel();
    set_hand(&mut g, P1, &["Sol Ring"]);
    g.player_mut(P1).alive = false;
    perm(&mut g, P0, TKS); // no legal opponent: no trigger, no panic
    assert_eq!(g.player(P1).hand.len(), 1);
}

#[test]
fn tks_opposing_elesh_norn_blanks_enters_not_leaves() {
    let mut g = duel();
    perm(&mut g, P1, ELESH);
    set_hand(&mut g, P1, &["Sol Ring"]);
    let t = perm(&mut g, P0, TKS);
    assert!(exile_names(&g, P1).is_empty(), "an opposing Elesh Norn stops the enters trigger: {:?}", g.log);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), t, "bounce", None).unwrap();
    assert!(!on(&g, t));
    assert_eq!(g.player(P1).hand.len(), n + 1, "the leaves trigger still happens and the opponent draws: {:?}", g.log);
}

#[test]
fn tks_panharmonicon_exiles_two() {
    let mut g = duel();
    perm(&mut g, P0, "Panharmonicon");
    set_hand(&mut g, P1, &["Sol Ring", "Mind Stone", "Arcane Signet", "Island"]);
    perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1).len(), 2, "the doubler adds one instance: {:?}", g.log);
}

#[test]
fn tks_panharmonicon_second_instance_takes_another_opponent_when_hands_tie() {
    // each instance of a doubled trigger chooses its own target (CR 603.3d); the AI's tie-break is the larger hand
    // (PROVISIONAL): after the first exile the other opponents' hands are larger
    let mut g = tbl();
    perm(&mut g, P0, "Panharmonicon");
    for q in 1..4 {
        set_hand(
            &mut g,
            PlayerId(q),
            &["Plains", "Forest", "Serra Angel", "Mask of Memory", "Brainstorm", "Captain America, Team Leader"],
        );
    }
    let c = hand(&mut g, P0, &[TKS])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    let ex: Vec<usize> = (1..4).map(|q| g.player(PlayerId(q)).exile.len()).collect();
    assert_eq!(ex.iter().sum::<usize>(), 2, "two instances, two exiles: {ex:?} {:?}", g.log);
    assert!(ex.iter().all(|&n| n <= 1), "not both from the same opponent here: {ex:?}");
}

#[test]
fn tks_leaves_draw_on_bounce_exile_and_death() {
    for how in ["bounce", "exile", "destroy"] {
        let mut g = duel();
        let t = perm(&mut g, P0, TKS);
        let n = g.player(P1).hand.len();
        removal::apply_removal(&mut g, Some(P1), t, how, None).unwrap();
        assert!(!on(&g, t), "{how}");
        assert_eq!(g.player(P1).hand.len(), n + 1, "{how}: the target opponent draws a card: {:?}", g.log);
    }
}

#[test]
fn tks_hushbringer_death_no_draw_but_exile_draws() {
    // the F3 class: Hushbringer stops "dies" triggers, not a leave by exile
    let mut g = duel();
    perm(&mut g, P1, "Hushbringer");
    let t = perm(&mut g, P0, TKS);
    let n = g.player(P1).hand.len();
    kill(&mut g, t);
    assert_eq!(g.player(P1).hand.len(), n, "a hushed death: no leaves trigger: {:?}", g.log);
    let t2 = perm(&mut g, P0, TKS);
    removal::apply_removal(&mut g, Some(P1), t2, "exile", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n + 1, "exiled, not dying: the trigger happens");
}

#[test]
fn tks_other_permanent_leaving_draws_nothing() {
    // MUTATION: removing the `m == src` guard. Only the leaving permanent's own hook is called, so no behaviour shows it: the
    // static test `hooks_guard_on_their_own_source` is what fails
    let mut g = duel();
    perm(&mut g, P0, TKS);
    let other = token(&mut g, P0, 1);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), other, "destroy", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n, "{:?}", g.log);
}

#[test]
fn tks_leaves_ai_gives_the_card_to_the_least_threatening_opponent() {
    // pins the PROVISIONAL rule
    let mut g = tbl();
    let t = perm(&mut g, P0, TKS);
    perm(&mut g, P1, "Lyra Dawnbringer");
    perm(&mut g, P2, "Hero of Bladehold");
    // P3 has no board: the least threatening
    let th = |q: PlayerId| sim_core::engine::values::threat(&g, P0, q);
    assert!(
        th(PlayerId(3)) < th(P2) && th(PlayerId(3)) < th(P1),
        "P3 is the least threatening: {} {} {}",
        th(PlayerId(3)),
        th(P2),
        th(P1)
    );
    let want = eldrazi_cast::tks_draw_pick(&g, P0).unwrap();
    assert_eq!(want, PlayerId(3));
    let before: Vec<usize> = (0..4).map(|i| g.player(PlayerId(i)).hand.len()).collect();
    kill(&mut g, t);
    let after: Vec<usize> = (0..4).map(|i| g.player(PlayerId(i)).hand.len()).collect();
    assert_eq!(after[3], before[3] + 1, "{:?}", g.log);
    assert_eq!((after[1], after[2]), (before[1], before[2]));
}

#[test]
fn tks_reveal_ai_picks_an_opponent_with_cards_in_hand_then_the_biggest_board() {
    let mut g = tbl();
    for q in [1, 2, 3] {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    hand(&mut g, P2, &["Sol Ring"]);
    hand(&mut g, PlayerId(3), &["Sol Ring"]);
    perm(&mut g, PlayerId(3), "Lyra Dawnbringer");
    assert_eq!(eldrazi_cast::tks_reveal_pick(&g, P0), Some(PlayerId(3)), "cards in hand, then the greater threat");
    g.player_mut(PlayerId(3)).hand.clear();
    assert_eq!(eldrazi_cast::tks_reveal_pick(&g, P0), Some(P2), "an empty hand is passed over for one with cards");
}

#[test]
fn tks_clone_copy_has_both_triggers() {
    // the F4 class: a copy of the card has its abilities
    let mut g = duel();
    set_hand(&mut g, P1, &["Sol Ring", "Mind Stone", "Arcane Signet"]);
    perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1).len(), 1);
    let img = perm(&mut g, P0, "Phantasmal Image");
    assert_eq!(card_name(&g, img).map(|s| s.to_string()), Some(TKS.to_string()), "it copied the Seer");
    assert_eq!(exile_names(&g, P1).len(), 2, "the copy's enters trigger exiled a second card: {:?}", g.log);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), img, "bounce", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n + 1, "and its leaves trigger draws");
}

// ======================================================== Oblivion Sower
#[test]
fn sower_exiles_top_four_and_takes_the_lands() {
    let mut g = duel();
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Island", "Demonic Tutor"]);
    let before = lib_len(&g, P1);
    assert!(cast_from_hand(&mut g, P0, SOWER));
    let mut ex = exile_names(&g, P1);
    ex.sort();
    assert_eq!(ex, vec!["Demonic Tutor".to_string(), "Sol Ring".to_string()], "the lands left exile: {:?}", g.log);
    assert_eq!(lib_len(&g, P1), before - 4, "four cards came off the top");
    for n in ["Forest", "Island"] {
        let ls = named(&g, P0, n);
        assert_eq!(ls.len(), 1, "{n} is under P0's control: {:?}", g.log);
        assert_eq!(g.perm(ls[0]).orig, P1, "{n} stays P1's card");
    }
}

#[test]
fn sower_takes_the_top_four_not_the_bottom() {
    // MUTATION: taking the four from the bottom of the library
    let mut g = duel();
    set_top(&mut g, P1, &["Sol Ring", "Mind Stone", "Arcane Signet", "Demonic Tutor"]);
    let bottom = g.player(P1).library[0];
    let top = *g.player(P1).library.last().unwrap();
    assert!(cast_from_hand(&mut g, P0, SOWER));
    assert!(g.player(P1).library.contains(&bottom) || exile_names(&g, P1).len() == 4);
    assert!(g.player(P1).exile.contains(&top));
    assert_eq!(g.player(P1).exile.len(), 4);
    assert_eq!(g.player(P1).library.first().copied(), Some(bottom), "the bottom card was not touched");
}

#[test]
fn sower_takes_lands_already_in_exile_but_not_another_opponents() {
    // MUTATION: scanning every player's exile
    let mut g = tbl();
    set_top(&mut g, P1, &["Sol Ring", "Mind Stone", "Arcane Signet", "Demonic Tutor"]);
    for n in ["Plains", "Mountain"] {
        let c = take(&mut g, P1, n);
        g.player_mut(P1).exile.push(c);
    }
    let c = take(&mut g, P2, "Swamp");
    g.player_mut(P2).exile.push(c);
    for q in [2, 3] {
        // P2 and P3 have the fewer lands in exile, so the AI aims at P1
        let _ = q;
    }
    assert!(cast_from_hand(&mut g, P0, SOWER));
    assert_eq!(named(&g, P0, "Plains").len() + named(&g, P0, "Mountain").len(), 2, "{:?}", g.log);
    assert!(g.player(P2).exile.contains(&card(&g, "Swamp")), "another opponent's exile is not touched");
    assert!(named(&g, P0, "Swamp").is_empty());
}

#[test]
fn sower_taken_land_goes_to_its_owners_graveyard_when_destroyed() {
    // MUTATION: `orig` not set
    let mut g = duel();
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    assert!(cast_from_hand(&mut g, P0, SOWER));
    let l = named(&g, P0, "Forest")[0];
    sim_core::impls::fixes::destroy_land(&mut g, P0, l).unwrap();
    let f = card(&g, "Forest");
    assert!(g.player(P1).gy.contains(&f), "the owner's graveyard: {:?}", g.log);
    assert!(!g.player(P0).gy.contains(&f));
}

#[test]
fn sower_taken_land_stays_after_its_owner_is_eliminated_current_behaviour() {
    // ELD-SOWER-LEAVE (proposed limit): the engine's `eliminate` clears only the eliminated player's own `perms` and ends
    // control links; a land put onto the battlefield by Sower has no link, so the caster keeps it. This documents what the
    // engine does today; the rules-correct test below is ignored.
    let mut g = tbl();
    for q in 1..4 {
        set_top(&mut g, PlayerId(q), &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    }
    assert!(cast_from_hand(&mut g, P0, SOWER));
    let l = named(&g, P0, "Forest")[0];
    let owner = g.perm(l).orig;
    sim_core::engine::life::eliminate(&mut g, owner);
    assert!(g.perm(l).on_bf && g.player(P0).lands.contains(&l), "the land is still the caster's: {:?}", g.log);
}

#[test]
#[ignore = "ELD-SOWER-LEAVE: CR 800.4a says the objects a player owns leave the game with that player; the engine's eliminate does not remove a land another player controls without a control link"]
fn sower_taken_land_leaves_the_game_with_its_eliminated_owner() {
    let mut g = tbl();
    for q in 1..4 {
        set_top(&mut g, PlayerId(q), &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    }
    assert!(cast_from_hand(&mut g, P0, SOWER));
    let l = named(&g, P0, "Forest")[0];
    let owner = g.perm(l).orig;
    sim_core::engine::life::eliminate(&mut g, owner);
    assert!(!g.perm(l).on_bf && !g.player(P0).lands.contains(&l), "{:?}", g.log);
}

#[test]
fn sower_short_library_exiles_what_is_there() {
    let mut g = duel();
    g.player_mut(P1).library.clear();
    set_top(&mut g, P1, &["Sol Ring", "Mind Stone"]);
    assert!(cast_from_hand(&mut g, P0, SOWER));
    assert_eq!(g.player(P1).exile.len(), 2, "{:?}", g.log);
    assert!(g.player(P1).library.is_empty() && g.player(P1).alive && !g.over, "nobody loses for an empty library here");
}

#[test]
fn sower_countered_still_takes_the_lands() {
    // the cast trigger resolves before the spell, whatever happens to it (named limit ELD-CAST, proposed)
    let mut g = duel();
    g.force_stack_path = true;
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    lands(&mut g, P1, "Island", 3, false);
    set_hand(&mut g, P1, &["Counterspell"]);
    let c = hand(&mut g, P0, &[SOWER])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(named(&g, P0, "Forest").len(), 1, "the trigger had gone first: {:?}", g.log);
}

#[test]
fn sower_lands_trigger_landfall_and_use_no_land_drop() {
    // MUTATION: `add_land` without `land_arrives`
    let mut g = duel();
    perm(&mut g, P0, "Aesi, Tyrant of Gyre Strait"); // "Whenever a land enters under your control, you may draw a card"
    set_top(&mut g, P1, &["Forest", "Island", "Sol Ring", "Mind Stone"]);
    let played = g.player(P0).lands_played;
    let h = g.player(P0).hand.len();
    assert!(cast_from_hand(&mut g, P0, SOWER));
    assert_eq!(g.player(P0).lands_played, played, "no land drop is used");
    // the Sower itself left the hand when it was cast; one draw for each of the two lands
    assert_eq!(g.player(P0).hand.len(), h + 2, "one landfall trigger per land: {:?}", g.log);
}

#[test]
fn sower_no_targetable_opponent_no_trigger() {
    // Shalai under shroud gives P1 hexproof with no creature to target: no legal target, so no trigger item (CR 603.3d)
    let mut g = duel();
    g.force_stack_path = true;
    let shalai = perm(&mut g, P1, "Shalai, Voice of Plenty");
    g.perm_mut(shalai).eot_kw.push("shroud");
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    let before = g.stack_pushes;
    let len = lib_len(&g, P1);
    assert!(cast_from_hand(&mut g, P0, SOWER));
    assert!(g.stack_pushes <= before + 1, "only the spell: {} -> {}", before, g.stack_pushes);
    assert_eq!(lib_len(&g, P1), len, "the library is untouched");
}

// ======================================================== Desolation Twin
#[test]
fn twin_cast_makes_exactly_one_token() {
    // MUTATION: keeping the `tok`/`tokp` tags (a second token as it enters)
    let mut g = duel();
    assert!(cast_from_hand(&mut g, P0, TWIN));
    let big: Vec<PermId> = g
        .player(P0)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && sim_core::engine::values::epow(&g, m) == 10)
        .collect();
    assert_eq!(big.len(), 2, "Twin and one token: {:?}", g.log);
    let toks: Vec<PermId> = big.iter().copied().filter(|&m| g.perm(m).token).collect();
    assert_eq!(toks.len(), 1);
    assert_eq!(sim_core::engine::values::etgh(&g, toks[0]), 10);
}

#[test]
fn twin_put_by_enter_makes_no_token() {
    let mut g = duel();
    perm(&mut g, P0, TWIN);
    assert!(g.player(P0).perms.iter().all(|&m| !g.perm(m).token), "not cast: no trigger");
}

#[test]
fn twin_countered_still_makes_the_token() {
    let mut g = duel();
    g.force_stack_path = true;
    lands(&mut g, P1, "Island", 3, false);
    set_hand(&mut g, P1, &["Counterspell"]);
    let c = hand(&mut g, P0, &[TWIN])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(
        g.player(P0).perms.iter().any(|&m| g.perm(m).token),
        "the token was made whatever happened to Twin: {:?}",
        g.log
    );
}

// ======================================================== Matter Reshaper
fn reshaper(g: &mut Game, p: PlayerId) -> PermId {
    perm(g, p, RESHAPER)
}

#[test]
fn reshaper_mv3_permanent_onto_battlefield() {
    // MUTATION: `< 3` in the mana value test
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Ghostly Prison"]);
    let h = g.player(P0).hand.len();
    kill(&mut g, m);
    assert_eq!(named(&g, P0, "Ghostly Prison").len(), 1, "mana value 3 is eligible: {:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), h);
}

#[test]
fn reshaper_land_on_top_enters_without_a_land_drop() {
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Forest"]);
    let played = g.player(P0).lands_played;
    kill(&mut g, m);
    assert_eq!(named(&g, P0, "Forest").len(), 1, "lands count as permanent cards: {:?}", g.log);
    assert_eq!(g.player(P0).lands_played, played);
}

#[test]
fn reshaper_mv4_permanent_and_instant_go_to_hand() {
    // MUTATION: `<= 4` in the mana value test; no permanent check
    for (name, why) in [("Hero of Bladehold", "mana value 4"), ("Counterspell", "an instant")] {
        let mut g = duel();
        let m = reshaper(&mut g, P0);
        set_top(&mut g, P0, &[name]);
        let c = card(&g, name);
        let h = g.player(P0).hand.len();
        kill(&mut g, m);
        assert_eq!(g.player(P0).hand.len(), h + 1, "{why}: into the hand: {:?}", g.log);
        assert!(g.player(P0).hand.contains(&c) && named(&g, P0, name).is_empty(), "{why}");
    }
}

#[test]
fn reshaper_mv3_instant_goes_to_hand() {
    // MUTATION: no permanent check (a mana value 3 or less instant would enter)
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Brainstorm"]);
    kill(&mut g, m);
    assert!(g.player(P0).hand.contains(&card(&g, "Brainstorm")), "{:?}", g.log);
}

#[test]
fn reshaper_empty_library_does_nothing() {
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    g.player_mut(P0).library.clear();
    let h = g.player(P0).hand.len();
    kill(&mut g, m);
    assert_eq!(g.player(P0).hand.len(), h);
    assert!(g.player(P0).alive && !g.over, "nobody loses: it is not a draw");
}

#[test]
fn reshaper_ai_legend_duplicate_goes_to_hand() {
    let mut g = duel();
    perm(&mut g, P0, "Thrasios, Triton Hero");
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Thrasios, Triton Hero"]);
    let c = card(&g, "Thrasios, Triton Hero");
    kill(&mut g, m);
    assert!(g.player(P0).hand.contains(&c), "a second copy of a legend the AI controls goes to hand: {:?}", g.log);
    assert_eq!(named(&g, P0, "Thrasios, Triton Hero").len(), 1);
    // a legend it does not control enters
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Thrasios, Triton Hero"]);
    kill(&mut g, m);
    assert_eq!(named(&g, P0, "Thrasios, Triton Hero").len(), 1, "{:?}", g.log);
}

#[test]
fn reshaper_hushbringer_no_trigger() {
    let mut g = duel();
    perm(&mut g, P1, "Hushbringer");
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Ghostly Prison"]);
    let len = lib_len(&g, P0);
    kill(&mut g, m);
    assert_eq!(lib_len(&g, P0), len, "Hushbringer stops dies triggers: {:?}", g.log);
}

#[test]
fn reshaper_sacrificed_triggers() {
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Ghostly Prison"]);
    zones::die(&mut g, m, sim_core::sym::intern("sac")).unwrap();
    assert_eq!(named(&g, P0, "Ghostly Prison").len(), 1, "{:?}", g.log);
}

#[test]
fn reshaper_stolen_reveals_its_controllers_library() {
    // the F5 class. MUTATION: using the owner (`orig`)
    let mut g = duel();
    let m = reshaper(&mut g, P1);
    set_top(&mut g, P0, &["Ghostly Prison"]);
    set_top(&mut g, P1, &["Hero of Bladehold"]);
    assert!(control::gain_control(&mut g, P0, m, Duration::Permanent));
    let (l1, l0) = (lib_len(&g, P1), lib_len(&g, P0));
    kill(&mut g, m);
    assert_eq!(lib_len(&g, P0), l0 - 1, "the thief's library was read: {:?}", g.log);
    assert_eq!(lib_len(&g, P1), l1, "not the owner's");
    assert_eq!(named(&g, P0, "Ghostly Prison").len(), 1);
}

/// a person who records, as each question comes, whether the top of its library is still `top` and how many cards its hand
/// holds, and answers a choice with the first of its options and yes/no questions with `yes`
struct Watcher {
    top: CardId,
    seen: std::sync::Mutex<Vec<(String, bool, usize)>>,
    yes: bool,
}

impl sim_core::control::Human for Watcher {
    fn ask(&self, g: &Game, seat: PlayerId, req: sim_core::control::Request) -> sim_core::control::Answer {
        use sim_core::control::Answer;
        let still = g.player(seat).library.last() == Some(&self.top);
        self.seen.lock().unwrap().push((req.prompt.clone(), still, g.player(seat).hand.len()));
        if &*req.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else if req.prompt.starts_with("Matter Reshaper") {
            Answer::Pick(if self.yes { 0 } else { 1 })
        } else {
            Answer::Pick(0)
        }
    }
    fn tell(&self, _seat: PlayerId, _kind: sim_core::sym::Sym, _text: &str) {}
}

#[test]
fn reshaper_card_stays_in_library_until_the_person_answers() {
    // MUTATION: popping the card before the answer
    let mut g = duel();
    let m = reshaper(&mut g, P0);
    set_top(&mut g, P0, &["Ghostly Prison"]);
    let top = *g.player(P0).library.last().unwrap();
    let w = std::sync::Arc::new(Watcher { top, seen: Default::default(), yes: true });
    g.humans.add(P0, w.clone());
    kill(&mut g, m);
    let seen = w.seen.lock().unwrap();
    let ask = seen.iter().find(|s| s.0.starts_with("Matter Reshaper")).expect("the person was asked");
    assert!(ask.1, "the card was still on top of the library when the person was asked");
    assert!(ask.0.contains("Ghostly Prison"), "{}", ask.0);
    drop(seen);
    assert!(!g.player(P0).library.contains(&top), "and it left the library after the answer");
    assert_eq!(named(&g, P0, "Ghostly Prison").len(), 1);
}

// ======================================================== Ulamog, the Ceaseless Hunger: the cast trigger
fn plain_filter(_: &Game, _: PermId) -> bool {
    true
}

#[test]
fn hunger_exiles_two_opposing_permanents_including_indestructible() {
    // MUTATION: the indestructible filter copied from `ulamog_pick`
    let mut g = duel();
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let colossus = perm(&mut g, P1, "Darksteel Colossus");
    let ring = perm(&mut g, P1, "Sol Ring");
    assert!(sim_core::engine::values::indestructible(&g, colossus));
    let pick =
        eldrazi_cast::hunger_pick(&g, P0, &|g, m| sim_core::engine::choice::perm_legal(g, P0, None, m, &plain_filter))
            .unwrap()
            .perms(0);
    assert_eq!(pick.len(), 2, "two targets: {pick:?}");
    assert!(
        pick.contains(&colossus),
        "the indestructible Colossus is among the two best targets: it is exiled, not destroyed"
    );
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    for m in [lyra, colossus, ring] {
        assert_eq!(on(&g, m), !pick.contains(&m), "exactly the two picked left the battlefield: {:?}", g.log);
    }
    assert!(
        g.player(P1).exile.contains(&card(&g, "Darksteel Colossus")),
        "exiled, in its owner's exile (it is not a graveyard card)"
    );
    assert_eq!(named(&g, P0, HUNGER).len(), 1, "Ulamog resolved");
}

#[test]
fn hunger_ai_takes_indestructible_nonland_permanents() {
    // the whole point of exile: an indestructible Colossus is a target, not skipped
    let mut g = duel();
    let colossus = perm(&mut g, P1, "Darksteel Colossus");
    perm(&mut g, P1, "Plains");
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    assert!(!on(&g, colossus), "exiled: {:?}", g.log);
}

#[test]
fn hunger_fewer_than_two_legal_targets_no_trigger() {
    // MUTATION: `Slot::one` or `up_to`
    let mut g = duel();
    g.force_stack_path = true;
    // every land and permanent of the table: only the Sol Ring (P1's) is on the battlefield
    for q in [P0, P1] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    let ring = perm(&mut g, P1, "Sol Ring");
    let before = g.stack_pushes;
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    assert!(on(&g, ring), "one legal target is not enough for exactly two: {:?}", g.log);
    assert!(g.stack_pushes <= before + 1, "no trigger item: {} -> {}", before, g.stack_pushes);
}

#[test]
fn hunger_exactly_two_legal_includes_own() {
    let mut g = duel();
    for q in [P0, P1] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    let theirs = perm(&mut g, P1, "Sol Ring");
    let mine = perm(&mut g, P0, "Mind Stone");
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    assert!(!on(&g, theirs) && !on(&g, mine), "both are exiled, the caster's own too: {:?}", g.log);
}

/// P1 is a person who, at its first `casts` priorities, casts the first card of its hand (Swords to Plowshares) and aims
/// each at the first choice that names the next of `words`; after that it passes
fn responder(g: &mut Game, casts: usize, words: &'static [&'static str]) {
    use sim_core::control::{Answer, Request};
    use std::sync::{Arc, Mutex};
    let left = Arc::new(Mutex::new(casts));
    let aimed = Arc::new(Mutex::new(0usize));
    let h = Arc::new(sim_core::human::script::ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            let mut l = left.lock().unwrap();
            if *l > 0 {
                *l -= 1;
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let mut k = aimed.lock().unwrap();
        let w = words.get(*k).copied().unwrap_or("");
        match r.choices.iter().position(|c| c.contains(w)) {
            Some(i) => {
                *k += 1;
                Answer::Pick(i)
            }
            None if r.choices.is_empty() => Answer::Yes,
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P1, h);
}

#[test]
fn hunger_recheck_one_target_removed_in_response_other_exiled() {
    // MUTATION: no recheck. The person (P1) answers the trigger with Swords to Plowshares on one of its two targets: that
    // target is gone as the trigger resolves, it is dropped, and the other is still exiled (CR 608.2b)
    let mut g = duel();
    g.force_stack_path = true;
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P1, "Sol Ring");
    set_hand(&mut g, P1, &["Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 1)]);
    responder(&mut g, 1, &["Lyra"]);
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(log_has(&g, "Tymna/Esior casts Swords to Plowshares"), "the response was cast: {:?}", g.log);
    assert!(!on(&g, lyra) && !on(&g, ring), "both left, one by Swords and one by Ulamog: {:?}", g.log);
    // Lyra went with Swords (to its owner's exile) before Ulamog's trigger resolved: Ulamog's log names only the Ring
    assert!(!log_has(&g, "Ulamog, the Ceaseless Hunger: exile Lyra Dawnbringer"), "{:?}", g.log);
    assert!(log_has(&g, "Ulamog, the Ceaseless Hunger: exile Sol Ring"), "{:?}", g.log);
}

#[test]
fn hunger_recheck_both_removed_in_response_nothing_more_happens() {
    // MUTATION: no recheck. Two Swords remove both of its targets: the trigger does nothing at all
    let mut g = duel();
    g.force_stack_path = true;
    let hero = perm(&mut g, P1, "Hero of Bladehold");
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P1, "Sol Ring");
    set_hand(&mut g, P1, &["Swords to Plowshares", "Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 2)]);
    // the AI's two targets are its best two: the creatures
    let ai =
        eldrazi_cast::hunger_pick(&g, P0, &|g, m| sim_core::engine::choice::perm_legal(g, P0, None, m, &plain_filter))
            .unwrap();
    assert!(
        ai.perms(0).contains(&lyra) && ai.perms(0).contains(&hero),
        "the position: the AI aims at both creatures: {ai:?}"
    );
    responder(&mut g, 2, &["Lyra", "Hero"]);
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(!on(&g, lyra) && !on(&g, hero), "{:?}", g.log);
    assert!(on(&g, ring), "nothing else is exiled: the trigger had lost both targets: {:?}", g.log);
    assert!(log_has(&g, "its targets are gone; it does nothing"), "{:?}", g.log);
    assert!(!log_has(&g, "Ulamog, the Ceaseless Hunger: exile Sol Ring"), "{:?}", g.log);
}

#[test]
fn hunger_recheck_phased_out_target_dropped_other_exiled() {
    // MUTATION: no recheck (the hook's own `on_bf` test does not see a phased-out permanent as gone). The person (P1)
    // answers the trigger with Teferi's Protection: its permanents phase out, so they are no longer legal targets; the
    // other opponent's permanent is still exiled (CR 608.2b)
    let mut g = tbl();
    g.force_stack_path = true;
    for q in [P1, P2, PlayerId(3)] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let hero = perm(&mut g, P2, "Hero of Bladehold");
    let ring = perm(&mut g, PlayerId(3), "Sol Ring");
    let ai =
        eldrazi_cast::hunger_pick(&g, P0, &|g, m| sim_core::engine::choice::perm_legal(g, P0, None, m, &plain_filter))
            .unwrap();
    assert!(
        ai.perms(0).contains(&lyra) && ai.perms(0).contains(&hero),
        "the position: the AI aims at Lyra and Hero: {ai:?}"
    );
    set_hand(&mut g, P1, &["Teferi's Protection"]);
    pool(&mut g, P1, &[('W', 3)]);
    responder(&mut g, 1, &[]);
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(log_has(&g, "casts Teferi's Protection"), "{:?}", g.log);
    assert!(g.perm(lyra).on_bf, "Lyra phased out and was not exiled: {:?}", g.log);
    assert!(!g.perm(hero).on_bf, "the other target is still exiled: {:?}", g.log);
    assert!(g.perm(ring).on_bf);
    assert!(!log_has(&g, "exile Lyra Dawnbringer"), "{:?}", g.log);
}

#[test]
fn hunger_ai_protection_that_phases_out_the_other_target_leaves_it_alone() {
    // MUTATION: no legality check before each target. P1 (an AI) answers the exile of its commander with Teferi's
    // Protection, which phases out all its permanents: the other target is then illegal and is not exiled (CR 608.2b)
    let mut g = duel();
    for q in [P0, P1] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    let cmd = g.player(P1).cmd;
    let cname = g.db.get(cmd).name.to_string();
    let boss = perm(&mut g, P1, &cname);
    g.perm_mut(boss).is_cmd = true;
    let ring = perm(&mut g, P1, "Sol Ring");
    lands(&mut g, P1, "Plains", 3, false);
    set_hand(&mut g, P1, &["Teferi's Protection"]);
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    assert!(log_has(&g, "protects"), "the position is one in which the AI protects its commander: {:?}", g.log);
    assert!(on(&g, ring), "the Sol Ring stays on the battlefield (phased out): {:?}", g.log);
    assert!(g.perm(ring).phased, "{:?}", g.log);
    // Teferi's Protection exiles itself as it resolves; nothing else of P1's is in exile
    assert_eq!(exile_names(&g, P1), vec!["Teferi's Protection".to_string()], "{:?}", g.log);
    assert!(on(&g, boss) && g.perm(boss).phased, "the commander is protected: {:?}", g.log);
}

#[test]
fn hunger_recheck_both_phased_out_nothing_exiled() {
    // MUTATION: no recheck. Both targets are the responder's permanents: Teferi's Protection phases both out
    let mut g = duel();
    g.force_stack_path = true;
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let hero = perm(&mut g, P1, "Hero of Bladehold");
    set_hand(&mut g, P1, &["Teferi's Protection"]);
    pool(&mut g, P1, &[('W', 3)]);
    responder(&mut g, 1, &[]);
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(g.perm(lyra).on_bf && g.perm(hero).on_bf, "{:?}", g.log);
    assert!(log_has(&g, "its targets are gone; it does nothing"), "{:?}", g.log);
    assert!(!log_has(&g, "is removed: exile"), "{:?}", g.log);
}

#[test]
fn hunger_commander_target_goes_to_command_zone() {
    // the F2 class
    let mut g = duel();
    let cmd = commander_out(&mut g, P1);
    let c = g.player(P1).cmd;
    perm(&mut g, P1, "Sol Ring");
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    assert!(!on(&g, cmd));
    assert!(g.player(P1).cmd_zone_of(c), "{:?}", g.log);
    assert!(!g.player(P1).exile.contains(&c));
}

#[test]
fn hunger_countered_still_exiles() {
    let mut g = duel();
    g.force_stack_path = true;
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    perm(&mut g, P1, "Sol Ring");
    lands(&mut g, P1, "Island", 3, false);
    set_hand(&mut g, P1, &["Counterspell"]);
    let c = hand(&mut g, P0, &[HUNGER])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(!on(&g, lyra), "the trigger resolved whatever happened to the spell: {:?}", g.log);
}

#[test]
fn hunger_own_permanent_exiled_without_protect_response() {
    // MUTATION: `apply_removal` on its own permanents. P0 holds a protection spell (and the lands for it) that it casts for
    // a token worth protecting against an opponent's exile, and casts nothing for its own exile
    let mut g = duel();
    for q in [P0, P1] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    // a token (the AI gives up its tokens first, so the lands that pay for the spell stay) that is worth protecting
    let mine = token(&mut g, P0, 6);
    g.perm_mut(mine).is_cmd = true;
    let theirs = perm(&mut g, P1, "Sol Ring");
    lands(&mut g, P0, "Forest", 2, false);
    set_hand(&mut g, P0, &["Heroic Intervention"]);
    let swords = card(&g, "Swords to Plowshares");
    let mut probe = g.clone();
    removal::apply_removal(&mut probe, Some(P1), mine, "exile", Some(swords)).unwrap();
    assert!(on(&probe, mine), "the position is one in which the AI protects the token from an opponent's exile");
    assert!(cast_from_hand(&mut g, P0, HUNGER));
    assert!(!on(&g, mine) && !on(&g, theirs), "{:?}", g.log);
    assert!(g.player(P0).hand.contains(&card(&g, "Heroic Intervention")), "P0 cast nothing: {:?}", g.log);
}

#[test]
fn hunger_ai_pick_tiers() {
    let mut g = tbl();
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P2, "Sol Ring");
    let basic = lands(&mut g, P1, "Plains", 1, false)[0];
    let _mine = token(&mut g, P0, 1);
    let ch =
        eldrazi_cast::hunger_pick(&g, P0, &|g, m| sim_core::engine::choice::perm_legal(g, P0, None, m, &plain_filter))
            .unwrap();
    let ps = ch.perms(0);
    assert_eq!(ps.len(), 2);
    assert!(ps.iter().all(|m| g.perm(*m).owner != P0), "opposing permanents first: {ps:?}");
    assert!(!ps.contains(&basic), "a basic land comes after the nonland permanents");
    assert!(ps.contains(&lyra) || ps.contains(&ring));
}

#[test]
fn hunger_ai_own_permanents_only_when_nothing_else() {
    let mut g = duel();
    for q in [P0, P1] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    let t = token(&mut g, P0, 1);
    let bear = perm(&mut g, P0, "Lyra Dawnbringer");
    let ch =
        eldrazi_cast::hunger_pick(&g, P0, &|g, m| sim_core::engine::choice::perm_legal(g, P0, None, m, &plain_filter))
            .unwrap();
    assert_eq!(ch.perms(0).len(), 2);
    assert_eq!(ch.perms(0)[0], t, "its cheapest token first");
    let _ = bear;
}

// ======================================================== Ulamog, the Ceaseless Hunger: the attack trigger
fn attack(g: &mut Game, m: PermId, defender: PlayerId, d: PlayerId) {
    g.atk_targets = vec![(m, defender)];
    combat::attack_triggers(g, P0, &[m], d).unwrap();
}

#[test]
fn hunger_attack_exiles_top_twenty_face_up() {
    // MUTATION: the attacker's exile; using `mill`
    let mut g = duel();
    let u = perm(&mut g, P0, HUNGER);
    g.player_mut(P1).library.truncate(30);
    let (gy0, gy1) = (g.player(P1).gy.len(), g.player(P0).gy.len());
    let top = *g.player(P1).library.last().unwrap();
    attack(&mut g, u, P1, P1);
    assert_eq!(lib_len(&g, P1), 10, "{:?}", g.log);
    assert_eq!(g.player(P1).exile.len(), 20, "the defender's exile, face up");
    assert!(g.player(P1).exile.contains(&top));
    assert_eq!((g.player(P1).gy.len(), g.player(P0).gy.len()), (gy0, gy1), "not a mill: no graveyard");
    assert!(g.player(P0).exile.is_empty(), "not the attacker's exile");
}

#[test]
fn hunger_attack_short_library_exiles_all_no_loss() {
    let mut g = duel();
    let u = perm(&mut g, P0, HUNGER);
    g.player_mut(P1).library.truncate(12);
    attack(&mut g, u, P1, P1);
    assert_eq!(g.player(P1).exile.len(), 12);
    assert!(g.player(P1).library.is_empty() && g.player(P1).alive && !g.over, "nobody loses for it");
}

#[test]
fn hunger_attack_planeswalker_defender_is_its_controller() {
    let mut g = tbl();
    let u = perm(&mut g, P0, HUNGER);
    let (l1, l2) = (lib_len(&g, P1), lib_len(&g, P2));
    // the declaration is against P1, but this attacker goes at a planeswalker of P2's
    attack(&mut g, u, P2, P1);
    assert_eq!(lib_len(&g, P2), l2 - 20, "{:?}", g.log);
    assert_eq!(lib_len(&g, P1), l1);
}

#[test]
fn hunger_attack_under_humility_exiles_nothing() {
    // the F10 class: abilities off. A Humility effect leaves the card with none
    let mut g = duel();
    let u = perm(&mut g, P0, HUNGER);
    g.perm_mut(u).neutered = true;
    let len = lib_len(&g, P1);
    attack(&mut g, u, P1, P1);
    assert_eq!(lib_len(&g, P1), len, "{:?}", g.log);
}

#[test]
fn hunger_attack_without_the_attacker_in_the_declaration_does_nothing() {
    // MUTATION: removing the `atk.contains(&src)` guard: another creature's attack must not trigger it
    let mut g = duel();
    perm(&mut g, P0, HUNGER);
    let other = token(&mut g, P0, 2);
    let len = lib_len(&g, P1);
    attack(&mut g, other, P1, P1);
    assert_eq!(lib_len(&g, P1), len, "{:?}", g.log);
}

// ======================================================== records and static checks
#[test]
fn records_full_and_tags() {
    let g = duel();
    let overrides = std::fs::read_to_string(data_dir().join("card_overrides.toml")).unwrap();
    let cards = std::fs::read_to_string(data_dir().join("cards.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&cards).unwrap();
    for n in [TKS, SOWER, TWIN, RESHAPER, HUNGER] {
        let head = format!("[\"{n}\"]\n");
        let at = overrides.find(&head).unwrap_or_else(|| panic!("{n}: no stanza"));
        let body: String =
            overrides[at + head.len()..].lines().take_while(|l| !l.starts_with('[')).collect::<Vec<_>>().join("\n");
        assert!(body.contains("status = \"Full\""), "{n}");
        assert!(
            !body.replace("none accepted", "").contains("accepted"),
            "{n}: a limit is proposed, never accepted, until JD says so"
        );
        let rec = json["cards"].as_array().unwrap().iter().find(|c| c["name"] == n).unwrap();
        assert!(rec["unparsed"].as_array().unwrap().is_empty(), "{n}: {:?}", rec["unparsed"]);
    }
    // Twin makes its token as it is cast, so the generic tags that made one as it entered are gone
    let twin = g.db.get(card(&g, TWIN));
    assert!(!twin.tag(Tag::Tok) && !twin.tag(Tag::Tokp), "Desolation Twin must not keep tok/tokp");
    // Ulamog is indestructible and legendary
    let u = g.db.get(card(&g, HUNGER));
    assert!(u.tag(Tag::Leg) && u.has_kw("indestructible"));
}

/// `src/impls/eldrazi_cast.rs` with comments blanked, and the body of `fn name(`
fn body_of_fn(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/impls/eldrazi_cast.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let mut blanked = String::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap();
        blanked.push_str(code);
        blanked.push('\n');
    }
    let at = blanked.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
    let open = blanked[at..].find('{').unwrap() + at;
    let (mut depth, mut end) = (0, open);
    for (j, ch) in blanked[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + j;
                    break;
                }
            }
            _ => {}
        }
    }
    blanked[open..end].to_string()
}

#[test]
fn hooks_read_nothing_before_their_window() {
    // a queued hook's existence probe stops at its window: the hand, the library and the defender are read after it
    for (f, window, reads) in [
        ("tks_etb", "target_window(", vec!["hand_proper(", "hand_count(", ".library", ".hand"]),
        ("tks_leaves", "target_window(", vec!["draw(", ".library", ".hand"]),
        ("reshaper_dies", "trigger_window(", vec![".library", ".hand", "is_human(", "yes_no("]),
        ("hunger_attack", "trigger_window(", vec!["exile_top(", ".library", "atk_targets.iter().find(|x| x.0 == src)"]),
    ] {
        let body = body_of_fn(f);
        let w = body.find(window).unwrap_or_else(|| panic!("{f}: no {window}"));
        // the guards before the window read only the source, the controller and the declaration
        for r in reads {
            if let Some(i) = body.find(r) {
                assert!(i > w || r.starts_with("atk_targets"), "{f}: `{r}` is read before its window");
            }
        }
        assert!(!body[..w].contains("trig_probe"), "{f}");
    }
}

#[test]
fn hooks_guard_on_their_own_source() {
    for f in ["tks_etb", "tks_leaves", "reshaper_dies"] {
        let body = body_of_fn(f);
        let guard = body.find("m != src").unwrap_or_else(|| panic!("{f}: no `m != src` guard"));
        assert!(guard < body.find("trigger_controller").unwrap(), "{f}: the guard comes first");
    }
    assert!(body_of_fn("hunger_attack").contains("!atk.contains(&src)"));
}
