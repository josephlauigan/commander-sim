//! Step 2a-5a (T-tgt core): a triggered ability with targets or modes chooses them as it goes on the stack and checks
//! them again as it resolves (CR 601.2c, 603.3c, 603.3d, 608.2b). Fixture hooks on `Sol Ring`, `Mind Stone`, `Arcane
//! Signet` and `Wayfarer's Bauble` stand in for cards, so each rule has one test; the real cards are in
//! `ttgt_core_cards`. Each test names the mutation it kills.
use sim_core::control::Answer;
use sim_core::engine::choice::{self, Modes, Slot, Spec, Tgt, TrigChoice};
use sim_core::engine::stack::{copy_trigger, flush_triggers, queue_triggers, target_window};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

thread_local! {
    /// the target each fixture resolution used
    static HIT: RefCell<Vec<PermId>> = const { RefCell::new(Vec::new()) };
    /// what the AI was asked to pick (it picks the n-th candidate, n counting up, so a re-choice shows)
    static PICKS: RefCell<usize> = const { RefCell::new(0) };
    /// the fixture's modes seen as it resolved
    static MODES: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn opp_perm(g: &Game, m: PermId) -> bool {
    g.perm(m).owner == P1 && g.perm(m).on_bf
}

/// "destroy-ish target permanent an opponent controls": the AI picks the lowest id
fn targeted(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    let cands = |g: &Game| choice::perms_where(g, o, Some(src), &|g, m| opp_perm(g, m));
    let legal =
        |g: &Game, t: Tgt| matches!(t, Tgt::Perm(m) if choice::perm_legal(g, o, Some(src), m, &|g, m| opp_perm(g, m)));
    let slot = Slot::one("fixture: which permanent?", &cands, &legal);
    let ai = |g: &Game| -> Option<TrigChoice> {
        let cs: Vec<PermId> =
            cands(g).into_iter().filter_map(|t| if let Tgt::Perm(m) = t { Some(m) } else { None }).collect();
        let k = PICKS.with(|p| {
            let k = *p.borrow();
            *p.borrow_mut() += 1;
            k
        });
        cs.get(k % cs.len().max(1)).copied().map(TrigChoice::of_perm)
    };
    if let Some(ch) = target_window(g, o, Some(src), "fixture: target permanent", None, &Spec::single(&slot), &ai)?
        && let Some(m) = ch.perm(0)
    {
        HIT.with(|h| h.borrow_mut().push(m));
    }
    Ok(())
}

/// the AI always picks the lowest id (no counter)
fn targeted_first(g: &mut Game, src: Src, p: PlayerId) -> Res {
    PICKS.with(|c| *c.borrow_mut() = 0);
    targeted(g, src, p)
}

/// kills the lowest-id permanent of P1's (a trigger P1 controls: it resolves before P0's, APNAP)
fn killer(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    if sim_core::engine::stack::trigger_window(g, o, Some(src), "fixture: destroy the first", None)?
        && let Some(m) = g.player(P1).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).owner == P1).min()
    {
        sim_core::engine::removal::apply_removal(g, Some(o), m, "destroy", None)?;
    }
    Ok(())
}

/// choose any of two modes (0 and 1); the AI chooses what `MODE_AI` says
fn modal(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    let modes = Modes { labels: &["mode a", "mode b"], min: 0, max: 2, each: "" };
    let ai = |g: &Game| Some(TrigChoice::with_modes(g.player(P0).life as u32 & 3));
    let spec = Spec::modal(modes, &[]);
    if let Some(ch) = target_window(g, o, Some(src), "fixture: modal", None, &spec, &ai)? {
        MODES.with(|m| m.borrow_mut().push(ch.modes));
    }
    Ok(())
}

fn hook(g: &Game, src: PermId, e: Event) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event: e, call: Call::Player { p: P0 } })
}

/// a table with the fixture hooks registered: Sol Ring (targeted), Mind Stone (killer), Arcane Signet (modal)
fn fixture(stack: bool, full: bool, first: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g.force_stack_path = stack;
    g.ttgt_full = full;
    g.active = Some(P0);
    g.probe_audit = Some(Default::default());
    HIT.with(|h| h.borrow_mut().clear());
    MODES.with(|h| h.borrow_mut().clear());
    PICKS.with(|c| *c.borrow_mut() = 0);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let t: fn(&mut Game, Src, PlayerId) -> Res = if first { targeted_first } else { targeted };
    r.card(&g.db, "Sol Ring").unwrap().end_step = Some(t);
    r.card(&g.db, "Mind Stone").unwrap().end_step = Some(killer);
    r.card(&g.db, "Arcane Signet").unwrap().end_step = Some(modal);
    for n in ["Sol Ring", "Arcane Signet"] {
        let c = r.card(&g.db, n).unwrap();
        *c = c.push_choice(Event::EndStep);
    }
    g.registry = Arc::new(r);
    g
}

/// P1 holds two permanents, `a` the lower id (the AI's first pick, the killer's victim)
fn two_targets(g: &mut Game) -> (PermId, PermId) {
    let a = perm(g, P1, "Wayfarer's Bauble");
    let b = perm(g, P1, "Wayfarer's Bauble");
    (a, b)
}

/// CR 608.2b: the target chosen as the trigger went on the stack is gone when it resolves: it fizzles, and the ability
/// does not pick another. The stack path and the no-response path with the flag on. Kills "case 3 skips the recheck"
/// and "case 3 chooses again".
#[test]
fn a_target_destroyed_earlier_in_the_batch_makes_the_trigger_fizzle_on_both_paths() {
    for (stack, full) in [(true, false), (true, true), (false, true)] {
        let mut g = fixture(stack, full, true);
        let (a, _b) = two_targets(&mut g);
        let ring = perm(&mut g, P0, "Sol Ring");
        let stone = perm(&mut g, P1, "Mind Stone");
        // Mind Stone's trigger (P1's, the non-active player's) resolves first and destroys `a`
        let ts = vec![hook(&g, ring, Event::EndStep), hook(&g, stone, Event::EndStep)];
        queue_triggers(&mut g, ts).unwrap();
        flush_triggers(&mut g).unwrap();
        assert!(!g.perm(a).on_bf, "stack={stack} full={full}: the killer ran");
        assert!(
            HIT.with(|h| h.borrow().is_empty()),
            "stack={stack} full={full}: the targeted ability fizzled: {:?}",
            HIT.with(|h| h.borrow().clone())
        );
    }
}

/// The unchanged legacy: with the flag off the no-response path chooses as the trigger resolves, so it takes the
/// permanent still there (the other one). Kills "`triggered_now` chooses with the flag off".
#[test]
fn with_the_flag_off_the_no_response_path_chooses_as_it_resolves() {
    let mut g = fixture(false, false, true);
    let (a, b) = two_targets(&mut g);
    let ring = perm(&mut g, P0, "Sol Ring");
    let stone = perm(&mut g, P1, "Mind Stone");
    let ts = vec![hook(&g, ring, Event::EndStep), hook(&g, stone, Event::EndStep)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    assert!(!g.perm(a).on_bf);
    assert_eq!(HIT.with(|h| h.borrow().clone()), vec![b], "chosen as it resolved, from what was left");
}

/// The flag on, no response, nothing in the way: the target is chosen at the push and used at resolution.
#[test]
fn with_the_flag_on_the_target_chosen_at_the_push_is_the_one_used() {
    for stack in [false, true] {
        let mut g = fixture(stack, true, true);
        let (a, _b) = two_targets(&mut g);
        let ring = perm(&mut g, P0, "Sol Ring");
        let ts = vec![hook(&g, ring, Event::EndStep)];
        queue_triggers(&mut g, ts).unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(HIT.with(|h| h.borrow().clone()), vec![a], "stack={stack}");
    }
}

/// CR 603.3d: a required target with no legal choice: the trigger is not put on the stack (its hook never runs past the
/// window). Kills "the existence probe pushes anyway".
#[test]
fn a_required_target_with_no_legal_choice_is_not_put_on_the_stack() {
    for stack in [false, true] {
        let mut g = fixture(stack, true, true);
        let ring = perm(&mut g, P0, "Sol Ring"); // P1 has no permanents to name
        let ts = vec![hook(&g, ring, Event::EndStep)];
        queue_triggers(&mut g, ts).unwrap();
        flush_triggers(&mut g).unwrap();
        assert!(HIT.with(|h| h.borrow().is_empty()), "stack={stack}");
        assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 0, "stack={stack}: it was never on the stack to fizzle");
    }
}

/// CR 707.10: a copy of a triggered ability keeps the original's targets. The copier is P1's trigger (it resolves
/// first) and copies P0's targeted trigger beneath it. Kills "`run_copy` clears the choice".
fn copier(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    if sim_core::engine::stack::trigger_window(g, o, Some(src), "fixture: copy the trigger", None)? {
        let id = g.stack.iter().rev().find(|s| s.controller == P0 && s.ctx.trigger.is_some()).map(|s| s.id);
        if let Some(id) = id {
            copy_trigger(g, o, id)?;
        }
    }
    Ok(())
}

#[test]
fn a_copy_of_a_targeted_trigger_keeps_its_target() {
    let mut g = fixture(true, true, false);
    for _ in 0..5 {
        perm(&mut g, P1, "Wayfarer's Bauble");
    }
    let ring = perm(&mut g, P0, "Sol Ring");
    let stone = perm(&mut g, P1, "Mind Stone");
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().end_step = Some(targeted);
    r.card(&g.db, "Mind Stone").unwrap().end_step = Some(copier);
    let c = r.card(&g.db, "Sol Ring").unwrap();
    *c = c.push_choice(Event::EndStep);
    g.registry = Arc::new(r);
    let ts = vec![hook(&g, ring, Event::EndStep), hook(&g, stone, Event::EndStep)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    let hit = HIT.with(|h| h.borrow().clone());
    assert_eq!(hit.len(), 2, "the original and its copy resolved: {hit:?}");
    assert_eq!(hit[0], hit[1], "the copy has the original's target");
}

/// CR 603.3c: a modal trigger with no mode chosen is removed from the stack. Kills "zero modes still pushed".
#[test]
fn a_modal_trigger_with_no_mode_chosen_is_not_put_on_the_stack() {
    for stack in [false, true] {
        let mut g = fixture(stack, true, true);
        g.player_mut(P0).life = 40; // 40 & 3 = 0: the AI chooses no mode
        let sig = perm(&mut g, P0, "Arcane Signet");
        let ts = vec![hook(&g, sig, Event::EndStep)];
        queue_triggers(&mut g, ts).unwrap();
        flush_triggers(&mut g).unwrap();
        assert!(MODES.with(|m| m.borrow().is_empty()), "stack={stack}: a trigger with no mode did not resolve");
    }
}

#[test]
fn a_modal_trigger_keeps_the_modes_chosen_at_the_push() {
    for stack in [false, true] {
        let mut g = fixture(stack, true, true);
        g.player_mut(P0).life = 39; // 39 & 3 = 3: both modes
        let sig = perm(&mut g, P0, "Arcane Signet");
        let ts = vec![hook(&g, sig, Event::EndStep)];
        queue_triggers(&mut g, ts).unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(MODES.with(|m| m.borrow().clone()), vec![3], "stack={stack}");
    }
}

/// A person chooses at the push, once: the resolution asks nothing more (CR 601.2c). Kills "case 3 asks a person again"
/// and "the `choose` guard ignores `trig_choosing`" (the choose pass would take the AI's pick, the script's answer
/// unused).
#[test]
fn a_person_chooses_the_target_at_the_push_and_is_not_asked_again() {
    let mut g = fixture(true, true, true);
    let (_a, b) = two_targets(&mut g);
    let ring = perm(&mut g, P0, "Sol Ring");
    let h = Arc::new(ScriptHuman::from_fn(|r| match &*r.kind {
        "target" => Answer::Pick(1),
        "priority" => Answer::Action(serde_json::json!({"do": "pass"})),
        _ => Answer::Pick(0),
    }));
    g.humans.add(P0, h.clone());
    let ts = vec![hook(&g, ring, Event::EndStep)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(h.asked_kind("target").len(), 1, "asked once, at the push");
    assert_eq!(HIT.with(|h| h.borrow().clone()), vec![b], "the person's second choice");
}

/// A responder sees the person's choice on the stack item before it resolves: the question was asked at the push, not
/// as the trigger resolved. Kills "the `choose` guard ignores `trig_choosing`" (the person's question is then deferred
/// to the resolution and the item shows no target).
struct Spy(std::sync::Mutex<Vec<Option<PermId>>>);
impl sim_core::control::Human for Spy {
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn live(&self) -> bool {
        true
    }
    fn ask(&self, g: &Game, _: PlayerId, r: sim_core::control::Request) -> Answer {
        if &*r.kind == "priority" {
            if let Some(it) = g.stack.iter().find(|s| s.ctx.trigger.is_some()) {
                self.0.lock().unwrap().push(it.ctx.target);
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }
}

#[test]
fn a_responder_sees_the_target_the_person_chose_at_the_push() {
    let mut g = fixture(true, true, true);
    let (_a, b) = two_targets(&mut g);
    let ring = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Llanowar Elves"); // something for the responder's Swords: without it there is no stop
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(|r| match &*r.kind {
            "target" => Answer::Pick(1),
            "priority" => Answer::Action(serde_json::json!({"do": "pass"})),
            _ => Answer::Pick(0),
        })),
    );
    let spy = Arc::new(Spy(Default::default()));
    hand(&mut g, P1, &["Swords to Plowshares"]);
    g.player_mut(P1).mana.add(sim_core::engine::pool::Kind::of_letter('W'), 1);
    g.humans.add(P1, spy.clone());
    let ts = vec![hook(&g, ring, Event::EndStep)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    let seen = spy.0.lock().unwrap().clone();
    assert!(!seen.is_empty(), "the responder had priority with the trigger on the stack");
    assert!(seen.iter().all(|t| *t == Some(b)), "{seen:?}: the item shows the person's choice");
}

/// the legality helper: phased out, gone, or hexproof against the controller are not legal targets. Kills `perm_legal`
/// dropping the phased-out test.
#[test]
fn perm_legal_excludes_the_phased_out_and_the_gone() {
    let mut g = fixture(true, true, true);
    let (a, b) = two_targets(&mut g);
    let any = |_: &Game, _: PermId| true;
    assert!(choice::perm_legal(&g, P0, None, a, &any));
    g.perm_mut(a).phased = true;
    assert!(!choice::perm_legal(&g, P0, None, a, &any), "phased out");
    g.perm_mut(b).on_bf = false;
    assert!(!choice::perm_legal(&g, P0, None, b, &any), "left the battlefield");
    let cands = choice::perms_where(&g, P0, None, &|g, m| opp_perm(g, m));
    assert!(cands.is_empty(), "{cands:?}");
    // the controller's own permanent too: nothing else keeps a phased-out one from being named
    let own = perm(&mut g, P0, "Sol Ring");
    assert!(choice::perm_legal(&g, P0, None, own, &any));
    g.perm_mut(own).phased = true;
    assert!(!choice::perm_legal(&g, P0, None, own, &any), "its own, phased out");
}
