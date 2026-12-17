//! Step 2a-1, hooks with several triggered abilities (`engine::stack::trigger_ability_window`): Linvala, the Preserver
//! and Keeper of the Accord each have two abilities with an intervening "if" of its own (CR 603.4). Each is its own
//! trigger (CR 603.3), probed at the same moment, on the stack as its own item, and a copy of one runs only that ability.
use sim_core::control::Answer;
use sim_core::engine::stack::queue_triggers;
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const LINVALA: &str = "Linvala, the Preserver";
const KEEPER: &str = "Keeper of the Accord";

/// the largest stack a person at P2 was shown, and each distinct stack size
fn watcher(g: &mut Game) -> Arc<Mutex<Vec<usize>>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    let human = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let n = r.data.get("stack").and_then(|v| v.as_array()).map_or(0, |a| a.len());
            s.lock().unwrap().push(n);
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else {
            Answer::Pick(0)
        }
    }));
    human.set_autopass("all");
    g.humans.add(P2, human);
    seen
}

fn table3(stack: bool, watch: bool) -> (Game, Arc<Mutex<Vec<usize>>>) {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P0);
    g.probe_audit = Some(Default::default());
    let seen = if watch { watcher(&mut g) } else { Arc::default() };
    g.force_stack_path = stack && !watch;
    (g, seen)
}

fn hook(g: &Game, src: PermId, event: Event, call: Call) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event, call })
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

/// an earlier trigger, of an opponent, that puts a creature onto the battlefield as it resolves
fn add_opponent_creature(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if sim_core::engine::stack::trigger_window(g, g.perm(src).owner, Some(src), "fixture: create a creature", None)? {
        token(g, P1, 1);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------- Linvala
/// Linvala enters with an opponent ahead on life and on creatures: two abilities trigger, two items on the stack.
/// Mutation "`trigger_ability_window` clears `trig_probe`": the probe stops at the first window, one item.
#[test]
fn linvala_with_both_conditions_puts_two_items_on_the_stack_path() {
    let (mut g, seen) = table3(true, true);
    let linvala = perm(&mut g, P0, LINVALA);
    g.player_mut(P0).life = 30;
    for _ in 0..3 {
        token(&mut g, P1, 1);
    }
    let ts = vec![hook(&g, linvala, Event::Etb, Call::Etb { p: P0, m: linvala })];
    queue_triggers(&mut g, ts).unwrap();
    assert_eq!(seen.lock().unwrap().iter().copied().max(), Some(2), "both abilities were on the stack: {seen:?}");
    assert_eq!(g.player(P0).life, 35, "gained 5 life once");
    assert_eq!(creatures(&g, P0), 2, "one Angel");
    assert!(g.stack.is_empty() && g.trig_queue.is_empty());
}

/// A copy of one ability (Strionic Resonator) runs only that ability.
/// Mutation "`call` does not set `trig_abs`": the copy runs both, so four executions, not three.
#[test]
fn a_copy_of_one_linvala_ability_runs_only_that_ability() {
    let (mut g, _) = table3(true, false);
    let linvala = perm(&mut g, P0, LINVALA);
    perm(&mut g, P0, "Strionic Resonator");
    lands(&mut g, P0, "Island", 2, false);
    g.player_mut(P0).life = 1;
    for q in [P1, P2] {
        g.player_mut(q).life = 100; // behind however often it gains
    }
    for _ in 0..8 {
        token(&mut g, P1, 1); // behind on creatures however many Angels it makes
    }
    let ts = vec![hook(&g, linvala, Event::Etb, Call::Etb { p: P0, m: linvala })];
    queue_triggers(&mut g, ts).unwrap();
    let gains = (g.player(P0).life - 1) / 5;
    let angels = creatures(&g, P0) - 1;
    assert_eq!(gains + angels as i32, 3, "two abilities and one copy of one of them: {gains} gains, {angels} Angels");
    assert!(gains >= 1 && angels >= 1, "each ability ran: {gains} gains, {angels} Angels");
}

/// The no-response path: the first trigger to resolve is not probed (`Trigger::abs` 0 = every ability); both run.
#[test]
fn linvala_first_to_resolve_on_the_no_response_path_runs_both_abilities() {
    let (mut g, _) = table3(false, false);
    let linvala = perm(&mut g, P0, LINVALA);
    g.player_mut(P0).life = 30;
    for _ in 0..3 {
        token(&mut g, P1, 1);
    }
    let ts = vec![hook(&g, linvala, Event::Etb, Call::Etb { p: P0, m: linvala })];
    queue_triggers(&mut g, ts).unwrap();
    assert_eq!((g.player(P0).life, creatures(&g, P0)), (35, 2));
    assert_eq!(g.probe_audit.as_ref().unwrap().fast_probes, 0);
}

/// Mixed conditions: the life ability triggers, the creature one does not (equal creatures); a creature the opponent
/// gets from an earlier trigger of the batch does not make the second ability trigger (CR 603.4), on both paths and with
/// the abilities probed in one pass.
#[test]
fn linvala_with_mixed_conditions_triggers_only_the_ability_whose_condition_held() {
    for stack in [false, true] {
        let (mut g, _) = table3(stack, false);
        let linvala = perm(&mut g, P0, LINVALA);
        token(&mut g, P1, 1); // one creature each: the Angel ability does not trigger
        g.player_mut(P0).life = 30; // the life ability does
        let source = perm(&mut g, P1, "Sol Ring");
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().upkeep = Some(add_opponent_creature);
        g.registry = Arc::new(r);
        let first = hook(&g, source, Event::Upkeep, Call::Player { p: P0 });
        let ts = vec![first, hook(&g, linvala, Event::Etb, Call::Etb { p: P0, m: linvala })];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.player(P0).life, 35, "stack={stack}: the life ability triggered");
        assert_eq!(creatures(&g, P1), 2, "stack={stack}: the fixture's creature");
        assert_eq!(creatures(&g, P0), 1, "stack={stack}: no Angel");
    }
}

/// And the other way: only the creature ability triggers.
#[test]
fn linvala_with_only_the_creature_condition_makes_only_the_angel() {
    for stack in [false, true] {
        let (mut g, _) = table3(stack, false);
        let linvala = perm(&mut g, P0, LINVALA);
        g.player_mut(P0).life = 40;
        for _ in 0..2 {
            token(&mut g, P1, 1);
        }
        let ts = vec![hook(&g, linvala, Event::Etb, Call::Etb { p: P0, m: linvala })];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!((g.player(P0).life, creatures(&g, P0)), (40, 2), "stack={stack}");
    }
}

// ---------------------------------------------------------------------------------------------------- Keeper
/// Keeper of the Accord at an opponent's end step: lands behind, creatures not. An earlier trigger gives the opponent a
/// creature: the Soldier ability still does not trigger (CR 603.4), and the Plains ability does.
#[test]
fn keeper_with_mixed_conditions_triggers_only_the_ability_whose_condition_held() {
    for stack in [false, true] {
        let (mut g, _) = table3(stack, false);
        let keeper = perm(&mut g, P0, KEEPER);
        token(&mut g, P1, 1); // one creature each
        lands(&mut g, P1, "Island", 3, false);
        let plains = card(&g, "Plains");
        g.player_mut(P0).library = vec![plains; 10];
        let source = perm(&mut g, P1, "Sol Ring");
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().end_step = Some(add_opponent_creature);
        g.registry = Arc::new(r);
        let first = hook(&g, source, Event::EndStep, Call::Player { p: P1 });
        let ts = vec![first, hook(&g, keeper, Event::EndStep, Call::Player { p: P1 })];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(creatures(&g, P1), 2, "stack={stack}: the fixture's creature");
        assert_eq!(creatures(&g, P0), 1, "stack={stack}: no Soldier");
        assert_eq!(g.player(P0).lands.len(), 1, "stack={stack}: the Plains");
    }
}

/// Both conditions hold: two items on the stack path, a Soldier and a Plains.
#[test]
fn keeper_with_both_conditions_puts_two_items_on_the_stack_path() {
    let (mut g, seen) = table3(true, true);
    let keeper = perm(&mut g, P0, KEEPER);
    for _ in 0..2 {
        token(&mut g, P1, 1);
    }
    lands(&mut g, P1, "Island", 3, false);
    let plains = card(&g, "Plains");
    g.player_mut(P0).library = vec![plains; 10];
    let ts = vec![hook(&g, keeper, Event::EndStep, Call::Player { p: P1 })];
    queue_triggers(&mut g, ts).unwrap();
    assert_eq!(seen.lock().unwrap().iter().copied().max(), Some(2), "both abilities were on the stack: {seen:?}");
    assert_eq!((creatures(&g, P0), g.player(P0).lands.len()), (2, 1));
}

/// Neither holds: nothing triggers, on both paths (a probe that reaches no window is a drop, not a trigger).
#[test]
fn keeper_with_neither_condition_does_nothing() {
    for stack in [false, true] {
        let (mut g, _) = table3(stack, false);
        let keeper = perm(&mut g, P0, KEEPER);
        let ts = vec![hook(&g, keeper, Event::EndStep, Call::Player { p: P1 })];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!((creatures(&g, P0), g.player(P0).lands.len()), (1, 0), "stack={stack}");
    }
}
