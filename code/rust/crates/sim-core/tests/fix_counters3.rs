//! Tests for the third counterspell repair (adv_fix_counters2.rs): further cards of each class of defect.
mod play_common;
use play_common::*;
use serde_json::{Value, json};
use sim_core::engine::{altcost, stack};
use sim_core::human::{human, modes};
use sim_core::ids::CardId;
use sim_core::impls::{mine, t6_counters, tymna_cards};
use sim_core::state::{Ctx, StackKind};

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
fn passes(mut a: Vec<F>) -> Vec<F> {
    a.extend((0..40).map(|_| pass()));
    a
}
fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}

// ================================================================== identity: the stack item, never the card
#[test]
fn an_ais_entering_creature_counters_another_spell_of_its_own_card() {
    for name in ["Ertai Resurrected", "Mystic Snake", "Spellstutter Sprite"] {
        let mut g = game();
        perm(&mut g, P0, "Faerie Mastermind"); // (two Faeries for the Sprite, with itself)
        let (id, _) = push(&mut g, P1, name, Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        perm(&mut g, P0, name);
        assert!(countered(&g, id), "{name}");
    }
}

// ================================================================== a price paid and a chosen X belong to one cast
/// P0's person counters P1's spell with `name`, P1's AI answers with Cancel: true if it paid for it
fn the_answer_is_paid_for(name: &str) -> bool {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &[name])[0];
    pool(&mut g, P0, &[('U', 7)]);
    let bear = perm(&mut g, P0, "Llanowar Elves");
    let theirs = hand(&mut g, P1, &["Cancel"])[0];
    let ls = lands(&mut g, P1, "Island", 3, false);
    push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(bear), ..Ctx::default() });
    seat(&mut g, P0, passes(vec![]));
    let why = match name {
        "Not of This World" => sim_core::human::protect::not_of_this_world(&mut g, P0, c).unwrap(),
        _ => human::cast_counterspell(&mut g, P0, c).unwrap(),
    };
    assert_eq!(why, None, "{name}");
    !g.player(P1).hand.contains(&theirs) && ls.iter().all(|&l| g.perm(l).tapped)
}

#[test]
fn an_ai_answering_a_persons_paid_counter_pays() {
    for name in ["Not of This World", "Mana Drain", "Force of Will"] {
        assert!(the_answer_is_paid_for(name), "{name}");
    }
}

// ================================================================== cast triggers wait above their spell
#[test]
fn a_cards_cast_trigger_resolves_over_the_counterspell_that_caused_it() {
    for watcher in ["Talrand, Sky Summoner", "Young Pyromancer", "Third Path Iconoclast"] {
        let mut g = game();
        g.active = Some(P1);
        perm(&mut g, P0, watcher);
        let c = hand(&mut g, P0, &["Counterspell"])[0];
        lands(&mut g, P0, "Island", 2, false);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        let h = seat(&mut g, P1, passes(vec![]));
        h.set_autopass("all");
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
        let stacks: Vec<Vec<Value>> = h.asked().iter().filter_map(|r| r.data["stack"].as_array().cloned()).collect();
        let triggers: Vec<&Vec<Value>> = stacks.iter().filter(|s| s[0]["kind"] == "trigger").collect();
        assert!(!triggers.is_empty(), "{watcher}: {stacks:?}");
        assert!(triggers.iter().all(|s| s.iter().any(|x| x["name"] == "Counterspell")), "{watcher}: {triggers:?}");
    }
}

// ================================================================== a changed spell carries its new targets
#[test]
fn a_swatted_tap_spell_taps_the_new_creature() {
    let mut g = game();
    g.active = Some(P1);
    let mine = perm(&mut g, P0, "Sun Titan");
    let theirs = perm(&mut g, P1, "Grave Titan");
    hand(&mut g, P0, &["Deflecting Swat"]);
    pool(&mut g, P0, &[('R', 3)]);
    let c = hand(&mut g, P1, &["Amazing Acrobatics"])[0];
    pool(&mut g, P1, &[('U', 3)]);
    seat(&mut g, P1, passes(vec![by_text("Sun Titan"), cancel()]));
    let h = seat(&mut g, P0, passes(vec![act(json!({"do": "cast", "card": 0})), by_text("Grave Titan")]));
    modes::play(&mut g, P1, c).unwrap();
    assert!(g.perm(theirs).tapped && !g.perm(mine).tapped, "{:?}", h.asked());
}

// ================================================================== a card-coded spell taken from its caster
/// P1's AI casts through `cast`; P0, a person with Commandeer, takes it, and where offered a choice that names `pick`,
/// takes that
fn commandeered<T>(g: &mut Game, pick: &'static str, cast: impl FnOnce(&mut Game) -> T) -> T {
    g.active = Some(P1);
    hand(g, P0, &["Commandeer"]);
    pool(g, P0, &[('U', 7)]);
    let mut first = true;
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let act = if std::mem::take(&mut first) { json!({"do": "cast", "card": 0}) } else { json!({"do": "pass"}) };
            return Answer::Action(act);
        }
        Answer::Pick(r.choices.iter().position(|x| x.contains(pick)).unwrap_or(0))
    });
    g.humans.add(P0, std::sync::Arc::new(h));
    let out = cast(g);
    assert_eq!(pool_total(g, P0), 0, "Commandeer was cast");
    out
}

#[test]
fn a_taken_ephemerate_blinks_the_new_controllers_creature() {
    let mut g = game();
    let theirs = perm(&mut g, P1, "Grave Titan");
    let mine_ = perm(&mut g, P0, "Llanowar Elves");
    let c = hand(&mut g, P1, &["Ephemerate"])[0];
    lands(&mut g, P1, "Plains", 1, false);
    let away = commandeered(&mut g, "Llanowar", |g| mine::ephemerate_cast(g, P1, theirs, "protection").unwrap());
    assert!(!away, "its caster's creature stayed");
    assert!(g.player(P1).perms.contains(&theirs));
    assert!(!g.player(P0).perms.contains(&mine_) && has_perm(&g, P0, "Llanowar Elves"), "theirs was blinked");
    assert!(g.player(P1).rebound.is_empty() && g.player(P1).gy.contains(&c), "no rebound; its owner's graveyard");
}

#[test]
fn a_taken_copy_of_ancestral_recall_keeps_its_chosen_player() {
    let mut g = game();
    let before = (g.player(P0).hand.len(), g.player(P1).hand.len());
    commandeered(&mut g, "Ancestral", |g| {
        mine::cast_copy(g, P1, Some(1), Some("Ancestral Recall"), true, 9.0).unwrap()
    });
    assert_eq!(g.player(P0).hand.len(), before.0 + 3, "its new controller draws");
    assert_eq!(g.player(P1).hand.len(), before.1);
}

#[test]
fn a_taken_dark_endurance_protects_the_new_controllers_creature() {
    let mut g = game();
    let theirs = perm(&mut g, P1, "Grave Titan");
    let mine_ = perm(&mut g, P0, "Llanowar Elves");
    let c = hand(&mut g, P1, &["Dark Endurance"])[0];
    lands(&mut g, P1, "Swamp", 2, false);
    let saved = commandeered(&mut g, "Llanowar", |g| tymna_cards::cast_endurance(g, P1, c, theirs).unwrap());
    assert!(!saved);
    assert_eq!((g.perm(theirs).eot_pt.0, g.perm(mine_).eot_pt.0), (0, 2));
}

#[test]
fn a_taken_removal_spell_may_be_aimed_at_the_casters_creature() {
    let mut g = game();
    let theirs = perm(&mut g, P1, "Grave Titan");
    let mine_ = perm(&mut g, P0, "Llanowar Elves");
    hand(&mut g, P1, &["Dark Endurance"]);
    let c = g.player(P1).hand[0];
    lands(&mut g, P1, "Swamp", 2, false);
    // kept: "target creature" is legal for anyone, so the old target stands unless its new controller changes it
    let saved = commandeered(&mut g, "keep", |g| tymna_cards::cast_endurance(g, P1, c, theirs).unwrap());
    assert!(!saved, "not the caster's spell any more");
    assert_eq!((g.perm(theirs).eot_pt.0, g.perm(mine_).eot_pt.0), (2, 0));
}

// ================================================================== a stop: each way at its own price
/// would P0, with `cards` and `n` untapped copies of `land`, be given priority over P1's ability
fn stop(cards: &[&str], land: &str, n: usize, with: impl FnOnce(&mut Game)) -> bool {
    let mut g = game();
    g.active = Some(P1);
    hand(&mut g, P0, cards);
    lands(&mut g, P0, land, n, false);
    let src = perm(&mut g, P1, "Sun Titan");
    push_ability(&mut g, src);
    with(&mut g);
    human::can_respond(&g, P0)
}

fn push_ability(g: &mut Game, src: PermId) {
    let c = g.perm(src).cd.unwrap();
    let mut it = stack::spell_item(g, P1, c, Ctx { source: Some(src), ..Ctx::default() }, 10.0);
    (it.kind, it.zone, it.generic) = (StackKind::Ability, "ability", false);
    it.ctx.copy_worth = Some(1.0); // an ability the engine can run again (Return the Favor may copy it)
    g.stack.push(it);
}

#[test]
fn an_instant_is_stopped_for_at_the_price_it_would_be_paid() {
    let none = |_: &mut Game| {};
    assert!(stop(&["Gut Shot"], "Island", 0, none), "2 life");
    assert!(!stop(&["Return the Favor"], "Mountain", 2, none), "{{R}}{{R}} and {{1}} for a mode");
    assert!(stop(&["Return the Favor"], "Mountain", 3, none));
    assert!(!stop(&["Lightning Bolt"], "Island", 3, none), "no red");
    assert!(stop(&["Lightning Bolt"], "Mountain", 1, none));
    // a pitch in place of the mana
    let bolt = |g: &mut Game| {
        hand(g, P0, &["Lightning Bolt"]);
    };
    assert!(stop(&["Pyrokinesis"], "Island", 0, bolt));
    assert!(!stop(&["Pyrokinesis"], "Island", 0, none), "no red card to exile");
}

#[test]
fn a_phantom_interference_is_stopped_for_at_each_modes_price() {
    let none = |_: &mut Game| {};
    assert!(!stop(&["Phantom Interference"], "Island", 3, none), "the Spirit is {{3}}{{U}}");
    assert!(stop(&["Phantom Interference"], "Island", 4, none));
}

// ================================================================== a cost that sacrifices a mana source
#[test]
fn an_ai_louisoix_answering_an_ability_keeps_the_creature_that_pays() {
    let mut g = game();
    g.active = Some(P1);
    let selvala = perm(&mut g, P0, "Selvala, Heart of the Wilds");
    hand(&mut g, P0, &["Louisoix's Sacrifice"]);
    let src = perm(&mut g, P1, "Sun Titan");
    push_ability(&mut g, src);
    g.stack[0].imp = 30.0;
    let id = g.stack[0].id;
    assert!(!t6_counters::louisoix_answer(&mut g, P0, id).unwrap());
    assert!(g.perm(selvala).on_bf, "its {{U}} is the only mana there is");
}

// ================================================================== the Trinisphere minimum, once
#[test]
fn an_alternative_cost_that_spends_mana_is_floored_once() {
    let mut g = game();
    perm(&mut g, P1, "Trinisphere");
    let c = hand(&mut g, P0, &["Baleful Mastery"])[0];
    let ls = lands(&mut g, P0, "Swamp", 3, false);
    assert!(altcost::pay_alt(&mut g, P0, c, None).unwrap().ok(), "{{1}}{{B}} and one more, not and three more");
    assert!(ls.iter().all(|&l| g.perm(l).tapped));
}

fn cast_nth(i: usize) -> F {
    act(serde_json::json!({"do": "cast", "card": i}))
}

// ================================================================== a counterspell that is countered
#[test]
fn a_countered_counterspell_goes_where_the_counter_sends_it() {
    for (answer, mana, to_top) in [("Memory Lapse", 2, true), ("Counterspell", 2, false), ("Dissipate", 3, false)] {
        let mut g = game();
        g.active = Some(P1);
        let c = hand(&mut g, P0, &["Counterspell"])[0];
        lands(&mut g, P0, "Island", 2, false);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        hand(&mut g, P1, &[answer]);
        pool(&mut g, P1, &[('U', mana)]);
        seat(&mut g, P1, passes(vec![cast_nth(0), by_text("Counterspell")]));
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap(), "{answer}");
        assert!(!countered(&g, id), "{answer}");
        assert_eq!(g.player(P0).library.last() == Some(&c), to_top, "{answer}: library");
        assert_eq!(g.player(P0).exile.contains(&c), answer == "Dissipate", "{answer}: exile");
        assert_eq!(g.player(P0).gy.contains(&c), answer == "Counterspell", "{answer}: graveyard");
    }
}

// ================================================================== one's own hexproof permanent
#[test]
fn damage_reaches_ones_own_hexproof_permanent_but_not_a_shrouded_one() {
    for (name, hit) in [("Invisible Stalker", true), ("Silhana Ledgewalker", true), ("Argothian Enchantress", false)] {
        let mut g = game();
        let m = perm(&mut g, P0, name);
        sim_core::engine::removal::apply_removal(&mut g, Some(P0), m, "dmg20", None).unwrap();
        assert_eq!(!g.perm(m).on_bf, hit, "{name}");
    }
}

// ================================================================== Disrupting Shoal: the person picks
#[test]
fn a_person_is_asked_before_shoal_exiles_a_card_that_counters_nothing() {
    for (answer, cancelled) in [(cancel(), true), (by_text("Brainstorm"), false)] {
        let mut g = game();
        g.active = Some(P1);
        let cs = hand(&mut g, P0, &["Disrupting Shoal", "Brainstorm"]);
        let (id, _) = push(&mut g, P1, "Grave Titan", Ctx::default());
        seat(&mut g, P0, vec![answer]);
        let why = human::cast_counterspell(&mut g, P0, cs[0]).unwrap();
        assert_eq!(why.is_some(), cancelled, "{why:?}");
        assert_eq!(g.player(P0).hand.len(), if cancelled { 2 } else { 0 });
        assert!(!countered(&g, id), "X = 1 counters nothing of mana value 6");
        assert!(g.aim_x.is_none() && g.aimed.is_none());
    }
}

// ================================================================== Ertai's draw, once
#[test]
fn an_ai_ertai_counter_draws_the_spells_controller_one_card() {
    for veil in [false, true] {
        // (under Veil of Summer it can't be countered: the card is still drawn)
        let mut g = game();
        g.active = Some(P1);
        lands(&mut g, P0, "Underground Sea", 4, false);
        let c = hand(&mut g, P0, &["Ertai Resurrected"])[0];
        g.player_mut(P1).veil_turn = veil.then(|| g.turn_stamp());
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap(), "veil: {veil}");
        assert_eq!(g.player(P1).hand.len(), 1, "veil: {veil}");
        assert_eq!(countered(&g, id), !veil, "veil: {veil}");
    }
}

#[test]
fn a_solitude_that_can_be_evoked_is_stopped_for_without_mana() {
    let none = |_: &mut Game| {};
    let white = |g: &mut Game| {
        hand(g, P0, &["Swords to Plowshares"]);
    };
    assert!(stop(&["Solitude"], "Island", 0, white));
    assert!(!stop(&["Solitude"], "Island", 0, none), "no white card to exile");
}

#[test]
fn a_cast_trigger_of_a_persons_modal_spell_waits_above_it() {
    for (name, mana) in [("Cryptic Command", 4), ("Spite // Malice", 4)] {
        let mut g = game();
        perm(&mut g, P0, "Archmage Emeritus");
        let c = hand(&mut g, P0, &[name])[0];
        pool(&mut g, P0, &[('U', mana), ('B', mana)]);
        let m = perm(&mut g, P1, "Sun Titan");
        let answers: Vec<F> = if name == "Cryptic Command" {
            vec![by_text("draw a card"), by_text("tap all")]
        } else {
            vec![by_text("Sun Titan")] // (with nothing to counter, Malice is its only way)
        };
        let h = seat(&mut g, P1, passes(vec![]));
        seat(&mut g, P0, passes(answers));
        let before = g.player(P0).hand.len();
        assert_eq!(modes::play(&mut g, P0, c).unwrap(), None, "{name}");
        let first = h.asked().into_iter().find(|r| r.kind == "priority").expect("P1 gets priority");
        let top = first.data["stack"].to_string();
        assert!(top.contains(name), "{name}: the spell is on the stack when P1 first gets priority: {top}");
        assert!(g.player(P0).hand.len() >= before, "{name}: Archmage Emeritus drew");
        assert_eq!(g.perm(m).on_bf, name == "Cryptic Command", "{name}");
    }
}
