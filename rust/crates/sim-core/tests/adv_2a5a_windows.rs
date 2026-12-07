//! Isolated engine contracts: push ordering, copies, legality, and probe isolation. No engine mutations.
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use sim_core::engine::stack::{self, flush_triggers, queue_triggers, target_window, trigger_window};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
thread_local! {
    static HITS: RefCell<Vec<PermId>> = const { RefCell::new(vec![]) };
    static ALTER: RefCell<Option<Box<dyn Fn(&mut Game)>>> = RefCell::new(None);
}
fn put(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c = card(g, name);
    let m = g.new_perm(p, Some(c), "", 0, 0);
    g.perm_mut(m).on_bf = true;
    g.player_mut(p).perms.push(m);
    m
}
fn targeted(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let p = sim_core::engine::hooks::trigger_controller(g, src);
    let filter = |g: &Game, m: PermId| g.perm(m).owner != p;
    let cands = |g: &Game| choice::perms_where(g, p, Some(src), &filter);
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(m) if choice::perm_legal(g, p, Some(src), m, &filter));
    let slot = Slot::one("fixture target", &cands, &legal);
    let ai = |g: &Game| cands(g).first().copied().map(TrigChoice::of);
    if let Some(ch) = target_window(g, p, Some(src), "targeted fixture", None, &Spec::single(&slot), &ai)? {
        HITS.with(|x| x.borrow_mut().push(ch.perm(0).unwrap()));
    }
    Ok(())
}
fn alter(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if trigger_window(g, P1, Some(src), "alter fixture", None)? {
        ALTER.with(|x| {
            if let Some(f) = x.borrow().as_ref() {
                f(g);
            }
        });
    }
    Ok(())
}
fn setup(stack: bool, full: bool) -> Game {
    HITS.with(|x| x.borrow_mut().clear());
    let mut g = table(&["gix", "sheoldred", "emet_selch"]);
    for q in &mut g.players {
        q.hand.clear();
    }
    g.active = Some(P0);
    g.force_stack_path = stack;
    g.ttgt_full = full;
    g.probe_audit = Some(Default::default());
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    for name in ["Sol Ring", "Arcane Signet"] {
        let c = r.card(&g.db, name).unwrap();
        c.end_step = Some(targeted);
        *c = c.push_choice(Event::EndStep);
    }
    r.card(&g.db, "Mind Stone").unwrap().end_step = Some(alter);
    g.registry = Arc::new(r);
    g
}
fn hook(g: &Game, src: PermId) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event: Event::EndStep, call: Call::Player { p: P0 } })
}
fn run(g: &mut Game, src: PermId, f: impl Fn(&mut Game) + 'static) {
    let other = put(g, P1, "Mind Stone");
    ALTER.with(|x| *x.borrow_mut() = Some(Box::new(f)));
    let ts = vec![hook(g, src), hook(g, other)];
    queue_triggers(g, ts).unwrap();
    flush_triggers(g).unwrap();
    ALTER.with(|x| *x.borrow_mut() = None);
}

// CR 608.2b, and the explicitly retained legacy path: strict paths fizzle; legacy chooses what remains.
#[test]
fn blink_and_control_change_are_rechecked_on_both_strict_paths() {
    for (stack, full) in [(true, false), (true, true), (false, true), (false, false)] {
        for blink in [true, false] {
            let mut g = setup(stack, full);
            let src = put(&mut g, P0, "Sol Ring");
            let victim = put(&mut g, P1, "Wayfarer's Bauble");
            let backup = put(&mut g, P1, "Wayfarer's Bauble");
            run(&mut g, src, move |g| {
                if blink {
                    sim_core::engine::zones::leave(g, victim).unwrap();
                    put(g, P1, "Wayfarer's Bauble"); // new PermId, not the original
                } else {
                    sim_core::engine::control::gain_control(
                        g,
                        P0,
                        victim,
                        sim_core::engine::control::Duration::Permanent,
                    );
                }
            });
            let hits = HITS.with(|x| x.borrow().clone());
            if stack || full {
                assert!(hits.is_empty(), "stack={stack} full={full} blink={blink}: {hits:?}");
                assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
            } else {
                assert_eq!(hits, vec![backup], "legacy chooses at resolution");
                assert_eq!(g.probe_audit.as_ref().unwrap().choose_passes, 0);
            }
        }
    }
}
#[test]
fn permanent_mirror_retarget_is_honored_on_the_original() {
    let mut g = setup(true, false);
    let src = put(&mut g, P0, "Sol Ring");
    let old = put(&mut g, P1, "Wayfarer's Bauble");
    let new = put(&mut g, P1, "Wayfarer's Bauble");
    run(&mut g, src, move |g| {
        let s = g.stack.iter_mut().find(|s| s.ctx.source == Some(src)).unwrap();
        assert_eq!(s.ctx.target, Some(old));
        s.ctx.target = Some(new);
    });
    assert_eq!(HITS.with(|x| x.borrow().clone()), vec![new]);
}
#[test]
#[ignore = "BUG: copy uses stale Trigger.choice after the original stack mirror is retargeted (CR 707.10)"]
fn copy_after_permanent_mirror_retarget_keeps_the_changed_target() {
    let mut g = setup(true, false);
    let src = put(&mut g, P0, "Sol Ring");
    let old = put(&mut g, P1, "Wayfarer's Bauble");
    let new = put(&mut g, P1, "Wayfarer's Bauble");
    run(&mut g, src, move |g| {
        let s = g.stack.iter_mut().find(|s| s.ctx.source == Some(src)).unwrap();
        assert_eq!(s.ctx.target, Some(old));
        s.ctx.target = Some(new);
        let id = s.id;
        stack::copy_trigger(g, P0, id).unwrap();
    });
    assert_eq!(HITS.with(|x| x.borrow().clone()), vec![new, new], "CR 707.10 copies current targets");
}

struct OrderSpy(Mutex<Vec<(String, bool, bool)>>);
impl Human for OrderSpy {
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn live(&self) -> bool {
        true
    }
    fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
        self.0.lock().unwrap().push((r.prompt.clone(), g.trig_probe, g.trig_choosing));
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
    }
}
#[test]
fn ordering_precedes_choose_and_no_prompt_comes_from_the_existence_probe() {
    let mut g = setup(true, false);
    let a = put(&mut g, P0, "Sol Ring");
    let b = put(&mut g, P0, "Arcane Signet");
    put(&mut g, P1, "Wayfarer's Bauble");
    let spy = Arc::new(OrderSpy(Mutex::new(vec![])));
    g.humans.add(P0, spy.clone());
    let ts = vec![hook(&g, a), hook(&g, b)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    let seen = spy.0.lock().unwrap();
    assert!(seen[0].0.contains("which resolves first"), "{seen:?}");
    let picks: Vec<_> = seen.iter().filter(|x| x.0 == "fixture target").collect();
    assert_eq!(picks.len(), 2, "{seen:?}");
    assert!(picks.iter().all(|x| x.1 && x.2), "choices are made only in the choose pass");
    assert!(seen.iter().all(|x| !x.1 || x.2), "an existence probe never asks");
    assert!(g.probe_audit.as_ref().unwrap().prompt_in_probe.is_empty());
}

// A deliberately impure choose-probe fixture tests the engine's documented containment: stats/RNG restoration,
// deferred nested triggers, and queue truncation. It must not execute the fake nested trigger.
fn noisy_choose(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if g.trig_choosing {
        assert!(g.resolving > 0, "a choose pass is inside a probe's resolution scope");
        g.player_mut(p).stat("adv_probe_noise", 1);
        g.rng.next_u64();
        let t = hook(g, src);
        queue_triggers(g, vec![t])?;
    }
    targeted(g, src, p)
}
#[test]
fn choose_probe_restores_stats_rng_queue_and_resolution_scope() {
    let mut g = setup(true, false);
    let r = Arc::get_mut(&mut g.registry).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().end_step = Some(noisy_choose);
    let src = put(&mut g, P0, "Sol Ring");
    let target = put(&mut g, P1, "Wayfarer's Bauble");
    let rng = g.rng.clone();
    let stats = g.player(P0).stats.clone();
    let ts = vec![hook(&g, src)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(HITS.with(|x| x.borrow().clone()), vec![target]);
    assert_eq!(g.rng, rng);
    assert_eq!(g.player(P0).stats, stats);
    assert_eq!(g.resolving, 0);
    assert!(g.trig_queue.is_empty() && g.trig_pending.is_empty() && g.trig_choice.is_none());
    assert!(!g.trig_probe && !g.trig_choosing);
    assert!(g.probe_audit.as_ref().unwrap().impure.iter().any(|s| s.contains("trigger queue")));
}

fn two_abilities(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let p = sim_core::engine::hooks::trigger_controller(g, src);
    for ab in 0..2 {
        // ability 0 has no target; ability 1 has one. CR 603.3d must remove only ability 0.
        let filter = |g: &Game, m: PermId| ab == 1 && g.perm(m).owner == P1;
        let cands = |g: &Game| choice::perms_where(g, p, Some(src), &filter);
        let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(m) if choice::perm_legal(g, p, Some(src), m, &filter));
        let slot = Slot::one("ability target", &cands, &legal);
        let ai = |g: &Game| cands(g).first().copied().map(TrigChoice::of);
        if let Some(ch) =
            stack::ability_target_window(g, p, Some(src), ab, "an ability", None, &Spec::single(&slot), &ai)?
        {
            HITS.with(|x| x.borrow_mut().push(ch.perm(0).unwrap()));
        }
    }
    Ok(())
}
#[test]
fn per_ability_existence_drops_only_the_ability_with_no_legal_target() {
    let mut g = setup(true, false);
    let r = Arc::get_mut(&mut g.registry).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().end_step = Some(two_abilities);
    let src = put(&mut g, P0, "Sol Ring");
    let target = put(&mut g, P1, "Wayfarer's Bauble");
    let ts = vec![hook(&g, src)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(HITS.with(|x| x.borrow().clone()), vec![target]);
    assert_eq!(g.probe_audit.as_ref().unwrap().choose_passes, 1);
    assert!(g.probe_audit.as_ref().unwrap().late_choice.is_empty());
}
