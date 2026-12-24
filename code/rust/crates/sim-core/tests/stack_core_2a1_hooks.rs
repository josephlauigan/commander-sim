//! Step 2a-1, the named hooks: what each does at its trigger-time check (CR 603.4, 603.3d) and as it resolves
//! (CR 608.2), on the no-response path and the stack path. The census-level proof is in `trigger_probe_census`; these
//! are the rules each hook was changed for. The six un-ignored cases are in `adv_pr4_a` and `adv_pr3_edges`.
use sim_core::control::Answer;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::stack::{flush_triggers, queue_triggers, trigger_window};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Sacrificed, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

thread_local! {
    static HEARD: RefCell<Vec<PermId>> = const { RefCell::new(Vec::new()) };
}

fn table3(stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.force_stack_path = stack;
    g.active = Some(P0);
    g.probe_audit = Some(Default::default());
    HEARD.with(|h| h.borrow_mut().clear());
    g
}

fn hook(g: &Game, src: PermId, event: Event, call: Call) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event, call })
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

fn pass_person(g: &mut Game, p: PlayerId) {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do": "pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h);
}

// ---------------------------------------------------------------------------------------------------- Pestilence
/// a noncreature payoff that hears a sacrifice (it has its window: it is a triggered ability)
fn hears_sacrifice(g: &mut Game, src: Src, _p: PlayerId, what: Sacrificed) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    if let Sacrificed::Perm(m) = what
        && trigger_window(g, o, Some(src), "fixture: hear a sacrifice", None)?
    {
        HEARD.with(|h| h.borrow_mut().push(m));
    }
    Ok(())
}

/// "sacrifice this enchantment" is a sacrifice: payoffs hear it (it used to leave the battlefield by hand).
#[test]
fn pestilence_is_sacrificed_and_the_sacrifice_is_heard_on_both_paths() {
    for stack in [false, true] {
        let mut g = table3(stack);
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().sacrifice = Some(hears_sacrifice);
        g.registry = Arc::new(r);
        perm(&mut g, P1, "Sol Ring");
        let pest = perm(&mut g, P0, "Pestilence");
        fire_trigger(&mut g, Event::EndStep, Call::Player { p: P0 }).unwrap();
        flush_triggers(&mut g).unwrap();
        assert!(!g.perm(pest).on_bf, "stack={stack}");
        assert_eq!(HEARD.with(|h| h.borrow().clone()), vec![pest], "stack={stack}: the sacrifice was heard");
    }
}

/// a creature arrives before it resolves: the second read of the "if" keeps it
fn creature_arrives(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: a creature arrives", None)? {
        token(g, P1, 1);
    }
    Ok(())
}

#[test]
fn pestilence_stays_if_a_creature_arrives_before_its_trigger_resolves() {
    for stack in [false, true] {
        let mut g = table3(stack);
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().end_step = Some(creature_arrives);
        g.registry = Arc::new(r);
        let ring = perm(&mut g, P1, "Sol Ring");
        let pest = perm(&mut g, P0, "Pestilence");
        // P1's trigger resolves first (the active player's goes on the stack first): the creature is there when Pestilence resolves
        let ts = vec![
            hook(&g, ring, Event::EndStep, Call::Player { p: P0 }),
            hook(&g, pest, Event::EndStep, Call::Player { p: P0 }),
        ];
        queue_triggers(&mut g, ts).unwrap();
        assert!(g.perm(pest).on_bf, "stack={stack}");
        assert_eq!(creatures(&g, P1), 1);
    }
}

// ---------------------------------------------------------------------------------------------------- Valakut
/// the pile of cards played drops at cleanup; what is still held waits for the controller's next end step; another
/// player's cleanup does not touch it
#[test]
fn valakut_cleanup_drops_the_played_cards_and_keeps_the_held_ones() {
    let mut g = table3(false);
    perm(&mut g, P0, "Valakut Exploration");
    let (held, played) = (card(&g, "Island"), card(&g, "Forest"));
    g.player_mut(P0).hand = vec![held];
    g.player_mut(P0).valakut_cards = vec![held, played];
    sim_core::impls::rules2::valakut_cleanup(&mut g, P1); // an opponent's cleanup: not its pile
    assert_eq!(g.player(P0).valakut_cards, vec![held, played]);
    sim_core::impls::rules2::valakut_cleanup(&mut g, P0);
    assert_eq!(g.player(P0).valakut_cards, vec![held]);
}

/// a card exiled on an opponent's turn is still there at the controller's end step: damage and graveyard
#[test]
fn valakut_end_step_puts_the_held_cards_in_the_graveyard_and_deals_damage_on_both_paths() {
    for stack in [false, true] {
        let mut g = table3(stack);
        let valakut = perm(&mut g, P0, "Valakut Exploration");
        let (a, b) = (card(&g, "Island"), card(&g, "Forest"));
        g.player_mut(P0).hand = vec![a, b];
        g.player_mut(P0).valakut_cards = vec![a, b];
        let ts = vec![hook(&g, valakut, Event::EndStep, Call::Player { p: P0 })];
        queue_triggers(&mut g, ts).unwrap();
        assert!(g.player(P0).hand.is_empty() && g.player(P0).gy.contains(&a) && g.player(P0).gy.contains(&b));
        assert_eq!((g.player(P1).life, g.player(P2).life), (38, 38), "stack={stack}: 2 damage each");
        assert!(g.player(P0).valakut_cards.is_empty());
    }
}

// ---------------------------------------------------------------------------------------------------- Archaeomancer's Map
/// "if that player controls more lands than you" is the whole intervening "if"; the land in hand is the "you may" at
/// resolution: it triggers with no land in hand (nothing happens), and with one it is put onto the battlefield
#[test]
fn map_triggers_on_the_land_count_alone_and_puts_a_land_if_one_is_held() {
    for stack in [false, true] {
        for with_land in [false, true] {
            let mut g = table3(stack);
            let map = perm(&mut g, P0, "Archaeomancer's Map");
            lands(&mut g, P1, "Swamp", 2, false);
            if with_land {
                hand(&mut g, P0, &["Plains"]);
            }
            let ts = vec![hook(&g, map, Event::Landfall, Call::Player { p: P1 })];
            queue_triggers(&mut g, ts).unwrap();
            assert_eq!(g.player(P0).lands.len(), usize::from(with_land), "stack={stack} with_land={with_land}");
            let a = g.probe_audit.as_ref().unwrap();
            assert!(a.stack_dropped.is_empty() && a.ctl_mismatch.is_empty(), "{a:?}");
        }
    }
}

// ---------------------------------------------------------------------------------------------------- control changes
fn steal_raven(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: steal The Raven Man", None)? {
        let m = g.perms.iter().find(|m| m.on_bf && m.name == "The Raven Man").unwrap().id;
        assert!(gain_control(g, P1, m, Duration::Permanent));
    }
    Ok(())
}

/// CR 603.3a: once The Raven Man's trigger is on the stack, another trigger stealing the source does not move its Bird.
/// (The Tinybones case is `adv_pr3_edges::tinybones_control_change_after_trigger_does_not_transfer_draw_and_life_loss`.)
#[test]
fn raven_man_control_change_after_trigger_does_not_transfer_the_bird() {
    let mut g = table3(false);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Arcane Signet").unwrap().end_step = Some(steal_raven);
    g.registry = Arc::new(r);
    let raven = perm(&mut g, P0, "The Raven Man");
    perm(&mut g, P0, "Arcane Signet");
    g.player_mut(P2).discarded_turn = Some(g.turn_stamp());
    pass_person(&mut g, P2); // both hooks are probed and put on the stack before either resolves
    fire_trigger(&mut g, Event::EndStep, Call::Player { p: P0 }).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(raven).owner, P1);
    // P0 keeps the Bird (its only creature now); P1 has The Raven Man alone
    assert_eq!((creatures(&g, P0), creatures(&g, P1)), (1, 1));
    let bird = g.player(P0).perms.iter().find(|&&m| g.perm(m).token).copied();
    assert!(bird.is_some(), "the Bird is the original controller's");
    let a = g.probe_audit.as_ref().unwrap();
    assert!(a.ctl_mismatch.is_empty(), "{a:?}");
}

// ---------------------------------------------------------------------------------------------------- Gleaming Splendor
#[test]
fn gleaming_splendor_has_its_window_and_makes_the_treasure_on_both_paths() {
    for stack in [false, true] {
        let mut g = table3(stack);
        let splendor = perm(&mut g, P0, "Gleaming Splendor");
        g.player_mut(P1).draw_n = 2;
        let ts = vec![hook(&g, splendor, Event::Draw, Call::Player { p: P1 })];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 1, "stack={stack}");
        let a = g.probe_audit.as_ref().unwrap();
        assert!(a.impure.is_empty(), "stack={stack}: {a:?}");
    }
}

// ---------------------------------------------------------------------------------------------------- The Cabbage Merchant
/// "sacrifice a Food": the trigger exists whether or not there is a Food (it is read as the ability resolves)
#[test]
fn cabbage_merchant_triggers_without_a_food_and_sacrifices_one_if_held() {
    for stack in [false, true] {
        for foods in [0, 2] {
            let mut g = table3(stack);
            let merchant = perm(&mut g, P0, "The Cabbage Merchant");
            let attacker = token(&mut g, P1, 2);
            g.player_mut(P0).tokens.put("Food", foods);
            let call = Call::CombatDamage { p: P1, a: attacker, d: P0, dmg: 2 };
            let ts = vec![hook(&g, merchant, Event::CombatDamage, call)];
            queue_triggers(&mut g, ts).unwrap();
            assert_eq!(g.player(P0).tokens_there().foods, foods.saturating_sub(1), "stack={stack} foods={foods}");
            let a = g.probe_audit.as_ref().unwrap();
            assert!(a.stack_dropped.is_empty() && a.impure.is_empty(), "{a:?}");
            if stack {
                assert!(a.stack_probes >= 1, "it was probed and had its window: {a:?}");
            }
        }
    }
}

/// the Food taps reset at upkeep, outside the stack (bookkeeping, not a triggered ability), and Marvin's and Hope's
/// memory of a hit is written as combat damage is dealt
#[test]
fn bookkeeping_hooks_run_at_once_and_never_touch_the_stack() {
    let mut g = table3(true);
    let merchant = perm(&mut g, P0, "The Cabbage Merchant");
    g.perm_mut(merchant).data.set(DataKey::Burden, Val::Int(2));
    let marvin = perm(&mut g, P0, "Marvin, Murderous Mimic");
    g.probe_audit = Some(Default::default());
    let pushes = g.stack_pushes;
    fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    assert_eq!(g.perm(merchant).data.get(DataKey::Burden).map(Val::int), Some(0));
    fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P0, a: marvin, d: P1, dmg: 1 }).unwrap();
    assert!(g.perm(marvin).data.get(DataKey::Hit).is_some());
    assert_eq!(g.stack_pushes, pushes, "no stack item for either");
    // (the Merchant's own combat-damage hook is a queued one and is probed, and drops: it is another ability)
    assert!(g.probe_audit.as_ref().unwrap().impure.is_empty(), "{:?}", g.probe_audit);
}
