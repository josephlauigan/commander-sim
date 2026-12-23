//! Second independent attack on the counterspell repairs (after adv_fix_counters.rs). Ignored tests expose open defects:
//! each was run unignored and fails.
mod play_common;
use play_common::*;
use sim_core::engine::turn::continue_turn;
use sim_core::engine::{cast, removal, stack, zones};
use sim_core::human::{abilities, human, modes, redirect};
use sim_core::ids::CardId;
use sim_core::impls::t6_counters;
use sim_core::state::{Ctx, StackKind, Step};

fn game() -> Game {
    table(&["tymna_esior", "seph"])
}
fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> (u32, CardId) {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 10.0);
    let id = it.id;
    g.stack.push(it);
    (id, c)
}
/// an ability of p's permanent `src` on the stack
fn push_ability(g: &mut Game, p: PlayerId, src: PermId, ctx: Ctx) -> u32 {
    let c = g.perm(src).cd.unwrap();
    let mut it = stack::spell_item(g, p, c, Ctx { source: Some(src), ..ctx }, 10.0);
    it.kind = StackKind::Ability;
    it.zone = "ability";
    it.generic = false;
    let id = it.id;
    g.stack.push(it);
    id
}
fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}
fn aimed(t: PermId) -> Ctx {
    Ctx { target: Some(t), ..Ctx::default() }
}
fn passes(mut a: Vec<F>) -> Vec<F> {
    a.extend((0..40).map(|_| pass()));
    a
}
fn cast_nth(i: usize) -> F {
    act(json!({"do": "cast", "card": i}))
}
/// how many of card c there are in every zone of every player
fn copies_of(g: &Game, c: CardId) -> usize {
    let n = |v: &[CardId]| v.iter().filter(|&&x| x == c).count();
    g.players
        .iter()
        .map(|p| {
            let bf = p.perms.iter().filter(|&&m| g.perm(m).cd == Some(c)).count();
            let exile = p.exile.iter().filter(|&&x| x == c).count();
            n(&p.hand) + n(&p.gy) + n(&p.library) + exile + bf
        })
        .sum()
}
fn spells_before(g: &mut Game, p: PlayerId, n: usize) {
    let c = card(g, "Ponder");
    g.player_mut(p).turn_casts = Some((g.turn_stamp(), vec![c; n]));
}

// ================================================================== resolution: the recheck of the target
#[test]
#[ignore = "adv: Not of This World fails its own target recheck, open"]
fn a_persons_not_of_this_world_still_counters() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Grave Titan");
    hand(&mut g, P0, &["Not of This World"]);
    pool(&mut g, P0, &[('C', 7)]);
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", aimed(mine));
    seat(&mut g, P0, passes(vec![cast_nth(0)]));
    human::stack_priority(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty(), "it was cast");
    assert!(countered(&g, id), "counter target spell that targets a permanent you control");
}

#[test]
#[ignore = "adv: Venser cast as a counter fails the target recheck, open"]
fn an_ai_venser_cast_in_response_returns_the_spell() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Venser, Shaper Savant"])[0];
    lands(&mut g, P0, "Island", 4, false);
    let (id, tutor) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert_eq!(stack::pick_counter(&g, P0, tutor), Some(c), "the AI uses Venser as a counterspell");
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(has_perm(&g, P0, "Venser, Shaper Savant"));
    assert!(countered(&g, id), "Venser's enters ability returns the spell it was cast for");
}

#[test]
fn a_changed_controller_makes_coatls_target_illegal() {
    let mut g = game();
    let c = take(&mut g, P0, "Hope-Ender Coatl");
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.stack[0].controller = P0;
    stack::resolve_counter(&mut g, P0, c, id).unwrap();
    assert!(!countered(&g, id));
}

#[test]
fn an_uncounterable_target_keeps_every_rider() {
    let mut g = game();
    let (id, _) = push(&mut g, P1, "Dovin's Veto", Ctx::default());
    for name in ["Mana Drain", "Arcane Denial", "Absorb", "Undermine", "An Offer You Can't Refuse", "Swan Song"] {
        let c = take(&mut g, P0, name);
        stack::resolve_counter(&mut g, P0, c, id).unwrap();
        assert!(!countered(&g, id), "{name}");
    }
    assert_eq!(g.player(P0).drain_mana, 2);
    assert_eq!((g.player(P0).life, g.player(P1).life), (43, 37));
    assert!(g.player(P1).may_draws == 2 && g.player(P0).delayed_draws == 1);
    assert_eq!(g.player(P1).treasures, 2);
    assert_eq!(g.player(P1).perms.len(), 1, "a Bird");
}

#[test]
fn an_ai_holds_its_counters_for_an_uncounterable_spell() {
    for name in ["Counterspell", "Mystic Snake", "Ertai Resurrected", "Hope-Ender Coatl", "Dismiss"] {
        let mut g = game();
        g.active = Some(P1);
        let c = hand(&mut g, P0, &[name])[0];
        for l in ["Tropical Island", "Underground Sea"] {
            lands(&mut g, P0, l, 4, false);
        }
        push(&mut g, P1, "Dovin's Veto", Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        for _ in 0..32 {
            g.stack.last_mut().unwrap().passed.clear();
            stack::ai_respond(&mut g, P0).unwrap();
        }
        assert!(g.player(P0).hand.contains(&c), "{name}");
    }
}

// ================================================================== creature counterspells
#[test]
#[ignore = "adv: Coatl's trigger picks a new target as it resolves, open"]
fn coatls_trigger_does_not_move_to_another_spell_when_its_target_is_gone() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Hope-Ender Coatl"])[0];
    lands(&mut g, P0, "Island", 3, false);
    let (other, _) = push(&mut g, P1, "Rhystic Study", Ctx::default());
    let (tutor, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    // in response to the trigger P1 counters their own Tutor, its target
    seat(&mut g, P1, passes(vec![cast_nth(0), by_text("Demonic Tutor")]));
    assert!(stack::cast_counter_spell(&mut g, P0, c, tutor).unwrap());
    assert!(countered(&g, tutor), "P1's own Counterspell did it");
    assert!(!countered(&g, other), "the trigger's only target is gone: it does nothing (CR 603.3d, 608.2b)");
}

#[test]
#[ignore = "adv: a creature counter skips spells of its own card, open"]
fn a_creature_counter_cast_at_an_opponents_spell_of_its_own_card_counters_it() {
    for name in ["Mystic Snake", "Spellstutter Sprite", "Hope-Ender Coatl"] {
        let mut g = game();
        g.active = Some(P1);
        let c = hand(&mut g, P0, &[name])[0];
        lands(&mut g, P0, "Tropical Island", 4, false);
        perm(&mut g, P0, "Siren Stormtamer");
        let (id, _) = push(&mut g, P1, name, Ctx::default());
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap(), "{name}");
        assert!(countered(&g, id), "another player's {name} is a spell like any other");
    }
}

#[test]
#[ignore = "adv: Ertai is never offered another Ertai spell, open"]
fn a_persons_ertai_is_offered_an_opponents_ertai_spell() {
    let mut g = game();
    push(&mut g, P1, "Ertai Resurrected", Ctx::default());
    let h = seat(&mut g, P0, passes(vec![pick(0)]));
    perm(&mut g, P0, "Ertai Resurrected");
    let all: Vec<String> = h.asked().iter().flat_map(|r| r.choices.clone()).collect();
    assert!(all.iter().any(|x| x.contains("counter") && x.contains("Ertai")), "{all:?}");
}

#[test]
fn a_hushed_creature_counter_counters_nothing() {
    for name in ["Mystic Snake", "Spellstutter Sprite", "Ertai Resurrected"] {
        let mut g = game();
        perm(&mut g, P1, "Hushbringer");
        let (id, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        perm(&mut g, P0, name);
        assert!(!countered(&g, id), "{name}");
    }
}

#[test]
fn panharmonicon_makes_a_snake_counter_two_spells() {
    let mut g = game();
    perm(&mut g, P0, "Panharmonicon");
    let (a, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
    let (b, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    perm(&mut g, P0, "Mystic Snake");
    assert!(countered(&g, a) && countered(&g, b));
}

#[test]
#[ignore = "adv: Ertai's second trigger draws again, no mode, open"]
fn panharmonicon_gives_ertai_a_second_choice_not_a_second_draw() {
    let mut g = game();
    perm(&mut g, P0, "Panharmonicon");
    let titan = perm(&mut g, P1, "Grave Titan");
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
    perm(&mut g, P0, "Ertai Resurrected");
    assert!(countered(&g, id));
    assert!(!g.perm(titan).on_bf, "the second ability chooses its own mode: destroy the Titan");
}

#[test]
fn a_blinked_snake_counters_again() {
    let mut g = game();
    let m = perm(&mut g, P0, "Mystic Snake");
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    sim_core::human::cards::blink(&mut g, P0, m).unwrap();
    assert!(countered(&g, id));
}

#[test]
fn a_creature_counter_with_no_target_enters_quietly() {
    for name in ["Mystic Snake", "Spellstutter Sprite", "Hope-Ender Coatl"] {
        let mut g = game();
        g.active = Some(P0);
        let c = hand(&mut g, P0, &[name])[0];
        assert!(cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap(), "{name}");
        assert!(has_perm(&g, P0, name));
        assert!(g.stack.is_empty() && g.trig_queue.is_empty() && g.aim_intent.is_none());
    }
}

#[test]
fn a_token_copy_of_a_snake_counters() {
    let mut g = game();
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let c = card(&g, "Mystic Snake");
    sim_core::engine::zones::enter_token_copy(&mut g, P0, c).unwrap();
    assert!(countered(&g, id));
}

// ================================================================== redirects through the real cast
#[test]
#[ignore = "adv: cast_card drops a changed graveyard target, open"]
fn a_misdirected_reanimation_returns_the_new_creature() {
    let mut g = game();
    g.active = Some(P1);
    let a = take(&mut g, P1, "Grave Titan");
    let b = take(&mut g, P1, "Sun Titan");
    g.player_mut(P1).gy.extend([a, b]);
    hand(&mut g, P0, &["Misdirection"]);
    pool(&mut g, P0, &[('U', 5)]);
    seat(&mut g, P0, passes(vec![cast_nth(0), by_text("Sun Titan")]));
    let c = hand(&mut g, P1, &["Reanimate"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { rean_target: Some(a), rean_src: Some(P1), ..Ctx::default() }).unwrap();
    assert!(!g.player(P0).hand.iter().any(|&x| &*g.db.get(x).name == "Misdirection"), "Misdirection was cast");
    assert!(has_perm(&g, P1, "Sun Titan"), "the new target returns");
    assert!(!has_perm(&g, P1, "Grave Titan"), "the old target stays");
}

#[test]
#[ignore = "adv: Amazing Acrobatics taps its old target, open"]
fn a_misdirected_acrobatics_taps_the_new_creature() {
    let mut g = game();
    g.active = Some(P1);
    let mine = perm(&mut g, P0, "Sun Titan");
    let theirs = perm(&mut g, P1, "Grave Titan");
    hand(&mut g, P0, &["Misdirection"]);
    pool(&mut g, P0, &[('U', 5)]);
    let c = hand(&mut g, P1, &["Amazing Acrobatics"])[0];
    pool(&mut g, P1, &[('U', 3)]);
    let h = seat(&mut g, P1, passes(vec![by_text("Sun Titan"), cancel()]));
    let h0 = seat(&mut g, P0, passes(vec![cast_nth(0), by_text("Grave Titan")]));
    let r = modes::play(&mut g, P1, c);
    assert!(r.is_ok(), "{:?} {:?}", h.asked(), h0.asked());
    assert_eq!(pool_total(&g, P0), 0, "Misdirection was cast");
    assert!(g.perm(theirs).tapped && !g.perm(mine).tapped, "it taps what it targets as it resolves");
}

#[test]
#[ignore = "adv: a resolved Misdirection is told as invalid, open"]
fn a_misdirection_that_resolves_is_not_reported_as_invalid() {
    let mut g = game();
    let target = perm(&mut g, P0, "Sun Titan");
    hand(&mut g, P0, &["Misdirection"]);
    pool(&mut g, P0, &[('U', 5)]);
    push(&mut g, P1, "Swords to Plowshares", aimed(target));
    let h = seat(&mut g, P0, passes(vec![cast_nth(0)]));
    human::stack_priority(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty());
    assert!(h.told_kind("invalid").is_empty(), "{:?}", h.told_kind("invalid"));
}

#[test]
#[ignore = "adv: a taken Teferi's Protection adds a card, open"]
fn a_taken_teferis_protection_moves_one_card() {
    let mut g = game();
    g.active = Some(P0);
    let tp = hand(&mut g, P1, &["Teferi's Protection"])[0];
    lands(&mut g, P1, "Plains", 3, false);
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    seat(&mut g, P0, passes(vec![cast_nth(0)]));
    let before = copies_of(&g, tp);
    assert!(!zones::cast_teferis_protection(&mut g, P1, 9.0).unwrap());
    assert!(g.player(P0).life_locked && !g.player(P1).life_locked, "its new controller is protected");
    assert_eq!(copies_of(&g, tp), before, "no second card appears");
    assert!(!g.player(P0).exile.iter().any(|&x| x == tp), "it goes to its owner's exile");
}

#[test]
fn a_taken_spell_resolves_once_for_its_new_controller() {
    // through `cast_card`: an instant, a sorcery, an artifact, an enchantment, a planeswalker
    for name in ["Brainstorm", "Demonic Tutor", "Sol Ring", "Rhystic Study", "Jace, the Mind Sculptor"] {
        let mut g = game();
        g.active = Some(P1);
        hand(&mut g, P0, &["Commandeer"]);
        pool(&mut g, P0, &[('U', 7)]);
        let c = hand(&mut g, P1, &[name])[0];
        let mut first = true;
        let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" && first {
                first = false;
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
        }));
        g.humans.add(P0, h.clone());
        let before = copies_of(&g, c);
        let hands = (g.player(P0).hand.len(), g.player(P1).hand.len());
        cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
        assert_eq!(copies_of(&g, c), before, "{name}: {:?}", h.told());
        assert_eq!(g.player(P1).hand.len(), hands.1 - 1, "{name}: nothing for its caster");
        let perm_ = g.db.get(c).perm;
        assert_eq!(has_perm(&g, P0, name), perm_, "{name}");
        assert_eq!(g.player(P1).gy.contains(&c), !perm_, "{name}: its owner's graveyard");
        assert!(!g.player(P0).gy.contains(&c));
        let drawn = match name {
            "Brainstorm" => 1, // three cards, two put back
            "Demonic Tutor" => 1,
            _ => 0,
        };
        assert_eq!(g.player(P0).hand.len(), hands.0 - 1 + drawn, "{name}");
    }
}

#[test]
#[ignore = "adv: a taken Phantom Interference's Spirit goes to its caster, open"]
fn a_taken_counterspells_spirit_goes_to_its_new_controller() {
    let mut g = game();
    g.active = Some(P0);
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    let c = hand(&mut g, P1, &["Phantom Interference"])[0];
    lands(&mut g, P1, "Island", 6, false);
    let (id, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default());
    let mut first = true;
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" && first {
            first = false;
            return Answer::Action(json!({"do": "cast", "card": 0}));
        }
        let i = r.choices.iter().position(|x| x.contains("Phantom")).unwrap_or(0);
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(i) }
    }));
    g.humans.add(P0, h.clone());
    assert!(stack::cast_counter_spell(&mut g, P1, c, id).unwrap());
    assert_eq!(pool_total(&g, P0), 0, "Commandeer was cast");
    assert_eq!((g.player(P0).perms.len(), g.player(P1).perms.len()), (1, 0), "the Spirit is its controller's");
}

#[test]
#[ignore = "adv: a fizzled Phantom Interference makes a Spirit, open"]
fn a_fizzled_phantom_interference_makes_no_spirit() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Phantom Interference"])[0];
    lands(&mut g, P0, "Island", 6, false);
    let (tutor, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    seat(&mut g, P1, passes(vec![cast_nth(0), by_text("Demonic Tutor")]));
    assert!(stack::cast_counter_spell(&mut g, P0, c, tutor).unwrap());
    assert!(countered(&g, tutor));
    assert!(g.player(P0).perms.is_empty(), "its only target is gone: the whole spell does nothing (CR 608.2b)");
}

// ================================================================== costs
#[test]
#[ignore = "adv: Louisoix sacrifices its mana source, then can't pay, open"]
fn an_ai_louisoix_does_not_sacrifice_the_mana_it_needs() {
    let mut g = game();
    let selvala = perm(&mut g, P0, "Selvala, Heart of the Wilds");
    let c = hand(&mut g, P0, &["Louisoix's Sacrifice"])[0];
    let (id, spell) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.stack[0].imp = 30.0;
    let picked = stack::pick_counter(&g, P0, spell) == Some(c);
    let cast = stack::cast_counter_spell(&mut g, P0, c, id).unwrap();
    assert!(
        cast || g.perm(selvala).on_bf,
        "the creature was sacrificed, the {{U}} it made is gone and the spell was not cast (picked: {picked})"
    );
}

#[test]
fn opposition_agent_misstep_is_not_charged_twice() {
    let mut g = table(&["seph", "tymna_esior"]);
    let c = hand(&mut g, P0, &["Mental Misstep"])[0];
    let (_, s) = push(&mut g, P1, "Brainstorm", Ctx::default());
    assert_eq!(stack::counter_cost(&g, c, Some(s), Some(P0)), (0, "U".into()));
    g.player_mut(P0).agent_ids.push(c);
    let (gn, pips) = stack::counter_cost(&g, c, Some(s), Some(P0));
    assert_eq!(gn as usize + pips.len(), 1, "one mana of any type, not {gn} and {pips:?}");
}

#[test]
fn hand_counter_prices_follow_taxes_and_floors() {
    let mut g = game();
    g.active = Some(P1);
    let cs =
        hand(&mut g, P0, &["Counterspell", "Mental Misstep", "Wizard's Retort", "Pact of Negation", "Mystic Snake"]);
    let (_, s) = push(&mut g, P1, "Brainstorm", Ctx::default());
    let cost = |g: &Game, i: usize| stack::counter_cost(g, cs[i], Some(s), Some(P0));
    assert_eq!(cost(&g, 0), (0, "UU".into()));
    let thalia = perm(&mut g, P1, "Thalia, Guardian of Thraben");
    assert_eq!(cost(&g, 0), (1, "UU".into()));
    assert_eq!(cost(&g, 1), (1, "U".into()));
    assert_eq!(cost(&g, 3), (1, "".into()));
    assert_eq!(cost(&g, 4).0, 1, "a creature spell is not taxed");
    perm(&mut g, P0, "Snapcaster Mage");
    assert_eq!(cost(&g, 2), (1, "UU".into()), "{{1}} less for a Wizard, {{1}} more for Thalia");
    zones::die(&mut g, thalia, "destroy").unwrap();
    perm(&mut g, P1, "Trinisphere");
    assert_eq!(cost(&g, 0), (1, "UU".into()));
    assert_eq!(cost(&g, 1), (2, "U".into()));
    assert_eq!(cost(&g, 3), (3, "".into()));
    perm(&mut g, P1, "Defense Grid");
    assert_eq!(cost(&g, 0), (3, "UU".into()));
}

#[test]
#[ignore = "adv: Trinisphere charges a life-paid Misstep 3, not 2, open"]
fn a_persons_misstep_under_trinisphere_costs_two_and_two_life() {
    let mut g = game();
    g.active = Some(P1);
    perm(&mut g, P1, "Trinisphere");
    let c = hand(&mut g, P0, &["Mental Misstep"])[0];
    pool(&mut g, P0, &[('C', 2)]);
    let (id, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
    seat(&mut g, P0, vec![]);
    let why = human::cast_counterspell(&mut g, P0, c).unwrap();
    assert!(countered(&g, id), "{{2}}{{U/P}}: two mana and 2 life: {why:?}");
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (38, 0));
}

#[test]
fn a_persons_misstep_is_paid_as_offered() {
    for (blue, life, pick_, want) in [(1, 40, 0, (40, 0)), (1, 40, 1, (38, 1)), (0, 40, 0, (38, 0))] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Mental Misstep"])[0];
        pool(&mut g, P0, &[('U', blue)]);
        g.player_mut(P0).life = life;
        let (id, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
        seat(&mut g, P0, vec![pick(pick_)]);
        assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
        assert!(countered(&g, id));
        assert_eq!((g.player(P0).life, pool_total(&g, P0)), want);
    }
    let mut g = game();
    let c = hand(&mut g, P0, &["Mental Misstep"])[0];
    g.player_mut(P0).life = 1;
    push(&mut g, P1, "Brainstorm", Ctx::default());
    seat(&mut g, P0, vec![]);
    assert!(human::cast_counterspell(&mut g, P0, c).unwrap().is_some(), "no mana and 1 life");
    assert_eq!(g.player(P0).life, 1);
}

#[test]
fn tamiyos_emblem_frees_the_mana_cost_and_keeps_taxes() {
    let mut g = game();
    g.active = Some(P1);
    g.player_mut(P0).emblems.push("tamiyo");
    let cs = hand(&mut g, P0, &["Counterspell", "Louisoix's Sacrifice", "Phantom Interference"]);
    let (_, s) = push(&mut g, P1, "Brainstorm", Ctx::default());
    let cost = |g: &Game, i: usize| stack::counter_cost(g, cs[i], Some(s), Some(P0));
    assert_eq!((cost(&g, 0), cost(&g, 1), cost(&g, 2)), ((0, "".into()), (2, "".into()), (1, "".into())));
    perm(&mut g, P1, "Defense Grid");
    assert_eq!((cost(&g, 0), cost(&g, 1), cost(&g, 2)), ((3, "".into()), (5, "".into()), (4, "".into())));
}

#[test]
#[ignore = "adv: Pact of Negation is not blue, open"]
fn pact_of_negation_is_blue_for_a_pitch() {
    let g = game();
    assert!(stack::blue_card(&g, card(&g, "Pact of Negation")), "its colour indicator is blue");
}

// ================================================================== the choice carried through the cast
#[test]
fn nothing_stays_aimed_after_a_refusal_a_cancel_or_a_nested_cast() {
    let clean = |g: &Game, what: &str| {
        assert!(g.aimed.is_none() && g.aim_x.is_none() && g.aim_intent.is_none() && g.person_modes.is_none(), "{what}");
        assert!(!g.free_counter && g.resolving == 0, "{what}");
    };
    // refused: no mana
    let mut g = game();
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    seat(&mut g, P0, vec![]);
    assert!(human::cast_counterspell(&mut g, P0, c).unwrap().is_some());
    clean(&g, "refused");
    // cancelled at the target, at Shoal's X, at the payment
    for name in ["Counterspell", "Disrupting Shoal", "Force of Will"] {
        let mut g = game();
        let cs = hand(&mut g, P0, &[name, "Brainstorm"]);
        pool(&mut g, P0, &[('U', if name == "Disrupting Shoal" { 2 } else { 5 })]);
        push(&mut g, P1, "Grave Titan", Ctx::default());
        if name == "Counterspell" {
            push(&mut g, P1, "Grave Titan", Ctx::default());
        }
        seat(&mut g, P0, vec![cancel()]);
        assert!(human::cast_counterspell(&mut g, P0, cs[0]).unwrap().is_some(), "{name}");
        clean(&g, name);
        assert_eq!(g.player(P0).hand, cs);
    }
    // a counterspell answered by a counterspell, a creature counter among them
    let mut g = game();
    g.active = Some(P1);
    let snake = hand(&mut g, P0, &["Mystic Snake"])[0];
    lands(&mut g, P0, "Tropical Island", 4, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    hand(&mut g, P1, &["Hope-Ender Coatl"]);
    pool(&mut g, P1, &[('U', 3)]);
    let any = || -> F {
        Box::new(|r| if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) })
    };
    let mut a: Vec<F> = vec![cast_nth(0)];
    a.extend((0..40).map(|_| any()));
    seat(&mut g, P1, a);
    assert!(stack::cast_counter_spell(&mut g, P0, snake, id).unwrap());
    clean(&g, "nested");
    assert!(!countered(&g, id) && !has_perm(&g, P0, "Mystic Snake"), "the Coatl countered the Snake");
    assert!(has_perm(&g, P1, "Hope-Ender Coatl"));
}

#[test]
fn the_chosen_one_of_two_spells_of_one_card_is_countered() {
    for k in [0, 1] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Counterspell"])[0];
        pool(&mut g, P0, &[('U', 2)]);
        let (a, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        let (b, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        seat(&mut g, P0, vec![pick(k)]);
        assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
        assert_eq!((countered(&g, b), countered(&g, a)), (k == 0, k == 1));
    }
}

// ================================================================== Flusterstorm
fn storm(n: usize, answers: Vec<F>) -> (Game, u32, CardId, std::sync::Arc<ScriptHuman>) {
    let mut g = game();
    g.active = Some(P1);
    spells_before(&mut g, P1, n);
    let c = hand(&mut g, P0, &["Flusterstorm"])[0];
    lands(&mut g, P0, "Island", 1, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let h = seat(&mut g, P1, answers);
    (g, id, c, h)
}

#[test]
fn a_person_pays_each_flusterstorm() {
    for (mana, survives) in [(3, true), (2, false)] {
        let f = |r: &Request| if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Yes };
        let (mut g, id, c, _) = storm(2, vec![]);
        let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| match f(r) {
            Answer::Yes if r.kind != "confirm" && !r.choices.is_empty() => Answer::Pick(0),
            x => x,
        }));
        g.humans.add(P1, h.clone());
        pool(&mut g, P1, &[('C', mana)]);
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
        assert_eq!(!countered(&g, id), survives, "{mana} mana: {:?}", h.asked());
        assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1);
    }
}

#[test]
fn a_countered_storm_trigger_leaves_the_original() {
    let (mut g, id, c, _) = storm(3, vec![]);
    hand(&mut g, P1, &["Louisoix's Sacrifice"]);
    pool(&mut g, P1, &[('U', 4)]);
    let mut done = false;
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !done && r.prompt.contains("storm") {
                done = true;
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        let i = r.choices.iter().position(|x| x.contains("ability") || x.contains("storm")).unwrap_or(0);
        Answer::Pick(i)
    }));
    g.humans.add(P1, h.clone());
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    let asked = h.asked();
    let most = asked
        .iter()
        .filter_map(|r| r.data.get("stack").and_then(Value::as_array))
        .map(|s| s.iter().filter(|x| x["name"] == "Flusterstorm" && x["kind"] == "spell").count())
        .max();
    assert_eq!(most, Some(1), "no copies: the trigger was countered");
}

#[test]
fn a_flusterstorm_copy_that_is_bounced_taken_or_countered_moves_no_card() {
    for (name, mana) in [
        ("Bilbo's Gambit", ('W', 2)),
        ("Memory Lapse", ('U', 2)),
        ("Commandeer", ('U', 7)),
        ("Mindbreak Trap", ('U', 4)),
    ] {
        let (mut g, id, c, _) = storm(1, vec![]);
        let held = hand(&mut g, P1, &[name])[0];
        pool(&mut g, P1, &[mana]);
        let before = copies_of(&g, c);
        let mut done = false;
        let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                let n = r.data["stack"].as_array().unwrap();
                let two = n.iter().filter(|x| x["name"] == "Flusterstorm" && x["kind"] == "spell").count() == 2;
                if !done && two {
                    done = true;
                    return Answer::Action(json!({"do": "cast", "card": 0}));
                }
                return Answer::Action(json!({"do": "pass"}));
            }
            if r.choices.last().is_some_and(|x| x == "done") {
                return Answer::Decline;
            }
            Answer::Pick(0)
        }));
        g.humans.add(P1, h.clone());
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
        assert!(!g.player(P1).hand.contains(&held), "{name} was cast: {:?}", h.told());
        assert_eq!(copies_of(&g, c), before, "{name}");
        assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1, "{name}");
        assert!(!g.bounced_spell);
    }
}

#[test]
fn a_person_aims_each_flusterstorm_copy() {
    let mut g = game();
    g.active = Some(P1);
    spells_before(&mut g, P1, 2);
    let c = hand(&mut g, P0, &["Flusterstorm"])[0];
    pool(&mut g, P0, &[('U', 1)]);
    let (a, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let (b, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        let i = r.choices.iter().position(|x| x.contains("Demonic Tutor") && !x.contains("keep"));
        Answer::Pick(if r.prompt.contains("copy 1") { i.unwrap() } else { 0 })
    }));
    g.humans.add(P0, h.clone());
    assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
    assert!(countered(&g, a) && countered(&g, b), "{:?}", h.asked());
}

#[test]
fn flusterstorm_copies_are_copied_for_magecraft() {
    let (mut g, id, c, _) = storm(2, passes(vec![]));
    perm(&mut g, P0, "Archmage Emeritus");
    let n = g.player(P0).hand.len();
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert_eq!(g.player(P0).hand.len(), n - 1 + 3, "one cast and two copies");
}

// ================================================================== a person's stops
fn stop(cards: &[&str], land: &str, n: usize) -> (Game, bool) {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, cards);
    lands(&mut g, P0, land, n, false);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let r = human::can_respond(&g, P0);
    (g, r)
}

#[test]
#[ignore = "adv: no stop for Malice, priced in blue, open"]
fn malice_gets_a_stop_with_black_mana_only() {
    let (mut g, _) = stop(&["Spite // Malice"], "Swamp", 4);
    perm(&mut g, P1, "Sun Titan");
    let c = g.player(P0).hand[0];
    assert!(human::can_respond(&g, P0), "Malice ({{3}}{{B}}) can destroy the Titan");
    // and it can be cast
    pool(&mut g, P0, &[('B', 4)]);
    seat(&mut g, P0, passes(vec![by_text("Malice"), by_text("Sun Titan")]));
    modes::play(&mut g, P0, c).unwrap();
    assert!(!has_perm(&g, P1, "Sun Titan"));
}

#[test]
#[ignore = "adv: no stop for Mystic Confluence without a spell, open"]
fn mystic_confluence_gets_a_stop_without_a_spell_to_counter() {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, &["Mystic Confluence"]);
    lands(&mut g, P0, "Island", 5, false);
    let src = perm(&mut g, P1, "Sun Titan");
    push_ability(&mut g, P1, src, Ctx::default());
    assert!(human::can_respond(&g, P0), "bounce the Titan, or draw three");
}

#[test]
#[ignore = "adv: no stop for a spell free with a commander, open"]
fn an_instant_free_with_a_commander_gets_a_stop() {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, &["Deadly Rollick"]);
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    let src = perm(&mut g, P1, "Sun Titan");
    push_ability(&mut g, P1, src, Ctx::default());
    let c = g.player(P0).hand[0];
    assert!(sim_core::human::legal::spell_alt_label(&g, P0, c).is_some(), "it is free now");
    assert!(human::can_respond(&g, P0));
}

#[test]
#[ignore = "adv: no stop for a Phyrexian instant paid with life, open"]
fn a_phyrexian_instant_gets_a_stop_at_its_life_price() {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, &["Dismember"]);
    lands(&mut g, P0, "Island", 1, false);
    let src = perm(&mut g, P1, "Sun Titan");
    push_ability(&mut g, P1, src, Ctx::default());
    assert!(human::can_respond(&g, P0), "{{1}} and 4 life");
}

#[test]
#[ignore = "adv: false stop for an unpayable Louisoix, open"]
fn no_stop_for_louisoix_without_a_legend_or_two_more_mana() {
    assert!(!stop(&["Louisoix's Sacrifice"], "Island", 1).1);
}

#[test]
fn louisoix_gets_a_stop_when_it_can_be_paid() {
    assert!(stop(&["Louisoix's Sacrifice"], "Island", 3).1);
    let (mut g, _) = stop(&["Louisoix's Sacrifice"], "Island", 1);
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    assert!(human::can_respond(&g, P0));
}

#[test]
#[ignore = "adv: false stop for an unpayable spree, open"]
fn no_stop_for_phantom_interference_with_one_mana() {
    assert!(!stop(&["Phantom Interference"], "Island", 1).1, "a mode must be paid for: {{1}} or {{3}}");
}

#[test]
#[ignore = "adv: false stop for a pitch with an unpayable tax, open"]
fn no_stop_for_a_pitch_whose_tax_cannot_be_paid() {
    let (mut g, before) = stop(&["Force of Will", "Ponder"], "Island", 0);
    assert!(before);
    perm(&mut g, P1, "Defense Grid");
    assert!(!human::can_respond(&g, P0), "Defense Grid's {{3}} can't be paid");
}

#[test]
#[ignore = "adv: Commandeer stops for a spell it can't take, open"]
fn no_stop_for_commandeer_on_a_spell_it_is_not_offered() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Commandeer", "Brainstorm", "Ponder"])[0];
    push(&mut g, P1, "Rhystic Study", Ctx::default());
    g.stack[0].generic = false;
    // the stop and the play must agree: take the enchantment, or don't stop for it
    let stop = human::can_respond(&g, P0);
    seat(&mut g, P0, passes(vec![pick(0), pick(0)]));
    let why = redirect::commandeer(&mut g, P0, c).unwrap();
    assert_eq!(stop, why.is_none(), "{why:?}");
}

#[test]
#[ignore = "adv: false stop for a Stormtamer with no mana, open"]
fn no_stop_for_a_stormtamer_that_cannot_act() {
    let mut g = game();
    g.active = Some(P1);
    let m = perm(&mut g, P0, "Siren Stormtamer");
    push(&mut g, P1, "Swords to Plowshares", aimed(m));
    assert!(!human::can_respond(&g, P0), "no {{U}}");
}

#[test]
fn stops_for_pitch_free_and_modal_cards() {
    assert!(!stop(&["Mental Misstep"], "Island", 0).1, "the Tutor has mana value 2");
    assert!(stop(&["Pact of Negation"], "Island", 0).1);
    assert!(stop(&["Force of Negation", "Ponder"], "Island", 0).1);
    assert!(!stop(&["Force of Negation"], "Island", 0).1);
    assert!(stop(&["Commandeer", "Ponder", "Brainstorm"], "Island", 0).1);
    assert!(!stop(&["Commandeer", "Ponder"], "Island", 0).1);
    assert!(stop(&["Warping Wail"], "Wastes", 2).1);
    assert!(stop(&["Fatehold Charm"], "Tundra", 2).1);
    assert!(stop(&["Mystic Snake"], "Tropical Island", 4).1);
    assert!(!stop(&["Mystic Snake"], "Tropical Island", 3).1);
    assert!(!stop(&["Counterspell"], "Swamp", 2).1);
    assert!(!stop(&["Dispel"], "Island", 1).1, "a sorcery");
    assert!(!stop(&["Muddle the Mixture"], "Island", 1).1);
}

#[test]
fn a_person_is_asked_about_an_uncounterable_card_coded_spell() {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, &["Dismiss"]);
    pool(&mut g, P0, &[('U', 4)]);
    let c = take(&mut g, P1, "Dovin's Veto");
    let h = seat(&mut g, P0, passes(vec![cast_nth(0)]));
    let r = stack::counter_window_by(&mut g, P1, c, 3.0, vec![]).unwrap();
    assert_eq!(r, (true, None), "it resolves all the same");
    assert_eq!(pool_total(&g, P0), 0, "{:?}", h.told());
    assert_eq!(g.player(P0).hand.len(), 1, "Dismiss's card");
}

// ================================================================== Mana Drain
#[test]
fn mana_drain_arrives_in_the_second_main_phase_and_is_gone_after_it() {
    let mut g = game();
    g.active = Some(P0);
    g.player_mut(P0).drain_mana = 3;
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &["Sol Ring"]);
    let mut seen = vec![];
    let log = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let l = log.clone();
    struct W(std::sync::Arc<std::sync::Mutex<Vec<(Step, u32)>>>);
    impl Human for W {
        fn ask(&self, g: &Game, p: PlayerId, r: Request) -> Answer {
            self.0.lock().unwrap().push((g.step, g.player(p).pool.total()));
            if r.choices.is_empty() { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
        }
        fn tell(&self, _: PlayerId, _: sim_core::sym::Sym, _: &str) {}
    }
    g.humans.add(P0, std::sync::Arc::new(W(l)));
    continue_turn(&mut g, P0, Step::Main2).unwrap();
    seen.extend(log.lock().unwrap().iter().copied());
    assert!(seen.contains(&(Step::Main2, 3)), "{seen:?}");
    assert!(seen.iter().all(|x| x.0 == Step::Main2 || x.1 == 0), "{seen:?}");
    assert_eq!((g.player(P0).drain_mana, g.player(P0).pool.total()), (0, 0));
}

#[test]
fn an_ais_mana_drain_mana_does_not_outlive_its_main_phase() {
    let mut g = game();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).drain_mana = 5;
    continue_turn(&mut g, P0, Step::Main2).unwrap();
    assert_eq!(g.player(P0).drain_mana, 0);
    assert_eq!(stack_mana(&g), 0);
}
fn stack_mana(g: &Game) -> u32 {
    sim_core::engine::mana::total_mana(g, P0, false)
}

// ================================================================== Siren Stormtamer and Louisoix's Sacrifice
#[test]
#[ignore = "adv: the AI uses a Stormtamer that lost its abilities, open"]
fn a_blanked_stormtamer_does_nothing_for_the_ai() {
    let mut g = game();
    let tamer = perm(&mut g, P0, "Siren Stormtamer");
    let mine = perm(&mut g, P0, "Consecrated Sphinx");
    lands(&mut g, P0, "Island", 1, false);
    g.perm_mut(tamer).neutered = true;
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", aimed(mine));
    t6_counters::stormtamer_respond(&mut g, P0, id).unwrap();
    assert!(g.perm(tamer).on_bf && !countered(&g, id), "it has lost its abilities (Darksteel Mutation)");
}

#[test]
fn a_locked_or_phased_stormtamer_does_nothing_for_the_ai() {
    for phased in [true, false] {
        let mut g = game();
        let tamer = perm(&mut g, P0, "Siren Stormtamer");
        let mine = perm(&mut g, P0, "Consecrated Sphinx");
        lands(&mut g, P0, "Island", 1, false);
        if phased {
            g.perm_mut(tamer).phased = true;
        } else {
            sim_core::engine::cast::lock_this_turn(&mut g, P0, sim_core::state::LockKind::InstSorcAbilities);
        }
        let (id, _) = push(&mut g, P1, "Swords to Plowshares", aimed(mine));
        assert!(!t6_counters::stormtamer_respond(&mut g, P0, id).unwrap());
        assert!(g.perm(tamer).on_bf && !countered(&g, id));
    }
}

#[test]
fn a_person_louisoix_counters_an_ability() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Louisoix's Sacrifice"])[0];
    pool(&mut g, P0, &[('U', 3)]);
    let src = perm(&mut g, P1, "Sun Titan");
    let id = push_ability(&mut g, P1, src, Ctx::default());
    seat(&mut g, P0, vec![]);
    assert_eq!(modes::play(&mut g, P0, c).unwrap(), None);
    assert!(countered(&g, id));
}

#[test]
fn stormtamer_targets_are_people_and_creatures_only() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    push(&mut g, P1, "Generous Gift", aimed(ring));
    assert!(abilities::stormtamer_targets(&g, P0).is_empty());
}

// ================================================================== removal of one's own permanents
#[test]
#[ignore = "adv: an AI can't remove its own hexproof permanent, open"]
fn an_ai_bounces_and_destroys_its_own_hexproof_permanent() {
    for kind in ["bounce", "destroy"] {
        let mut g = game();
        let m = perm(&mut g, P0, "Invisible Stalker");
        let c = card(&g, "Cryptic Command");
        removal::apply_removal(&mut g, Some(P0), m, kind, Some(c)).unwrap();
        assert!(!g.perm(m).on_bf, "{kind}: hexproof doesn't stop its own controller (CR 702.11b)");
    }
}

#[test]
fn a_persons_removal_of_their_own_permanent_respects_shroud_and_protection() {
    for kw in ["shroud", "pro_U"] {
        let mut g = game();
        let m = perm(&mut g, P0, "Grave Titan");
        g.perm_mut(m).eot_kw.push(kw);
        seat(&mut g, P0, vec![]);
        let c = card(&g, "Cryptic Command");
        assert!(!sim_core::engine::values::may_target(&g, P0, g.db.get(c).colors, m), "{kw}");
        if kw == "shroud" {
            removal::apply_removal(&mut g, Some(P0), m, "bounce", Some(c)).unwrap();
            assert!(g.perm(m).on_bf, "{kw}");
        }
    }
}

// ================================================================== a counterspell that is countered
#[test]
#[ignore = "adv: a countered counterspell always goes to the graveyard, open"]
fn a_lapsed_counterspell_goes_to_the_top_of_its_library() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    lands(&mut g, P0, "Island", 2, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    hand(&mut g, P1, &["Memory Lapse"]);
    pool(&mut g, P1, &[('U', 2)]);
    seat(&mut g, P1, passes(vec![cast_nth(0), by_text("Counterspell")]));
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(!countered(&g, id));
    assert_eq!(g.player(P0).library.last(), Some(&c), "Memory Lapse puts it on top of its owner's library");
    assert!(!g.player(P0).gy.contains(&c));
}

// ================================================================== look-ahead
#[test]
fn the_ais_look_ahead_asks_no_person_and_is_repeatable() {
    let run = || {
        let mut g = game();
        g.active = Some(P1);
        g.step = Step::Main1;
        hand(&mut g, P0, &["Mystic Snake", "Flusterstorm", "Hope-Ender Coatl", "Louisoix's Sacrifice"]);
        lands(&mut g, P0, "Tropical Island", 4, false);
        perm(&mut g, P0, "Kinnan, Bonder Prodigy");
        let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
        }));
        g.humans.add(P1, h.clone());
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        stack::ai_respond(&mut g, P0).unwrap();
        let next = g.rng.random();
        (h.asked().len(), countered(&g, id), next.to_bits(), g.player(P0).hand.clone())
    };
    assert_eq!(run(), run());
}

// ================================================================== flags that outlive the payment
#[test]
#[ignore = "adv: an AI's answer to a person's counterspell is free, open"]
fn an_ai_pays_for_its_answer_to_a_persons_counterspell() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let theirs = hand(&mut g, P1, &["Cancel"])[0];
    let ls = lands(&mut g, P1, "Island", 3, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    seat(&mut g, P0, passes(vec![]));
    assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
    assert!(!countered(&g, id) && !g.player(P1).hand.contains(&theirs), "P1 answered with Cancel");
    assert!(ls.iter().all(|&l| g.perm(l).tapped), "and paid {{1}}{{U}}{{U}} for it");
}

#[test]
#[ignore = "adv: a person's Shoal X leaks into an opponent's Shoal, open"]
fn a_persons_shoal_x_does_not_leak_into_an_opponents_shoal() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Disrupting Shoal"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let theirs = take(&mut g, P1, "Disrupting Shoal");
    g.player_mut(P1).hand.push(theirs);
    lands(&mut g, P1, "Island", 6, false);
    push(&mut g, P1, "Grave Titan", Ctx::default());
    let h = seat(&mut g, P0, passes(vec![pick(0)])); // X = 0
    assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
    // the AI's Shoal at a Shoal with X = 0 (mana value 2) has X = 2
    let xs: Vec<Value> = h
        .asked()
        .iter()
        .filter_map(|r| r.data["stack"].as_array().map(|s| s[0].clone()))
        .filter(|x| x["name"] == "Disrupting Shoal" && x["key"] == json!(&*g.player(P1).key))
        .collect();
    assert!(!xs.is_empty(), "P1 answered with its Shoal: {:?}", h.asked());
    assert_eq!(xs[0]["x"], 2, "{xs:?}");
}

#[test]
#[ignore = "adv: Coatl's trigger waits past the spell it targets, open"]
fn a_coatl_counters_a_spell_cast_while_another_effect_resolves() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Hope-Ender Coatl"])[0];
    lands(&mut g, P0, "Island", 3, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.resolving = 1; // the spell is being cast by a resolving effect (cascade, Etali)
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(countered(&g, id), "the trigger resolves before the spell it is above");
}

// ================================================================== work the repair report leaves open
#[test]
#[ignore = "adv: a counterspell's cast triggers resolve before it is on the stack, open"]
fn a_cast_trigger_of_a_counterspell_waits_above_it() {
    let mut g = game();
    g.active = Some(P1);
    perm(&mut g, P0, "Archmage Emeritus");
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    lands(&mut g, P0, "Island", 2, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let h = seat(&mut g, P1, passes(vec![]));
    h.set_autopass("all");
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    let mut triggers = 0;
    for r in h.asked() {
        let s = r.data["stack"].as_array().unwrap().clone();
        if s[0]["kind"] == "trigger" {
            triggers += 1;
            assert!(
                s.iter().any(|x| x["name"] == "Counterspell"),
                "the spell is on the stack under its trigger: {s:?}"
            );
        }
    }
    assert!(triggers > 0);
}

#[test]
#[ignore = "adv: a taken card-coded spell loses its effect, open"]
fn a_taken_card_coded_instant_does_what_it_says() {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    let c = take(&mut g, P1, "Fatehold Charm"); // (the AI casts it for its draw mode, `alela.rs`)
    let mut first = true;
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if first {
                first = false;
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    let (ok, _) = stack::counter_window_by(&mut g, P1, c, 2.0, vec![]).unwrap();
    assert!(!ok && pool_total(&g, P0) == 0, "taken");
    assert_eq!(g.player(P0).hand.len(), 1, "draw a card: {:?}", h.told());
}

#[test]
#[ignore = "adv: Shoal refuses a pitch of another mana value, open"]
fn a_person_may_pitch_any_blue_card_to_shoal() {
    let mut g = game();
    let cs = hand(&mut g, P0, &["Disrupting Shoal", "Brainstorm"]);
    push(&mut g, P1, "Grave Titan", Ctx::default());
    seat(&mut g, P0, vec![pick(0)]);
    let why = human::cast_counterspell(&mut g, P0, cs[0]).unwrap();
    assert!(g.player(P0).hand.is_empty(), "exile a blue card with mana value X, any X: {why:?}");
}

#[test]
#[ignore = "adv: the look-ahead leaves out Ertai's draw, open"]
fn the_look_ahead_counts_the_card_ertai_gives() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Ertai Resurrected"])[0];
    lands(&mut g, P0, "Underground Sea", 4, false);
    let (_, s) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    // what `ai::search::playout_counter` runs on its copy
    assert!(stack::cast_counter(&mut g, P0, c, Some(s)).unwrap());
    stack::counter_side_effects(&mut g, P0, P1, c).unwrap();
    assert_eq!(g.player(P1).hand.len(), 1, "the spell's controller draws a card");
}
