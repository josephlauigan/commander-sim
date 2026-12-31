//! The second round of counterspell fixes: the AI's choices that changed with them, and cases the review's tests
//! (adv_fix_counters.rs) don't reach.
mod play_common;
use play_common::*;
use sim_core::engine::stack;
use sim_core::human::{human, modes};
use sim_core::ids::CardId;
use sim_core::state::Ctx;

fn game() -> Game {
    table(&["tymna_esior", "seph"])
}
fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx, imp: f64) -> (u32, CardId) {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, imp);
    let id = it.id;
    g.stack.push(it);
    (id, c)
}
fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}
/// q gets priority on the top of the stack, many times over (the AI rolls for some answers)
fn respond_often(g: &mut Game, q: PlayerId) {
    for _ in 0..64 {
        g.stack.last_mut().unwrap().passed.clear();
        stack::ai_respond(g, q).unwrap();
    }
}

// ------------------------------------------------------------------ creature counterspells
#[test]
fn a_mystic_snake_is_cast_in_response_and_counters_as_it_enters() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Mystic Snake"])[0];
    lands(&mut g, P0, "Tropical Island", 4, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 10.0);
    g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
    for _ in 0..64 {
        g.stack.last_mut().unwrap().passed.clear();
        stack::ai_respond(&mut g, P0).unwrap();
        if countered(&g, id) {
            break;
        }
    }
    assert!(countered(&g, id));
    assert!(has_perm(&g, P0, "Mystic Snake"));
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
fn countering_the_creature_spell_stops_a_mystic_snakes_counter() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Mystic Snake"])[0];
    lands(&mut g, P0, "Tropical Island", 4, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 10.0);
    hand(&mut g, P1, &["Counterspell"]);
    lands(&mut g, P1, "Island", 2, false);
    g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(!countered(&g, id), "the Snake never entered");
    assert!(!has_perm(&g, P0, "Mystic Snake"));
    assert!(g.player(P0).gy.contains(&c));
}

#[test]
fn an_ai_mystic_snake_entering_with_only_its_own_spell_must_counter_it() {
    let mut g = game();
    let (id, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default(), 10.0);
    perm(&mut g, P0, "Mystic Snake");
    assert!(countered(&g, id), "\"counter target spell\" is no \"may\"");
}

#[test]
fn an_ai_ertai_does_not_counter_its_own_spell() {
    let mut g = game();
    let (id, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default(), 10.0);
    perm(&mut g, P0, "Ertai Resurrected");
    assert!(!countered(&g, id), "\"choose up to one\"");
}

#[test]
fn a_persons_reanimated_mystic_snake_asks_for_its_target() {
    let mut g = game();
    let (tutor, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 10.0);
    let (other, _) = push(&mut g, P1, "Brainstorm", Ctx::default(), 10.0);
    let mut a = vec![by_text("Demonic Tutor")];
    a.extend((0..10).map(|_| pass()));
    seat(&mut g, P0, a);
    perm(&mut g, P0, "Mystic Snake");
    assert!(countered(&g, tutor));
    assert!(!countered(&g, other));
}

#[test]
fn a_person_counters_the_coatl_spell_and_the_cast_trigger_still_counters() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Hope-Ender Coatl"])[0];
    lands(&mut g, P0, "Island", 3, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 10.0);
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    // P1 declines to pay the trigger's {1}, then counters the creature spell with that mana
    let mut a = vec![pass(), pick(1), act(json!({"do": "cast", "card": 0}))];
    a.extend((0..10).map(|_| pass()));
    let h = seat(&mut g, P1, a);
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(h.asked()[0].prompt.contains("has a trigger"), "the trigger is above the creature spell");
    assert!(countered(&g, id), "the trigger is its own ability: countering the creature doesn't stop it");
    assert!(!has_perm(&g, P0, "Hope-Ender Coatl"), "their Counterspell countered the creature spell");
}

// ------------------------------------------------------------------ Flusterstorm
#[test]
fn an_ai_pays_every_flusterstorm_only_when_it_can_pay_them_all() {
    for (islands, survives) in [(1, false), (2, true)] {
        let mut g = game();
        let tutor = take(&mut g, P1, "Demonic Tutor");
        g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![tutor]));
        let c = hand(&mut g, P0, &["Flusterstorm"])[0];
        lands(&mut g, P0, "Island", 1, false);
        let ls = lands(&mut g, P1, "Island", islands, false);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 10.0);
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
        assert_eq!(!countered(&g, id), survives, "{islands} Islands");
        if !survives {
            assert!(ls.iter().all(|&l| !g.perm(l).tapped), "no {{1}} is wasted on a spell that is countered anyway");
        }
        assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1, "a copy moves no card");
    }
}

#[test]
fn an_ai_keeps_its_counterspell_when_it_can_pay_a_flusterstorm() {
    let mut g = game();
    let (tutor, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default(), 10.0);
    push(&mut g, P1, "Flusterstorm", Ctx { counter: Some(tutor), ..Ctx::default() }, 10.0);
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    lands(&mut g, P0, "Island", 3, false);
    respond_often(&mut g, P0);
    assert!(g.player(P0).hand.contains(&c), "paying {{1}} keeps the card");
}

// ------------------------------------------------------------------ Siren Stormtamer
#[test]
fn an_ai_keeps_its_stormtamer_when_nothing_worth_it_is_threatened() {
    let mut g = game();
    let tamer = perm(&mut g, P0, "Siren Stormtamer");
    perm(&mut g, P0, "Consecrated Sphinx");
    lands(&mut g, P0, "Island", 1, false);
    let theirs = perm(&mut g, P1, "Sun Titan");
    push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(theirs), ..Ctx::default() }, 10.0);
    respond_often(&mut g, P0);
    assert!(g.perm(tamer).on_bf, "nothing of ours is targeted");
    push(&mut g, P1, "Brainstorm", Ctx::default(), 10.0);
    respond_often(&mut g, P0);
    assert!(g.perm(tamer).on_bf, "a spell with no target");
}

#[test]
fn an_ai_stormtamer_answers_an_ability_aimed_at_its_creature() {
    let mut g = game();
    perm(&mut g, P0, "Siren Stormtamer");
    let mine = perm(&mut g, P0, "Consecrated Sphinx");
    lands(&mut g, P0, "Island", 1, false);
    let src = perm(&mut g, P1, "Sun Titan");
    let done = stack::ability_window_ex(
        &mut g,
        P1,
        Some(src),
        "destroy",
        Some(9.0),
        Ctx { target: Some(mine), ..Ctx::default() },
    )
    .unwrap();
    assert!(!done.resolves, "countered by the Stormtamer");
    assert!(!has_perm(&g, P0, "Siren Stormtamer"));
}

// ------------------------------------------------------------------ Louisoix's Sacrifice
#[test]
fn an_ai_louisoix_keeps_a_legend_worth_more_than_the_spell() {
    let mut g = game();
    let kinnan = perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    let c = hand(&mut g, P0, &["Louisoix's Sacrifice"])[0];
    lands(&mut g, P0, "Island", 1, false);
    let (_, s) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 1.0);
    assert_eq!(stack::pick_counter(&g, P0, s), None);
    assert!(g.perm(kinnan).on_bf && g.player(P0).hand.contains(&c));
}

#[test]
fn an_ai_louisoix_pays_with_the_legend_and_counters() {
    let mut g = game();
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    let c = hand(&mut g, P0, &["Louisoix's Sacrifice"])[0];
    lands(&mut g, P0, "Island", 1, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), 20.0);
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(countered(&g, id));
    assert!(!has_perm(&g, P0, "Kinnan, Bonder Prodigy"));
}

// ------------------------------------------------------------------ targets
#[test]
fn a_persons_cryptic_command_bounces_their_own_hexproof_creature() {
    let mut g = game();
    let m = perm(&mut g, P0, "Invisible Stalker");
    let c = hand(&mut g, P0, &["Cryptic Command"])[0];
    pool(&mut g, P0, &[('U', 4)]);
    seat(&mut g, P0, vec![by_text("return target permanent"), by_text("draw"), by_text("Invisible Stalker")]);
    modes::play(&mut g, P0, c).unwrap();
    assert!(!g.perm(m).on_bf);
}

#[test]
fn a_person_counters_their_own_spell_when_they_choose_to() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let (id, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default(), 10.0);
    seat(&mut g, P0, vec![pick(0)]);
    assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
    assert!(countered(&g, id));
}

// ------------------------------------------------------------------ Perplex
#[test]
fn an_ai_spends_perplex_only_on_a_caster_who_has_cards_to_lose() {
    for (cards, spent) in [(0, false), (2, true)] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Perplex"])[0];
        lands(&mut g, P0, "Underground Sea", 3, false);
        for _ in 0..cards {
            hand(&mut g, P1, &["Island"]);
        }
        push(&mut g, P1, "Demonic Tutor", Ctx::default(), 10.0);
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        respond_often(&mut g, P0);
        assert_eq!(!g.player(P0).hand.contains(&c), spent, "{cards} cards in the caster's hand");
    }
}
