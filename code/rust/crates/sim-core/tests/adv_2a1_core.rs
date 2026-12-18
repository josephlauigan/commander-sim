//! Independent adversarial checks for the 2a-1 stack core. Fixtures deliberately exercise hooks through the public queue.
use sim_core::control::Answer;
use sim_core::engine::hooks::trigger_controller;
use sim_core::engine::stack::{queue_triggers, trigger_ability_window, trigger_window};
use sim_core::flow::{Res, Stop};
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
thread_local! {
    static SEEN: RefCell<Vec<(PlayerId, u8)>> = const { RefCell::new(Vec::new()) };
}

fn game(stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.force_stack_path = stack;
    g.registry = Arc::new(sim_core::impls::registry(&g.db).unwrap());
    g.active = Some(P0);
    g.probe_audit = Some(Default::default());
    SEEN.with(|s| s.borrow_mut().clear());
    g
}

fn install(g: &mut Game, name: &str, f: sim_core::hooks::PlayerFn) {
    Arc::get_mut(&mut g.registry).unwrap().card(&g.db, name).unwrap().upkeep = Some(f);
}

fn upkeep(g: &Game, src: PermId) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event: Event::Upkeep, call: Call::Player { p: P0 } })
}

fn two(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    for ab in 0..2 {
        if trigger_ability_window(g, o, Some(src), ab, if ab == 0 { "first" } else { "second" }, None)? {
            SEEN.with(|s| s.borrow_mut().push((o, ab)));
        }
    }
    Ok(())
}

/// CR 603.3b: splitting a hook preserves APNAP, including a nonzero active seat and human ordering of both abilities.
#[test]
fn split_items_obey_apnap_and_the_persons_chosen_order() {
    for active in [P0, P1, P2] {
        for first in ["first", "second"] {
            let mut g = game(true);
            g.active = Some(active);
            install(&mut g, "Sol Ring", two);
            for p in [P0, P1, P2] {
                let h = Arc::new(ScriptHuman::from_fn(move |r| {
                    if r.kind == "priority" {
                        Answer::Action(serde_json::json!({"do":"pass"}))
                    } else {
                        Answer::Pick(r.choices.iter().position(|s| s.ends_with(first)).unwrap_or(0))
                    }
                }));
                g.humans.add(p, h);
            }
            let mut ts = vec![];
            for p in [P2, P0, P1] {
                let m = perm(&mut g, p, "Sol Ring");
                ts.push(upkeep(&g, m));
            }
            queue_triggers(&mut g, ts).unwrap();
            let mut seats = vec![active];
            seats.extend(g.after(active));
            seats.reverse();
            let ab = if first == "first" { [0, 1] } else { [1, 0] };
            let want: Vec<_> = seats.into_iter().flat_map(|p| ab.map(|a| (p, a))).collect();
            assert_eq!(SEEN.with(|s| s.borrow().clone()), want, "active={active:?}, first={first}");
            assert_eq!(g.trig_abs, 0);
            assert!(g.probe_wins.is_empty());
        }
    }
}

fn probe_err(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if g.trig_probe {
        g.player_mut(P0).stat("new_probe_key", 7);
        g.player_mut(P1).stats.shift_remove("existing");
        let _ = g.rng.next_u64();
        let t = upkeep(g, src);
        queue_triggers(g, vec![t])?;
        let _ = trigger_ability_window(g, P0, Some(src), 0, "partial probe", None)?;
        return Err(Stop::Cancelled);
    }
    two(g, src, P0)
}

/// Every save/restore must run for a non-Probe Err too, including new/deleted statistic keys and a partial ability mask.
#[test]
fn errored_probe_restores_queue_rng_stats_and_all_window_state() {
    let mut g = game(true);
    install(&mut g, "Sol Ring", probe_err);
    let m = perm(&mut g, P0, "Sol Ring");
    g.player_mut(P1).stat("existing", 9);
    let before = g.rng.clone();
    let stats: Vec<_> = g.players.iter().map(|p| p.stats.clone()).collect();
    g.trig_abs = 128; // enclosing context, which must survive the error
    let t = upkeep(&g, m);
    assert_eq!(queue_triggers(&mut g, vec![t]), Err(Stop::Cancelled));
    assert_eq!(g.rng, before);
    assert_eq!(g.players.iter().map(|p| p.stats.clone()).collect::<Vec<_>>(), stats);
    assert!(g.trig_queue.is_empty() && g.stack.is_empty() && !g.trig_probe && g.probe_wins.is_empty());
    assert_eq!((g.trig_abs, g.trig_ctl, g.trig_current, g.resolving), (128, None, None, 0));
    install(&mut g, "Sol Ring", two);
    let t = upkeep(&g, m);
    queue_triggers(&mut g, vec![t]).unwrap();
    assert_eq!(SEEN.with(|s| s.borrow().clone()), vec![(P0, 0), (P0, 1)]);
    assert_eq!(g.trig_abs, 128);
}

fn early_return(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if trigger_ability_window(g, P0, Some(src), 0, "returns early", None)? {
        return Ok(());
    }
    Ok(())
}

/// A panic-free early return after a selected ability cannot suppress the next trigger's abilities.
#[test]
fn early_return_restores_ability_mask_for_the_next_trigger() {
    for stack in [false, true] {
        let mut g = game(stack);
        install(&mut g, "Sol Ring", early_return);
        install(&mut g, "Arcane Signet", two);
        let a = perm(&mut g, P0, "Sol Ring");
        let b = perm(&mut g, P1, "Arcane Signet");
        let ts = vec![upkeep(&g, a), upkeep(&g, b)];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(SEEN.with(|s| s.borrow().clone()), vec![(P1, 0), (P1, 1)]);
        assert_eq!((g.trig_abs, g.trig_ctl, g.resolving), (0, None, 0));
    }
}

fn nested(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    if trigger_ability_window(g, o, Some(src), 0, "outer", None)? {
        let inner = g.perms.iter().find(|m| m.name == "Arcane Signet").unwrap().id;
        let t = upkeep(g, inner);
        queue_triggers(g, vec![t])?;
        assert_eq!(g.trig_abs, if g.force_stack_path { 1 } else { 0 });
        assert_eq!(g.trig_ctl, Some((src, o)));
    }
    if trigger_ability_window(g, o, Some(src), 1, "outer second", None)? {
        SEEN.with(|s| s.borrow_mut().push((o, 7)));
    }
    Ok(())
}

/// A nested trigger resolves with its own mask and restores its enclosing trigger's controller and mask.
#[test]
fn nested_hook_restores_the_enclosing_ability_context() {
    for stack in [false, true] {
        let mut g = game(stack);
        install(&mut g, "Sol Ring", nested);
        install(&mut g, "Arcane Signet", two);
        let a = perm(&mut g, P0, "Sol Ring");
        perm(&mut g, P1, "Arcane Signet");
        let t = upkeep(&g, a);
        queue_triggers(&mut g, vec![t]).unwrap();
        assert_eq!(SEEN.with(|s| s.borrow().clone()), vec![(P1, 0), (P1, 1), (P0, 7)]);
        assert_eq!((g.trig_abs, g.trig_ctl), (0, None));
    }
}

fn helper_question(g: &Game, p: PlayerId) -> Res<bool> {
    sim_core::human::choices::yes_no(g, p, "helper before window")
}

fn asking(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    if helper_question(g, o)? && trigger_window(g, o, Some(src), "helper trigger", None)? {
        g.player_mut(o).stat("helper_effect", 1);
    }
    Ok(())
}

/// A propagated prompt guard reached through a helper must not ask during push; declining still leaves a real item.
#[test]
fn helper_prompt_is_deferred_and_decline_does_not_remove_the_trigger_at_push() {
    use std::sync::Mutex;
    for accept in [false, true] {
        let mut g = game(false);
        install(&mut g, "Sol Ring", asking);
        let m = perm(&mut g, P0, "Sol Ring");
        let requests = Arc::new(Mutex::new(vec![]));
        let seen = requests.clone();
        g.humans.add(
            P0,
            Arc::new(ScriptHuman::from_fn(move |r| {
                if r.kind == "priority" {
                    Answer::Action(serde_json::json!({"do":"pass"}))
                } else {
                    seen.lock().unwrap().push(r.prompt.clone());
                    Answer::Pick(usize::from(!accept))
                }
            })),
        );
        let t = upkeep(&g, m);
        queue_triggers(&mut g, vec![t]).unwrap();
        assert_eq!(requests.lock().unwrap().len(), 1);
        assert_eq!(g.player(P0).stats.get("helper_effect").copied().unwrap_or(0), i64::from(accept));
        assert_eq!(g.stack_pushes, 1);
        assert_eq!(g.probe_audit.as_ref().unwrap().prompt_in_probe.len(), 1);
    }
}

/// Production constructors leave the test flag false; both raw and search clones preserve false (and explicitly forced true).
#[test]
fn force_flag_has_no_production_writer_and_clones_preserve_it() {
    let mut g = game(false);
    assert!(!g.force_stack_path);
    for forced in [false, true] {
        g.force_stack_path = forced;
        assert_eq!(g.clone().force_stack_path, forced);
        assert_eq!(sim_core::ai::search::clone(&mut g).force_stack_path, forced);
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fn visit(dir: &std::path::Path) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                visit(&p);
            } else if p.extension().is_some_and(|e| e == "rs") {
                let s = std::fs::read_to_string(&p).unwrap();
                assert!(!s.contains("force_stack_path = true"), "production setter: {}", p.display());
            }
        }
    }
    visit(&root);
}

fn fire_in_probe(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if g.trig_probe {
        sim_core::engine::hooks::fire_trigger(g, Event::EndStep, Call::Player { p: P0 })?;
    }
    two(g, src, P0)
}

/// The net must handle events dispatched through fire_trigger, not just a direct queue_triggers call.
#[test]
fn probe_firing_an_event_does_not_resolve_or_leave_its_nested_batch() {
    let mut g = game(true);
    install(&mut g, "Sol Ring", fire_in_probe);
    Arc::get_mut(&mut g.registry).unwrap().card(&g.db, "Arcane Signet").unwrap().end_step = Some(two);
    let a = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P2, "Arcane Signet");
    let t = upkeep(&g, a);
    queue_triggers(&mut g, vec![t]).unwrap();
    assert_eq!(SEEN.with(|s| s.borrow().clone()), vec![(P0, 0), (P0, 1)]);
    assert!(g.trig_queue.is_empty());
    assert!(g.probe_audit.as_ref().unwrap().impure.iter().any(|s| s.contains("trigger queue")));
}

fn resolution_err(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if trigger_ability_window(g, P0, Some(src), 0, "error during resolution", None)? {
        return Err(Stop::Cancelled);
    }
    Ok(())
}

/// Errors after the window also restore the enclosing context; a fresh hook must not inherit the selected bit.
#[test]
fn resolution_error_restores_mask_controller_and_current_item() {
    let mut g = game(true);
    install(&mut g, "Sol Ring", resolution_err);
    let m = perm(&mut g, P0, "Sol Ring");
    let t = upkeep(&g, m);
    assert_eq!(queue_triggers(&mut g, vec![t]), Err(Stop::Cancelled));
    assert_eq!((g.trig_abs, g.trig_ctl, g.trig_current, g.resolving), (0, None, None, 0));
    assert!(g.stack.is_empty() && g.probe_wins.is_empty() && !g.trig_probe);
    install(&mut g, "Sol Ring", two);
    let t = upkeep(&g, m);
    queue_triggers(&mut g, vec![t]).unwrap();
    assert_eq!(SEEN.with(|s| s.borrow().clone()), vec![(P0, 0), (P0, 1)]);
}

fn rng_before(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let _ = g.rng.next_u64();
    g.player_mut(P0).stat("rng_hook", 1);
    if trigger_window(g, P0, Some(src), "consume a random draw", None)? {
        let n = (g.rng.next_u64() % 100) as i64;
        g.player_mut(P0).stat("random_effect", n);
        sim_core::glog!(g, "effect {n}");
    }
    Ok(())
}

/// Across a sequence, stack probes restore the RNG's position and all report keys without duplicating real log lines.
#[test]
fn restored_rng_reproduces_the_no_response_sequence_for_many_seeds() {
    for seed in 1..=40 {
        let mut fast = game(false);
        fast.rng = sim_core::rng::Rng::named(&format!("adv-2a1:{seed}"));
        install(&mut fast, "Sol Ring", rng_before);
        let m = perm(&mut fast, P0, "Sol Ring");
        fast.log = Some(vec![]);
        fast.probe_audit = None;
        let mut stack = fast.clone();
        stack.force_stack_path = true;
        for _ in 0..12 {
            let t = upkeep(&fast, m);
            queue_triggers(&mut fast, vec![t.clone()]).unwrap();
            queue_triggers(&mut stack, vec![t]).unwrap();
        }
        assert_eq!(fast.players, stack.players, "seed={seed}");
        assert_eq!(fast.perms, stack.perms, "seed={seed}");
        assert_eq!(fast.rng, stack.rng, "seed={seed}");
        assert_eq!(fast.log, stack.log, "seed={seed}");
    }
}

/// A bounded timing sample of the first-hook path and flagged-probe path. No machine-dependent timing assertion.
#[test]
fn no_response_path_bounded_timing_sample() {
    for flagged in [false, true] {
        let mut g = game(false);
        g.probe_audit = None;
        install(&mut g, "Sol Ring", two);
        if flagged {
            let c = Arc::get_mut(&mut g.registry).unwrap().card(&g.db, "Sol Ring").unwrap();
            *c = c.checks_on_trigger(Event::Upkeep);
        }
        let a = perm(&mut g, P0, "Sol Ring");
        let b = perm(&mut g, P0, "Sol Ring");
        let ts = vec![upkeep(&g, a), upkeep(&g, b)];
        let started = std::time::Instant::now();
        for _ in 0..20_000 {
            queue_triggers(&mut g, ts.clone()).unwrap();
        }
        eprintln!("20,000 two-hook fast batches, flagged={flagged}: {:?}", started.elapsed());
        assert_eq!(SEEN.with(|s| s.borrow().len()), 80_000);
        assert_eq!(g.stack_pushes, 0);
        assert_eq!(g.resolving, 0);
    }
}
