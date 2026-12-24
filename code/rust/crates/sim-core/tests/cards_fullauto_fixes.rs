//! T3a (2026-12-11): rules and AI checks for the fixes to the Full-auto source defects T2 found (target player, Raise
//! Dead, Read the Bones, Sheoldred's Edict, Stroke of Genius, Ulamog's Dreadsire's ward). A person's choices are in
//! `practice_fullauto_fixes.rs`.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::cards::Colors;
use sim_core::dsl::{self, DslCtx};
use sim_core::engine::{pool::Kind, stack};
use std::sync::Arc;

fn game() -> Game {
    let mut g = table(&["noctis_retired", "mikaeus", "molecule_man"]);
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

fn ai_cast(g: &mut Game, p: PlayerId, name: &str) {
    let c = hand(g, p, &[name])[0];
    assert!(brain::do_cast(g, p, c, None).unwrap(), "AI casts {name}");
    stack::settle_stack(g).unwrap();
}

fn black() -> Colors {
    Colors::from_letters("B")
}

fn ctx_face(q: Option<PlayerId>) -> DslCtx {
    DslCtx { face: q, ..DslCtx::default() }
}

// ------------------------------------------------------------------ players_from honours the player chosen at cast

#[test]
fn players_from_without_a_chosen_player_is_the_threat_pick() {
    let g = game();
    for w in ["target_player", "target_opponent"] {
        let v = dsl::players_from(&g, P0, Some(w), &ctx_face(None), black());
        assert_eq!(v.len(), 1, "{w}");
        assert_ne!(v[0], P0, "{w}: the AI never aims it at itself");
    }
}

#[test]
fn a_chosen_player_is_the_one_named() {
    let g = game();
    assert_eq!(dsl::players_from(&g, P0, Some("target_player"), &ctx_face(Some(P2)), black()), vec![P2]);
    assert_eq!(dsl::players_from(&g, P0, Some("target_player"), &ctx_face(Some(P0)), black()), vec![P0]);
    assert_eq!(dsl::players_from(&g, P0, Some("target_opponent"), &ctx_face(Some(P1)), black()), vec![P1]);
}

#[test]
fn a_target_opponent_that_is_the_caster_does_nothing() {
    let g = game();
    assert!(dsl::players_from(&g, P0, Some("target_opponent"), &ctx_face(Some(P0)), black()).is_empty());
}

#[test]
fn a_chosen_player_who_lost_or_became_hexproof_is_no_longer_a_target_and_nobody_else_is_picked() {
    let mut g = game();
    g.player_mut(P1).alive = false;
    assert!(dsl::players_from(&g, P0, Some("target_player"), &ctx_face(Some(P1)), black()).is_empty(), "left the game");
    let mut g = game();
    g.player_mut(P2).veil_turn = Some(g.turn_stamp()); // hexproof from blue and black
    assert!(dsl::players_from(&g, P0, Some("target_opponent"), &ctx_face(Some(P2)), black()).is_empty(), "hexproof");
    assert_eq!(
        dsl::players_from(&g, P0, Some("target_opponent"), &ctx_face(Some(P2)), Colors::from_letters("R")),
        vec![P2],
        "hexproof from black only"
    );
    assert_eq!(dsl::players_from(&g, P0, Some("target_player"), &ctx_face(Some(P0)), black()), vec![P0], "you");
}

#[test]
fn an_edict_aimed_at_a_player_who_lost_before_it_resolved_does_nothing_and_still_goes_to_the_graveyard() {
    let mut g = game();
    fund(&mut g, P0);
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    g.player_mut(P1).alive = false;
    let ctx = sim_core::state::Ctx { face: Some(P1), ..Default::default() };
    dsl::resolve_spell(&mut g, P0, c, &ctx).unwrap();
    assert!(g.perm(a).on_bf && g.perm(b).on_bf, "no re-pick of another player");
    // positive control: the same spell aimed at a player still in the game takes that player's creature
    let mut g = game();
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    dsl::resolve_spell(&mut g, P0, c, &sim_core::state::Ctx { face: Some(P1), ..Default::default() }).unwrap();
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf, "control");
}

#[test]
fn an_edict_aimed_at_a_hexproof_opponent_does_nothing() {
    let mut g = game();
    fund(&mut g, P0);
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    g.player_mut(P2).veil_turn = Some(g.turn_stamp());
    let ctx = sim_core::state::Ctx { face: Some(P2), ..Default::default() };
    dsl::resolve_spell(&mut g, P0, c, &ctx).unwrap();
    assert!(g.perm(a).on_bf && g.perm(b).on_bf);
    // positive control: without the hexproof the named player sacrifices
    let mut g = game();
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    dsl::resolve_spell(&mut g, P0, c, &sim_core::state::Ctx { face: Some(P2), ..Default::default() }).unwrap();
    assert!(g.perm(a).on_bf && !g.perm(b).on_bf, "control");
}

#[test]
fn a_named_player_who_gained_protection_from_everything_in_response_is_not_affected() {
    let mut g = game();
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    g.player_mut(P2).ring_prot = true; // Teferi's Protection / The One Ring
    dsl::resolve_spell(&mut g, P0, c, &sim_core::state::Ctx { face: Some(P2), ..Default::default() }).unwrap();
    assert!(g.perm(a).on_bf && g.perm(b).on_bf);
    assert!(dsl::players_from(&g, P0, Some("target_player"), &ctx_face(Some(P2)), black()).is_empty());
    g.player_mut(P2).ring_prot = false;
    assert_eq!(dsl::players_from(&g, P0, Some("target_player"), &ctx_face(Some(P2)), black()), vec![P2], "control");
}

#[test]
fn an_ai_edict_takes_one_creature_from_one_opponent() {
    for name in ["Chainer's Edict", "Diabolic Edict", "Cornered by Black Mages"] {
        let mut g = game();
        fund(&mut g, P0);
        let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
        ai_cast(&mut g, P0, name);
        assert_eq!(usize::from(g.perm(a).on_bf) + usize::from(g.perm(b).on_bf), 1, "{name}");
    }
}

// ------------------------------------------------------------------ Raise Dead, the AI (T2-4)

#[test]
fn the_ai_raise_dead_returns_a_creature_card_of_its_own() {
    let mut g = game();
    fund(&mut g, P0);
    let own = take(&mut g, P0, "Llanowar Elves");
    g.player_mut(P0).gy.push(own);
    let art = take(&mut g, P0, "Sol Ring");
    g.player_mut(P0).gy.push(art);
    let theirs = take(&mut g, P1, "Grave Titan");
    g.player_mut(P1).gy.push(theirs);
    ai_cast(&mut g, P0, "Raise Dead");
    assert_eq!(g.player(P0).hand, vec![own]);
    assert!(g.player(P0).gy.contains(&art) && g.player(P1).gy.contains(&theirs));
}

// ------------------------------------------------------------------ the token filter and the sacrifice-mode value (T2-6)

fn filter(json: serde_json::Value) -> Result<dsl::model::Filter, serde_json::Error> {
    serde_json::from_value(json)
}

#[test]
fn a_token_filter_parses_and_an_unknown_field_is_still_rejected() {
    let f = filter(json!({"type": "creature", "token": true})).unwrap();
    assert_eq!(f.token, Some(true));
    assert!(filter(json!({"type": "creature", "tokens": true})).is_err());
}

#[test]
fn the_token_filter_keeps_tokens_and_matches_no_card() {
    let mut g = game();
    let tok = token(&mut g, P1, 1);
    let real = perm(&mut g, P1, "Llanowar Elves");
    let only_tokens = filter(json!({"type": "creature", "token": true})).unwrap();
    let no_tokens = filter(json!({"type": "creature", "nontoken": true})).unwrap();
    assert!(dsl::matches(&g, P1, tok, Some(&only_tokens), None));
    assert!(!dsl::matches(&g, P1, real, Some(&only_tokens), None));
    assert!(!dsl::matches(&g, P1, tok, Some(&no_tokens), None));
    assert!(dsl::matches(&g, P1, real, Some(&no_tokens), None));
    assert!(!dsl::card_matches_except(&g, card(&g, "Llanowar Elves"), Some(&only_tokens), None), "a card is no token");
}

fn edict_modes(g: &Game) -> Vec<Vec<dsl::model::Effect>> {
    let c = card(g, "Sheoldred's Edict");
    g.db.get(c)
        .abilities
        .iter()
        .find_map(|a| match a {
            dsl::model::Ability::Spell { effects } => effects.first().map(|e| e.modes.clone()),
            _ => None,
        })
        .expect("a modal spell")
}

#[test]
fn a_mode_no_opponent_can_obey_is_worth_nothing_and_more_opponents_are_worth_more() {
    let mut g = game();
    let c = card(&g, "Sheoldred's Edict");
    let modes = edict_modes(&g);
    assert_eq!(modes.len(), 3);
    let value = |g: &Game, i: usize| dsl::mode_value(g, P0, &modes[i], Some(c), &DslCtx::default(), black());
    for i in 0..3 {
        assert_eq!(value(&g, i), 0.0, "mode {i}: nobody has a match");
    }
    token(&mut g, P1, 1);
    assert_eq!(value(&g, 0), 0.0, "a token is no nontoken creature");
    assert!(value(&g, 1) > 0.0, "a creature token");
    assert_eq!(value(&g, 2), 0.0);
    let one = value(&g, 1);
    token(&mut g, P2, 1);
    assert!(value(&g, 1) > one, "two opponents beat one");
    perm(&mut g, P1, "Karn, the Great Creator");
    assert!(value(&g, 2) > 0.0, "a planeswalker");
}

#[test]
fn a_mode_with_another_kind_of_effect_is_valued_as_before_in_every_compiled_modal_card() {
    let g = game();
    let mut seen = 0;
    for i in 0..g.db.len() {
        let c = sim_core::ids::CardId(i as u16);
        for a in g.db.get(c).abilities.iter() {
            let dsl::model::Ability::Spell { effects } = a else { continue };
            for e in effects.iter().filter(|e| e.kind == "modal") {
                for ms in &e.modes {
                    let sac_only = !ms.is_empty()
                        && ms.iter().all(|x| {
                            x.kind == "sacrifice"
                                && matches!(
                                    x.who.as_deref(),
                                    Some("each_opponent" | "target_opponent" | "target_player")
                                )
                                && x.filter.as_ref().is_none_or(|f| f.kind.as_deref() != Some("land"))
                        });
                    if sac_only {
                        continue;
                    }
                    seen += 1;
                    assert_eq!(
                        dsl::mode_value(&g, P0, ms, Some(c), &DslCtx::default(), black()),
                        dsl::value_of(&g, P0, ms, Some(c)),
                        "{}",
                        g.db.get(c).name
                    );
                }
            }
        }
    }
    assert!(seen > 10, "{seen} modes checked");
}

// ------------------------------------------------------------------ Stroke of Genius and the X default (T2-7)

fn stroke_pool(g: &mut Game) {
    g.player_mut(P0).mana.add(Kind::U, 1);
    g.player_mut(P0).mana.add(Kind::C, 5);
}

#[test]
fn the_ai_stroke_of_genius_draws_for_itself_with_all_its_spare_mana() {
    let mut g = game();
    stroke_pool(&mut g);
    ai_cast(&mut g, P0, "Stroke of Genius");
    let hands: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
    assert_eq!(hands, vec![3, 0, 0]);
    assert_eq!(g.player(P0).mana.total(), 0, "X = 3 is paid");
}

#[test]
fn the_ai_stroke_keeps_five_cards_in_its_library() {
    let mut g = game();
    stroke_pool(&mut g);
    let keep = g.player(P0).library.len() - 6;
    g.player_mut(P0).library.drain(..keep);
    ai_cast(&mut g, P0, "Stroke of Genius");
    assert_eq!(g.player(P0).hand.len(), 1, "X is capped at 1: six cards in the library, five stay");
    assert_eq!(g.player(P0).library.len(), 5);
    assert_eq!(g.player(P0).mana.total(), 2, "only X = 1 is paid");
}

#[test]
fn a_stroke_of_genius_cast_with_x_zero_draws_nothing() {
    for face in [None, Some(P1)] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Stroke of Genius"])[0];
        let ctx = sim_core::state::Ctx { x: 0, face, ..Default::default() };
        dsl::resolve_spell(&mut g, P0, c, &ctx).unwrap();
        assert_eq!(g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>(), vec![1, 0, 0], "face {face:?}");
    }
}

#[test]
fn a_spell_with_no_x_in_its_cost_that_reads_x_still_gets_the_stand_in_three() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Lock and Load"])[0];
    dsl::x_fallbacks(); // clear
    dsl::resolve_spell(&mut g, P0, c, &sim_core::state::Ctx::default()).unwrap();
    assert_eq!(dsl::x_fallbacks(), 1);
    assert_eq!(g.player(P0).hand.len(), 1 + 1 + 3, "itself, one card and X = 3 cards");
}

// ------------------------------------------------------------------ Ulamog's Dreadsire's ward (T2-9)

#[test]
fn the_dreadsire_ward_counts_only_permanents_with_a_mana_value_of_one_or_more() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    assert!(sim_core::engine::ward::has_ward(&g, dread));
    let affordable = |g: &Game| sim_core::engine::ward::ward_affordable(g, P1, dread, 0, "");
    // nothing to give: no permanent, a plain token, a land and abstract Treasures are not enough
    assert!(!affordable(&g));
    token(&mut g, P1, 1);
    lands(&mut g, P1, "Wastes", 1, false);
    g.player_mut(P1).treasures = 2;
    assert!(!affordable(&g), "a plain token, a land and Treasures have no mana value of 1 or more");
    // a token copy of a card with mana value 1 or more counts (CR 707.2)
    let copy = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(copy).token = true;
    assert!(affordable(&g));
    // the owner is never blocked
    assert!(sim_core::engine::ward::ward_affordable(&g, P0, dread, 0, ""));
}

#[test]
fn a_dreadsire_that_lost_its_abilities_has_no_ward() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    g.perm_mut(dread).neutered = true;
    assert!(!sim_core::engine::ward::has_ward(&g, dread));
    assert!(sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap(), "no ward to pay");
}

#[test]
fn an_ai_pays_the_dreadsire_ward_with_its_cheapest_permanent_or_the_effect_is_countered() {
    let mut g = game();
    let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
    assert!(!sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap(), "nothing to sacrifice: countered");
    let ring = perm(&mut g, P1, "Sol Ring");
    let walker = perm(&mut g, P1, "Karn, the Great Creator");
    assert!(sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap());
    assert!(g.perm(walker).on_bf, "the planeswalker is worth more");
    assert!(!g.perm(ring).on_bf);
    assert!(sim_core::engine::ward::pay_ward(&mut g, P0, dread).unwrap(), "own spells never pay ward");
}

// ------------------------------------------------------------------ the AI and the compiled {X} spells that read "X" (T3a round 2)

#[test]
fn the_ai_does_not_cast_an_x_draw_spell_it_would_pay_x_zero_for() {
    for name in ["Stroke of Genius", "Braingeyser"] {
        let mut g = game();
        // exactly the spell's own mana, nothing spare
        if name == "Stroke of Genius" {
            g.player_mut(P0).mana.add(Kind::U, 1);
            g.player_mut(P0).mana.add(Kind::C, 2);
        } else {
            g.player_mut(P0).mana.add(Kind::U, 2);
        }
        let c = hand(&mut g, P0, &[name])[0];
        assert!(!brain::do_cast(&mut g, P0, c, None).unwrap(), "{name}: X = 0 is not cast");
        assert!(g.player(P0).hand.contains(&c));
        assert_eq!(g.player(P0).mana.total(), 3 - u32::from(name == "Braingeyser"), "{name}: nothing was paid");
    }
}

#[test]
fn the_ai_braingeyser_draws_for_itself_with_its_spare_mana() {
    let mut g = game();
    g.player_mut(P0).mana.add(Kind::U, 2);
    g.player_mut(P0).mana.add(Kind::C, 4);
    ai_cast(&mut g, P0, "Braingeyser");
    assert_eq!(g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>(), vec![4, 0, 0]);
    assert_eq!(g.player(P0).mana.total(), 0);
}

#[test]
fn the_other_compiled_x_spells_still_get_their_x_grand_crescendo_by_the_ai_and_finale_of_revelation() {
    let mut g = game();
    g.player_mut(P0).mana.add(Kind::G, 3);
    g.player_mut(P0).mana.add(Kind::W, 3);
    g.player_mut(P0).mana.add(Kind::C, 4);
    let before = g.player(P0).perms.len();
    ai_cast(&mut g, P0, "Grand Crescendo");
    assert!(g.player(P0).perms.len() > before, "the AI pays X for Grand Crescendo (all the spare mana)");
    let mut g = game();
    let c = hand(&mut g, P0, &["Finale of Revelation"])[0];
    let n = g.player(P0).hand.len();
    assert!(
        sim_core::engine::cast::cast_card(
            &mut g,
            P0,
            c,
            sim_core::sym::intern("hand"),
            sim_core::state::Ctx { x: 4, ..Default::default() }
        )
        .map(sim_core::engine::cast::CastOutcome::resolved)
        .unwrap()
    );
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), n - 1 + 4, "Finale of Revelation draws the X it was cast with");
}
