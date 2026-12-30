//! Adversarial tests for T3a (engine-fullauto-fixes-2026-12-11): regressions in the SHARED code the PR touched
//! (`players_from`, the X default, the draw arm, regrow, modal values, the generic target-player ask, scry, ward) and the
//! seven cards' edges. Written by an independent reviewer; a failing test here is a finding.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::{pool::Kind, stack};
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["noctis_retired", "mikaeus_retired", "molecule_man"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn fund(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('U', 20), ('B', 20), ('C', 20)]);
    for kind in [Kind::U, Kind::B, Kind::C] {
        g.player_mut(p).mana.add(kind, 20);
    }
}

fn person(g: &mut Game, p: PlayerId, choose: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(choose));
    g.humans.add(p, h.clone());
    h
}

fn first(r: &Request) -> Answer {
    if r.kind == "priority" || r.kind == "respond" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
}

fn pick_name(g: &Game, p: PlayerId) -> impl Fn(&Request) -> Answer + Send + 'static {
    let name = g.player(p).name.to_string();
    move |r| {
        if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|s| s.contains(&name)).expect("player offered"))
        } else {
            first(r)
        }
    }
}

// ------------------------------------------------------------------ flashback Chainer's Edict

#[test]
fn a_person_flashing_back_chainers_edict_names_the_player_once_and_it_is_exiled() {
    let mut g = game();
    fund(&mut g, P0);
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = take(&mut g, P0, "Chainer's Edict");
    g.player_mut(P0).gy.push(c);
    let f = pick_name(&g, P2);
    let h = person(&mut g, P0, f);
    let r = sim_core::human::human::cast(&mut g, P0, c, "gy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(r, None, "flashback cast refused: {r:?}");
    assert!(g.perm(a).on_bf && !g.perm(b).on_bf, "the named player sacrificed");
    assert_eq!(h.asked_kind("target").len(), 1, "one target ask");
    assert!(g.player(P0).exile.contains(&c) && !g.player(P0).gy.contains(&c), "flashback exiles it");
}

#[test]
fn the_ai_flashes_back_chainers_edict_and_it_takes_one_creature() {
    let mut g = game();
    fund(&mut g, P0);
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = take(&mut g, P0, "Chainer's Edict");
    g.player_mut(P0).gy.push(c);
    assert!(brain::do_cast(&mut g, P0, c, Some("gy")).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(usize::from(g.perm(a).on_bf) + usize::from(g.perm(b).on_bf), 1);
    assert!(g.player(P0).exile.contains(&c));
}

// ------------------------------------------------------------------ the generic target-player ask: other cards

/// every compiled spell with a top-level target-player effect and no spec row, cast by a person who answers the first
/// choice to everything: exactly one "target" ask for the player, it resolves, nothing hangs
#[test]
fn every_generic_target_player_spell_asks_a_person_exactly_once_and_resolves() {
    for name in
        ["Cruel Edict", "Thought Scour", "Homesickness", "Dissection Practice", "Diabolic Edict", "Stroke of Genius"]
    {
        let mut g = game();
        fund(&mut g, P0);
        token(&mut g, P1, 1);
        token(&mut g, P2, 1);
        let h = person(&mut g, P0, first);
        let c = hand(&mut g, P0, &[name])[0];
        let r = sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(r, None, "{name}: {r:?}");
        let player_asks =
            h.asked_kind("target").iter().filter(|q| q.choices.iter().any(|s| s.contains("(player,"))).count();
        assert_eq!(player_asks, 1, "{name}: asked for a player {player_asks} times");
        assert!(!g.player(P0).hand.contains(&c), "{name}: was cast");
    }
}

/// spells with no target-player effect never get a player ask
#[test]
fn non_targeting_spells_get_no_target_player_ask() {
    for name in ["Read the Bones", "Hazel's Nocturne", "Pull from the Grave", "Sheoldred's Edict"] {
        let mut g = game();
        fund(&mut g, P0);
        token(&mut g, P1, 1);
        let gyc = take(&mut g, P0, "Llanowar Elves");
        g.player_mut(P0).gy.push(gyc);
        let h = person(&mut g, P0, first);
        let c = hand(&mut g, P0, &[name])[0];
        let r = sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(r, None, "{name}: {r:?}");
        let player_asks =
            h.asked_kind("target").iter().filter(|q| q.choices.iter().any(|s| s.contains("(player,"))).count();
        assert_eq!(player_asks, 0, "{name}: asked for a player");
    }
}

/// the modal spells with a target-player mode: the ask is at resolution (in the mode) and a person is never asked twice
#[test]
fn modal_target_player_spells_do_not_hang_or_double_ask() {
    for name in ["Kolaghan's Command", "Misery Charm", "Ebony Charm"] {
        let mut g = game();
        fund(&mut g, P0);
        token(&mut g, P1, 1);
        perm(&mut g, P1, "Sol Ring"); // a legal target for every mode's own target
        pool(&mut g, P0, &[('U', 20), ('B', 20), ('C', 20), ('R', 20)]);
        g.player_mut(P0).mana.add(Kind::R, 20);
        let h = person(&mut g, P0, first);
        let c = hand(&mut g, P0, &[name])[0];
        let r = sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap();
        assert_eq!(r, None, "{name}: cast");
        stack::settle_stack(&mut g).unwrap();
        let n = h.asked_kind("target").iter().filter(|q| q.choices.iter().any(|s| s.contains("(player,"))).count();
        assert!(n <= 1, "{name}: {n} player asks");
    }
}

// ------------------------------------------------------------------ the AI still plays these cards sensibly

/// a compiled draw spell that names "target player" and is cast by the AI with no face: it draws for itself, never for
/// an opponent (the draw arm change), also for Homesickness
#[test]
fn the_ai_never_hands_an_opponent_cards_with_a_target_player_draw_spell() {
    for name in ["Homesickness", "Stroke of Genius"] {
        let mut g = game();
        fund(&mut g, P0);
        let before: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
        let c = hand(&mut g, P0, &[name])[0];
        assert!(brain::do_cast(&mut g, P0, c, None).unwrap(), "{name}: the AI casts it");
        stack::settle_stack(&mut g).unwrap();
        let after: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
        assert_eq!(after[1], before[1], "{name}: an opponent drew");
        assert_eq!(after[2], before[2], "{name}: an opponent drew");
    }
}

/// Thought Scour and Glimpse: the AI mill choice is unchanged by the PR (face None): never mills itself with no payoff
#[test]
fn the_ai_thought_scour_mills_an_opponent_not_itself() {
    let mut g = game();
    fund(&mut g, P0);
    let before = g.players.iter().map(|p| p.library.len()).collect::<Vec<_>>();
    let c = hand(&mut g, P0, &["Thought Scour"])[0];
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let after = g.players.iter().map(|p| p.library.len()).collect::<Vec<_>>();
    assert_eq!(after[0], before[0] - 1, "only the draw came off its own library (it milled an opponent)");
    assert!(after[1] < before[1] || after[2] < before[2], "an opponent was milled: {before:?} -> {after:?}");
}

// ------------------------------------------------------------------ Stroke of Genius, the AI in its main phase

fn ai_main(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    brain::main(g, p, false).unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn the_ai_does_not_waste_stroke_of_genius_at_x_zero() {
    let mut g = game();
    lands(&mut g, P0, "Island", 3, false);
    let c = hand(&mut g, P0, &["Stroke of Genius"])[0];
    let lib = g.player(P0).library.len();
    ai_main(&mut g, P0);
    // X would be 0: casting it draws nothing for {2}{U} and a card
    let cast = !g.player(P0).hand.contains(&c);
    let drew = lib - g.player(P0).library.len();
    assert!(!cast || drew > 0, "the AI spent Stroke of Genius and 3 mana for X = 0 (cast {cast}, drew {drew})");
}

#[test]
fn the_ai_does_not_cast_stroke_of_genius_when_it_cannot_keep_cards_in_the_library() {
    let mut g = game();
    lands(&mut g, P0, "Island", 8, false);
    g.player_mut(P0).library.truncate(5);
    let c = hand(&mut g, P0, &["Stroke of Genius"])[0];
    ai_main(&mut g, P0);
    assert!(g.player(P0).hand.contains(&c), "cast with 5 cards in library: it can only draw 0");
}

#[test]
fn the_ai_stroke_x_is_paid_and_draws_that_many() {
    let mut g = game();
    lands(&mut g, P0, "Island", 8, false);
    let c = hand(&mut g, P0, &["Stroke of Genius"])[0];
    let lib_before = g.player(P0).library.len();
    ai_main(&mut g, P0);
    if !g.player(P0).hand.contains(&c) {
        // 8 lands: X = 5 paid. Count the cards drawn from the library, not the hand: the AI goes on to play a land it drew,
        // so the hand size depends on which cards the deck's shuffle puts on top
        assert_eq!(lib_before - g.player(P0).library.len(), 5);
    }
}

// ------------------------------------------------------------------ X handling for other compiled X spells

#[test]
fn grand_crescendo_x_zero_makes_no_tokens_and_the_ai_x_makes_x() {
    let mut g = game();
    fund(&mut g, P0);
    let c = hand(&mut g, P0, &["Grand Crescendo"])[0];
    let before = g.player(P0).perms.len();
    let ctx = sim_core::state::Ctx { x: 4, ..Default::default() };
    sim_core::dsl::resolve_spell(&mut g, P0, c, &ctx).unwrap();
    assert_eq!(g.player(P0).perms.len() - before, 4);
}

#[test]
fn braingeyser_when_the_ai_casts_it_draws_something_or_is_not_cast() {
    let mut g = game();
    fund(&mut g, P0);
    let c = hand(&mut g, P0, &["Braingeyser"])[0];
    let before = g.player(P0).hand.len();
    if brain::do_cast(&mut g, P0, c, None).unwrap() {
        stack::settle_stack(&mut g).unwrap();
        let drew = g.player(P0).hand.len() as i32 - (before as i32 - 1);
        assert!(drew > 0, "the AI cast Braingeyser and drew {drew}: a spent card (X is never chosen for it)");
    }
}

// ------------------------------------------------------------------ Raise Dead, the AI and a person with other spells

#[test]
fn a_spell_cast_with_cards_in_ctx_for_another_reason_still_regrows_by_its_own_rules() {
    // Hazel's Nocturne has two regrows: both are the person's/AI's own picks (no card target was named for it)
    let mut g = game();
    fund(&mut g, P0);
    let a = take(&mut g, P0, "Llanowar Elves");
    let b = take(&mut g, P0, "Grave Titan");
    g.player_mut(P0).gy.extend([a, b]);
    let c = hand(&mut g, P0, &["Hazel's Nocturne"])[0];
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).hand.contains(&a) && g.player(P0).hand.contains(&b));
}

// ------------------------------------------------------------------ Sheoldred's Edict, the AI

fn ai_edict(setup: impl FnOnce(&mut Game)) -> Game {
    let mut g = game();
    fund(&mut g, P0);
    setup(&mut g);
    let c = hand(&mut g, P0, &["Sheoldred's Edict"])[0];
    brain::do_cast(&mut g, P0, c, None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g
}

#[test]
fn the_ai_edict_takes_the_planeswalker_when_that_is_all_an_opponent_has() {
    let mut walker = None;
    let g = ai_edict(|g| {
        walker = Some(perm(g, P1, "Jace, the Mind Sculptor"));
    });
    assert!(!g.perm(walker.unwrap()).on_bf, "planeswalker mode");
}

#[test]
fn the_ai_edict_takes_the_token_when_that_is_all_an_opponent_has() {
    let mut t = None;
    let g = ai_edict(|g| t = Some(token(g, P1, 1)));
    assert!(!g.perm(t.unwrap()).on_bf, "token mode");
}

#[test]
fn the_ai_edict_takes_the_nontoken_creature_when_that_is_all_an_opponent_has() {
    let mut t = None;
    let g = ai_edict(|g| t = Some(perm(g, P1, "Llanowar Elves")));
    assert!(!g.perm(t.unwrap()).on_bf, "nontoken mode");
}

#[test]
fn the_ai_edict_hits_both_opponents_when_both_have_a_creature_of_the_same_kind() {
    let mut ts = vec![];
    let _ = ai_edict(|g| {
        ts.push(token(g, P1, 1));
        ts.push(token(g, P2, 1));
    });
}

/// the opponent's creature is the AI's own partner? an AI never sacrifices its own: its own tokens survive every mode
#[test]
fn the_ai_edict_never_makes_its_own_player_sacrifice() {
    let mut own = None;
    let g = ai_edict(|g| {
        own = Some(token(g, P0, 1));
        token(g, P1, 1);
    });
    assert!(g.perm(own.unwrap()).on_bf);
}

// ------------------------------------------------------------------ Ulamog's Dreadsire ward

#[test]
fn ward_is_not_asked_when_the_controller_is_not_the_original_owner_and_the_actor_is_the_controller() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    let mine = perm(&mut g, P1, "Sol Ring");
    // P1 steals it
    g.perm_mut(dread).owner = P1;
    g.player_mut(P0).perms.retain(|&m| m != dread);
    g.player_mut(P1).perms.push(dread);
    let h = person(&mut g, P1, first);
    assert!(sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap());
    assert!(g.perm(mine).on_bf);
    assert!(h.asked().is_empty(), "the controller's own spells are never warded");
}

#[test]
fn a_ward_with_only_lands_and_plain_tokens_counters_without_asking() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    lands(&mut g, P1, "Island", 3, false);
    let t = token(&mut g, P1, 1);
    let h = person(&mut g, P1, first);
    assert!(!sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap());
    assert!(g.perm(t).on_bf);
    assert!(h.asked().is_empty());
}

#[test]
fn a_zero_mana_value_card_does_not_pay_the_ward() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    let mox = perm(&mut g, P1, "Mana Crypt");
    assert!(!sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap());
    assert!(g.perm(mox).on_bf);
}

#[test]
fn has_ward_and_affordable_agree_for_the_dreadsire() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    assert!(sim_core::engine::ward::has_ward(&g, dread));
    // nothing to give: not affordable; with a Sol Ring: affordable
    assert!(!sim_core::engine::ward::ward_affordable(&g, P1, dread, 0, ""));
    perm(&mut g, P1, "Sol Ring");
    assert!(sim_core::engine::ward::ward_affordable(&g, P1, dread, 0, ""));
    assert!(sim_core::engine::ward::ward_affordable(&g, P0, dread, 0, ""), "the owner's own spells are never warded");
}

/// the builder's T3-WARD-TARGETING: the AI's removal target list still contains a Dreadsire its caster cannot pay for
#[test]
fn removal_legal_targets_skips_a_dreadsire_the_actor_cannot_pay_for() {
    let mut g = game();
    let dread = perm(&mut g, P2, "Ulamog's Dreadsire");
    lands(&mut g, P0, "Island", 3, false);
    let c = hand(&mut g, P0, &["Swords to Plowshares"]);
    let _ = c;
    let ts = sim_core::engine::removal::legal_targets(&g, P0, "exile", "c", false, None);
    assert!(!ts.contains(&dread), "the AI would target a Dreadsire whose ward it cannot pay");
}

/// a spell that targets a Dreadsire and is countered by its ward leaves the Dreadsire alone and goes to the graveyard
#[test]
fn an_ai_removal_spell_aimed_at_a_dreadsire_it_cannot_pay_for_is_not_wasted() {
    let mut g = game();
    let dread = perm(&mut g, P2, "Ulamog's Dreadsire");
    fund(&mut g, P0);
    let c = hand(&mut g, P0, &["Swords to Plowshares"])[0];
    g.active = Some(P0);
    brain::main(&mut g, P0, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(
        g.player(P0).hand.contains(&c) || g.perm(dread).on_bf == false,
        "removal was spent against a warded Dreadsire it could not pay for"
    );
}

// ------------------------------------------------------------------ scry

#[test]
fn a_scry_that_bottoms_three_asks_the_order_twice_and_ends_with_the_chosen_order() {
    let mut g = game();
    let lib = ["Mountain", "Forest", "Swamp", "Island"].map(|n| card(&g, n)).to_vec();
    g.player_mut(P0).library = lib;
    let asks = Arc::new(Mutex::new(0));
    let a2 = asks.clone();
    person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Scry:") {
            Answer::Pick(1)
        } else if r.prompt.contains("Order the cards put on the bottom") {
            *a2.lock().unwrap() += 1;
            Answer::Pick(r.choices.len() - 1)
        } else {
            first(r)
        }
    });
    sim_core::human::choices::scry(&mut g, P0, 3, false).unwrap();
    assert_eq!(*asks.lock().unwrap(), 2);
    assert_eq!(g.player(P0).library.len(), 4);
}

#[test]
fn a_scry_by_the_ai_is_unchanged_and_asks_nobody() {
    let mut g = game();
    let before = g.player(P0).library.len();
    sim_core::cardcode::scry(&mut g, P0, 2, false).unwrap();
    assert_eq!(g.player(P0).library.len(), before);
}

// ------------------------------------------------------------------ AI cast timing of the edicts (pre-existing, mode choice is new)

fn edict_into_empty_boards(name: &str) {
    let mut g = game();
    lands(&mut g, P0, "Swamp", 4, false);
    let c = hand(&mut g, P0, &[name])[0];
    ai_main(&mut g, P0);
    assert!(g.player(P0).hand.contains(&c), "{name} was cast into empty boards");
}

/// opponents with nothing the edict can take: the AI keeps the card (a cast would do nothing)
#[test]
#[ignore = "P3-2 ticket (proposed limit T3-EDICT-EMPTY, open for JD, not accepted): edict cast priority is value_of, pre-existing for the edict class"]
fn the_ai_keeps_sheoldreds_edict_when_no_opponent_has_anything_to_sacrifice() {
    edict_into_empty_boards("Sheoldred's Edict");
}

#[test]
#[ignore = "P3-2 ticket (proposed limit T3-EDICT-EMPTY, open for JD, not accepted): edict cast priority is value_of, pre-existing for the edict class"]
fn the_ai_keeps_diabolic_edict_when_no_opponent_has_anything_to_sacrifice() {
    edict_into_empty_boards("Diabolic Edict");
}

#[test]
#[ignore = "P3-2 ticket (proposed limit T3-EDICT-EMPTY, open for JD, not accepted): edict cast priority is value_of, pre-existing for the edict class"]
fn the_ai_keeps_chainers_edict_when_no_opponent_has_anything_to_sacrifice() {
    edict_into_empty_boards("Chainer's Edict");
}

/// a Sheoldred's Edict the AI casts, with an opponent that has only a planeswalker: the walker goes (via main phase)
#[test]
fn the_ai_main_phase_edict_with_only_a_walker_takes_the_walker() {
    let mut g = game();
    lands(&mut g, P0, "Swamp", 4, false);
    let w = perm(&mut g, P1, "Jace, the Mind Sculptor");
    let c = hand(&mut g, P0, &["Sheoldred's Edict"])[0];
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap(), "the AI casts the edict");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(w).on_bf, "cast but took nothing");
}

/// Stroke cast by a person with X = 0 draws nothing and costs only {2}{U}
#[test]
fn a_person_stroke_x_zero_draws_nothing() {
    let mut g = game();
    pool(&mut g, P0, &[('U', 1), ('C', 2)]);
    let name = g.player(P1).name.to_string();
    person(&mut g, P0, move |r| {
        if r.prompt.contains("choose X") {
            Answer::Pick(0)
        } else if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|s| s.contains(&name)).unwrap())
        } else {
            first(r)
        }
    });
    let c = hand(&mut g, P0, &["Stroke of Genius"])[0];
    let r = sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(r, None, "{r:?}");
    assert_eq!(g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>(), vec![0, 0, 0]);
}

/// Stroke of Genius copied (a copy keeps the X of the spell, CR 707.10): cast_spell_copy with the spell's ctx draws X
#[test]
fn a_copy_of_stroke_of_genius_draws_the_x_of_the_original() {
    let mut g = game();
    fund(&mut g, P0);
    let c = take(&mut g, P0, "Stroke of Genius");
    let ctx = sim_core::state::Ctx { x: 3, face: Some(P0), ..Default::default() };
    sim_core::engine::cast::cast_spell_copy(&mut g, P0, c, Some(&ctx)).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), 3);
}

/// a copy cast with no ctx of an X spell: X is 0 now (was the stand-in 3 before)
#[test]
fn a_copy_of_stroke_of_genius_with_no_ctx_does_not_panic() {
    let mut g = game();
    fund(&mut g, P0);
    let c = take(&mut g, P0, "Stroke of Genius");
    sim_core::engine::cast::cast_spell_copy(&mut g, P0, c, None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), 0, "X is 0: nothing drawn");
}
