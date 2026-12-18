//! Step 2a-1, the stack path's probe safety nets and the stack item's controller (`engine::stack::probe_on`,
//! `resolve_batch`). Each test names the net it holds; the mutation that must break it is in the comment above it.
//!
//! A hook may not change the game, or ask a person anything, before its `trigger_window` (CR 603.4: whether it triggers
//! is decided as the event happens; it does something only as it resolves). The stack path probes every hook, so these
//! fixtures break that rule on purpose and the tests check that the engine's nets keep the damage out of the game.
use sim_core::control::Answer;
use sim_core::engine::hooks::{fire_trigger, trigger_controller};
use sim_core::engine::stack::{queue_triggers, trigger_window};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

thread_local! {
    /// (who the window was for, the card) of every window the fixtures passed as the trigger resolved
    static LOG: RefCell<Vec<(PlayerId, &'static str)>> = const { RefCell::new(Vec::new()) };
    /// the controller of the stack item the hook was resolving, as the hook read it before its window
    static ITEM_CTL: RefCell<Vec<PlayerId>> = const { RefCell::new(Vec::new()) };
}

fn table3(stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    g.force_stack_path = stack;
    g.probe_audit = Some(Default::default());
    g.active = Some(P0);
    LOG.with(|l| l.borrow_mut().clear());
    ITEM_CTL.with(|l| l.borrow_mut().clear());
    g
}

fn install(g: &mut Game, f: impl FnOnce(&mut sim_core::hooks::Registry, &sim_core::cards::CardDb)) {
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    f(&mut r, &g.db);
    g.registry = Arc::new(r);
}

/// the clean fixture: its controller as it triggered, a window, then a log line
fn plain(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    if trigger_window(g, o, Some(src), "fixture: plain", None)? {
        LOG.with(|l| l.borrow_mut().push((o, g.perm(src).name)));
    }
    Ok(())
}

fn upkeep_of(g: &Game, src: sim_core::ids::PermId) -> Trigger {
    Trigger::new(trigger_owner(g, src), Some(src), TrigAct::Hook { event: Event::Upkeep, call: Call::Player { p: P0 } })
}

fn trigger_owner(g: &Game, src: sim_core::ids::PermId) -> PlayerId {
    g.perm(src).owner
}

// ---------------------------------------------------------------------------------------------------- net 1
/// A probe that fires an event before its window leaves nothing queued and flushes no nested batch.
/// Mutation "skip the queue truncation" (and "no `resolving` bump"): the phantom trigger resolves, `LOG` has a third line.
fn queues_before_window(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if g.trig_probe {
        let signet = g.perms.iter().find(|m| m.on_bf && m.name == "Arcane Signet").unwrap().id;
        let t = upkeep_of(g, signet);
        queue_triggers(g, vec![t])?;
    }
    plain(g, src, P0)
}

#[test]
fn a_probe_that_fires_an_event_leaves_no_phantom_trigger_and_flushes_no_nested_batch() {
    let mut g = table3(true);
    install(&mut g, |r, db| {
        r.card(db, "Sol Ring").unwrap().upkeep = Some(queues_before_window);
        r.card(db, "Arcane Signet").unwrap().upkeep = Some(plain);
    });
    let ring = perm(&mut g, P0, "Sol Ring");
    let signet = perm(&mut g, P1, "Arcane Signet");
    let ts = vec![upkeep_of(&g, ring), upkeep_of(&g, signet)];
    queue_triggers(&mut g, ts).unwrap();
    assert!(g.trig_queue.is_empty() && g.stack.is_empty() && !g.trig_probe);
    // the two real triggers only: the last seat's group first, the active player's last (CR 603.3b)
    assert_eq!(LOG.with(|l| l.borrow().clone()), vec![(P1, "Arcane Signet"), (P0, "Sol Ring")]);
    // the audit still sees the impurity (it looks before the net undoes it)
    let a = g.probe_audit.as_ref().unwrap();
    assert!(a.impure.iter().any(|l| l.starts_with("Sol Ring [Upkeep]") && l.contains("trigger queue")), "{a:?}");
}

// ---------------------------------------------------------------------------------------------------- net 2
/// A statistic written, or the RNG drawn from, before the window: undone after a stack-path probe.
/// Mutation "skip the stats restore": the statistic is counted twice (probe and resolution), the RNG differs.
fn dirty_before_window(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    g.player_mut(o).stat("fixture_report", 1);
    let _ = g.rng.choice(&[1, 2, 3]);
    plain(g, src, P0)
}

/// the same, but only when resolving: what the dirty hook does in a world where the probe changed nothing
fn clean_as_resolving(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    if !g.trig_probe {
        g.player_mut(o).stat("fixture_report", 1);
        let _ = g.rng.choice(&[1, 2, 3]);
    }
    plain(g, src, P0)
}

fn dirt_game(f: sim_core::hooks::PlayerFn, stack: bool) -> Game {
    let mut g = table3(stack);
    install(&mut g, |r, db| {
        r.card(db, "Sol Ring").unwrap().upkeep = Some(f);
        r.card(db, "Arcane Signet").unwrap().upkeep = Some(plain);
    });
    let ring = perm(&mut g, P0, "Sol Ring");
    let signet = perm(&mut g, P1, "Arcane Signet");
    let ts = vec![upkeep_of(&g, ring), upkeep_of(&g, signet)];
    queue_triggers(&mut g, ts).unwrap();
    g
}

#[test]
fn a_statistic_and_the_rng_written_before_the_window_are_not_counted_at_push() {
    let dirty = dirt_game(dirty_before_window, true);
    let clean = dirt_game(clean_as_resolving, true);
    let stat = |g: &Game| g.player(P0).stats.get("fixture_report").copied();
    assert_eq!(stat(&clean), Some(1), "counted once, as it resolves");
    assert_eq!(stat(&dirty), Some(1), "the probe's write was undone");
    assert_eq!(dirty.rng, clean.rng, "the probe's draw was undone");
    // the audit still names it
    let a = dirty.probe_audit.as_ref().unwrap();
    assert!(a.stat_only.iter().any(|l| l.contains("fixture_report")), "{a:?}");
    assert!(a.rng_only.iter().any(|l| l.starts_with("Sol Ring [Upkeep]")), "{a:?}");
}

// ---------------------------------------------------------------------------------------------------- net 3
/// A question to a person before the window ends the probe as "it triggers": the person is asked once, as it resolves.
/// Without the guard in `human::choices::choose` the person is asked at push and again at resolution.
static ASKED: AtomicUsize = AtomicUsize::new(0);

fn asks_before_window(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    if sim_core::human::is_human(g, o) && !sim_core::human::choices::yes_no(g, o, "fixture: ask before the window?")? {
        return Ok(());
    }
    plain(g, src, P0)
}

#[test]
fn a_question_before_the_window_is_asked_once_as_the_trigger_resolves() {
    ASKED.store(0, Ordering::SeqCst);
    let mut g = table3(false);
    let human = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else {
            ASKED.fetch_add(1, Ordering::SeqCst);
            Answer::Pick(0)
        }
    }));
    g.humans.add(P2, human);
    install(&mut g, |r, db| {
        r.card(db, "Arcane Signet").unwrap().upkeep = Some(asks_before_window);
        r.card(db, "Sol Ring").unwrap().upkeep = Some(plain);
    });
    let signet = perm(&mut g, P2, "Arcane Signet");
    let ring = perm(&mut g, P0, "Sol Ring");
    let ts = vec![upkeep_of(&g, signet), upkeep_of(&g, ring)];
    queue_triggers(&mut g, ts).unwrap();
    assert_eq!(ASKED.load(Ordering::SeqCst), 1, "one question, as it resolves");
    assert!(LOG.with(|l| l.borrow().contains(&(P2, "Arcane Signet"))));
    let a = g.probe_audit.as_ref().unwrap();
    assert_eq!(a.prompt_in_probe.iter().cloned().collect::<Vec<_>>(), vec!["Arcane Signet [Upkeep]"], "{a:?}");
}

// ---------------------------------------------------------------------------------------------------- controller
/// A hook that gives its window to another player than the trigger's controller: the item stays its controller's
/// (CR 603.3a), and the audit lists both the push and the window.
/// Mutation "revert the controller line to `t.controller = pr.controller`": the item belongs to P1, the first assert fails.
fn wrong_window(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if !g.trig_probe
        && let Some(cur) = g.trig_current
        && let Some(it) = g.stack.iter().find(|it| it.id == cur)
    {
        ITEM_CTL.with(|l| l.borrow_mut().push(it.controller));
    }
    if trigger_window(g, P1, Some(src), "fixture: wrong window", None)? {
        LOG.with(|l| l.borrow_mut().push((P1, g.perm(src).name)));
    }
    Ok(())
}

#[test]
fn the_stack_item_keeps_the_controller_from_trigger_time_and_the_audit_lists_the_mismatch() {
    let mut g = table3(true);
    install(&mut g, |r, db| r.card(db, "Sol Ring").unwrap().upkeep = Some(wrong_window));
    let ring = perm(&mut g, P0, "Sol Ring");
    fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    assert_eq!(ITEM_CTL.with(|l| l.borrow().clone()), vec![P0], "the item is its trigger-time controller's");
    let a = g.probe_audit.as_ref().unwrap();
    assert!(a.ctl_mismatch.iter().any(|l| l.contains("probe P1, item P0")), "at push: {a:?}");
    assert!(a.ctl_mismatch.iter().any(|l| l.contains("window P1, item P0")), "as it resolves: {a:?}");
    let _ = ring;
}

/// And a hook that reads `trigger_controller` has no mismatch at all, even when control of its source changed after it
/// triggered (Tinybones' and The Raven Man's control-change tests are in `adv_pr3_edges` and `stack_core_2a1_hooks`).
#[test]
fn a_hook_that_reads_its_trigger_controller_has_no_mismatch() {
    let mut g = table3(true);
    install(&mut g, |r, db| r.card(db, "Sol Ring").unwrap().upkeep = Some(plain));
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P1, "Sol Ring");
    fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    assert_eq!(LOG.with(|l| l.borrow().len()), 2);
    let a = g.probe_audit.as_ref().unwrap();
    assert!(a.ctl_mismatch.is_empty(), "{a:?}");
    assert!(a.stack_probes >= 2, "the forced stack path probed: {a:?}");
}

/// The forced mode itself: an empty table is on the stack path only when the flag says so.
#[test]
fn force_stack_path_puts_the_batch_on_the_stack_path() {
    for stack in [false, true] {
        let g = table3(stack);
        assert_eq!(sim_core::engine::stack::abilities_answered(&g, None), stack);
    }
}

// ---------------------------------------------------------------------------------------------------- the rule
/// A hook that has a window per ability never calls `trigger_window` (a probe would stop at it and lose the other
/// abilities): a scan of the two hooks that use `trigger_ability_window`.
#[test]
fn hooks_with_an_ability_window_per_ability_never_call_trigger_window() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src/impls/");
    for (file, func) in [("t0_giada.rs", "fn linvala_etb("), ("bulk_white.rs", "fn keeper_end(")] {
        let text = std::fs::read_to_string(format!("{root}{file}")).unwrap();
        let start = text.find(func).unwrap();
        let body = &text[start..];
        let end = body.find("\n}\n").unwrap();
        let body = &body[..end];
        assert!(body.contains("trigger_ability_window("), "{func}");
        assert!(!body.contains("trigger_window(") && !body.contains("may_window"), "{func}");
    }
}
