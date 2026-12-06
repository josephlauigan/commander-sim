//! PR4: the order and the guards of simultaneous triggers on the no-response path (the "fast path" of
//! `stack::resolve_batch`, taken when nobody could respond), against the stack path (a person seated, or a player who
//! could respond).
//!
//! - T7 (CR 603.3b, 101.4): the active player puts their triggers on the stack first, then each other player in turn
//!   order, so they resolve in the reverse order: the last seat first, the active player last. The fast path does the
//!   same for the controllers' groups. Inside one controller's group the fast path keeps queue order (the stack path
//!   resolves it in reverse queue order; the controller chooses, CR 603.3b, and the AI's choice differs: ticket T7b).
//! - T6 (CR 603.4): whether a triggered ability triggers is decided when the trigger event happens, so a hook's
//!   pre-window guard is read for every trigger of the batch before the first one resolves, as the stack path does.
//!   The trigger that resolves first is never probed, nor a lone trigger.
//!
//! The fixtures sit on Wall of Omens and Sol Ring (cards with no upkeep rules) and write to thread-local logs. "Both
//! paths": once with no person and nobody who could respond (fast), and once with an Azorius Guildmage on a seat that
//! has no mana, so that `abilities_answered` holds and nobody can answer (stack).

use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::stack::{abilities_answered, trigger_window};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, PlayerFn, Src};
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const WALL: &str = "Wall of Omens";
const RING: &str = "Sol Ring";
const SIGNET: &str = "Arcane Signet";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static FLAG: Cell<bool> = const { Cell::new(false) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn reset() {
    LOG.with(|l| l.borrow_mut().clear());
    FLAG.with(|f| f.set(false));
}

fn owner(g: &Game, src: Src) -> PlayerId {
    g.perm(src).owner
}

/// the hooks with the probe's calls counted: a call made while `trig_probe` is set logs `probe <name>`
fn count_hook(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    if g.trig_probe {
        log(format!("probe {}", g.perm(src).name));
    }
    if trigger_window(g, o, Some(src), "fixture: count", None)? {
        log(format!("run {}", g.perm(src).name));
    }
    Ok(())
}

/// A: raises the flag after its window
fn raiser(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "fixture: raise the flag", None)? {
        FLAG.with(|f| f.set(true));
        log("acted A".into());
    }
    Ok(())
}

/// A: lowers the flag after its window
fn lowerer(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "fixture: lower the flag", None)? {
        FLAG.with(|f| f.set(false));
        log("acted A".into());
    }
    Ok(())
}

/// B: its guard, read before its window, needs the flag
fn reader(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    if !FLAG.with(Cell::get) {
        return Ok(());
    }
    if trigger_window(g, o, Some(src), "fixture: needs the flag", None)? {
        log("acted B".into());
    }
    Ok(())
}

/// C: no guard
fn plain(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "fixture: no guard", None)? {
        log("acted C".into());
    }
    Ok(())
}

/// `flag`: the hook is marked `checks_on_trigger` (it has an intervening "if"), so the no-response path probes it
fn install(g: &mut Game, name: &str, f: PlayerFn, late: bool, flag: bool) {
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    set(&mut r, g, name, f, late, flag);
    g.registry = Arc::new(r);
}

fn set(r: &mut sim_core::hooks::Registry, g: &Game, name: &str, f: PlayerFn, late: bool, flag: bool) {
    let c = r.card(&g.db, name).unwrap();
    c.upkeep = Some(f);
    if late {
        *c = c.late(Event::Upkeep);
    }
    if flag {
        *c = c.checks_on_trigger(Event::Upkeep);
    }
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// a table of `n` seats; the stack path gets a Guildmage on the last seat (no mana: nobody can respond)
fn table_n(n: usize, stack: bool) -> Game {
    let keys = ["gix", "sheoldred", "emet_selch", "trostani"];
    let mut g = table(&keys[..n]);
    if stack {
        perm(&mut g, PlayerId((n - 1) as u8), "Azorius Guildmage");
        assert!(abilities_answered(&g, None));
    } else {
        assert!(!abilities_answered(&g, None));
    }
    g
}

fn upkeep(g: &mut Game, active: PlayerId) {
    g.active = Some(active);
    fire_trigger(g, Event::Upkeep, Call::Player { p: active }).unwrap();
}

#[test]
fn a_lone_trigger_and_the_first_to_resolve_are_never_probed() {
    // one trigger: no probe
    reset();
    let mut g = table_n(3, false);
    install(&mut g, WALL, count_hook, false, true);
    perm(&mut g, P1, WALL);
    upkeep(&mut g, P0);
    assert_eq!(logged(), strs(&["run Wall of Omens"]));

    // three controllers: the two that do not resolve first are probed, and the first to resolve is not
    reset();
    let mut g = table_n(3, false);
    install(&mut g, WALL, count_hook, false, true);
    for p in [P0, P1, P2] {
        perm(&mut g, p, WALL);
    }
    upkeep(&mut g, P0);
    let l = logged();
    // both probes come before the first of the three resolves
    assert_eq!(
        l,
        strs(&[
            "probe Wall of Omens",
            "probe Wall of Omens",
            "run Wall of Omens",
            "run Wall of Omens",
            "run Wall of Omens"
        ])
    );

    // a late trigger queued first resolves after the plain one of its controller: the plain one resolves first and is not
    // probed, the late one is
    reset();
    let mut g = table_n(3, false);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    set(&mut r, &g, WALL, count_hook, false, true);
    set(&mut r, &g, RING, count_hook, true, true);
    g.registry = Arc::new(r);
    perm(&mut g, P1, RING); // queued first, late
    perm(&mut g, P1, WALL);
    upkeep(&mut g, P0);
    assert_eq!(logged(), strs(&["probe Sol Ring", "run Wall of Omens", "run Sol Ring"]));
}

/// one controller's group of A (Sol Ring), C (Arcane Signet) and B (Wall of Omens), queued in that order, so that B is the
/// last probe; it resolves in queue order on the fast path
fn group_run(flag_at_start: bool, a: PlayerFn, b: PlayerFn) -> Vec<String> {
    reset();
    FLAG.with(|f| f.set(flag_at_start));
    let mut g = table_n(3, false);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    set(&mut r, &g, RING, a, false, true);
    set(&mut r, &g, WALL, b, false, true);
    set(&mut r, &g, SIGNET, plain, false, true);
    g.registry = Arc::new(r);
    for n in [RING, SIGNET, WALL] {
        perm(&mut g, P1, n);
    }
    upkeep(&mut g, P0);
    logged()
}

#[test]
fn fast_path_drops_a_trigger_whose_guard_failed_before_the_batch_resolved() {
    // A raises the flag; B's guard needs it. The flag was down when the batch began, so B never triggered (CR 603.4),
    // though the flag is up when its turn comes. C has no guard and acts.
    assert_eq!(group_run(false, raiser, reader), strs(&["acted A", "acted C"]));
}

#[test]
fn fast_path_rechecks_a_trigger_whose_guard_held_at_the_start() {
    // The flag is up when the batch begins: B triggers. A lowers it; B's guard is read again as it resolves and fails, so
    // B does nothing (the probe adds no effect). C, whose guard held throughout, acts.
    assert_eq!(group_run(true, lowerer, reader), strs(&["acted A", "acted C"]));
    // and with the flag up throughout, B acts too
    assert_eq!(group_run(true, raiser, reader), strs(&["acted A", "acted C", "acted B"]));
}

#[test]
fn fast_path_never_probes_an_unflagged_hook() {
    // CR 603.4: only an intervening "if" is read when a trigger triggers. A hook not marked `checks_on_trigger` is never
    // probed on the no-response path: three controllers, three runs, no probe.
    reset();
    let mut g = table_n(3, false);
    install(&mut g, WALL, count_hook, false, false);
    for p in [P0, P1, P2] {
        perm(&mut g, p, WALL);
    }
    upkeep(&mut g, P0);
    assert_eq!(logged(), strs(&["run Wall of Omens", "run Wall of Omens", "run Wall of Omens"]));
}

#[test]
fn stack_path_still_probes_every_hook() {
    // The stack path (a player who could respond) probes every hook whatever `checks_on_trigger` says (ticket T6s): the
    // same table, unflagged, on the stack path logs three probes.
    reset();
    let mut g = table_n(3, true);
    install(&mut g, WALL, count_hook, false, false);
    for p in [P0, P1, P2] {
        perm(&mut g, p, WALL);
    }
    upkeep(&mut g, P0);
    let probes = logged().iter().filter(|l| l.starts_with("probe ")).count();
    assert_eq!(probes, 3, "{:?}", logged());
}

// ====================================================================== probe-safe hooks
const HORN: &str = "Herald's Horn";
const HERO: &str = "Thor, Asgard's Avenger";

/// the fixture: as it resolves, a Hero card goes on top of its controller's library
fn hero_on_top(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "fixture: a Hero on top", None)? {
        let hero = card(g, HERO);
        g.player_mut(o).library.push(hero);
    }
    Ok(())
}

#[test]
fn heralds_horn_looks_at_the_top_card_as_it_resolves() {
    // Oracle: "At the beginning of your upkeep, look at the top card of your library. If it's a creature card of the
    // chosen type, you may reveal it and put it into your hand." The ability exists at every one of its owner's upkeeps;
    // the top card is looked at as it resolves, so a Hero an earlier trigger of the same upkeep put on top is taken.
    for stack in [false, true] {
        reset();
        let mut g = table_n(2, stack);
        install(&mut g, WALL, hero_on_top, false, true);
        let hero = card(&g, HERO);
        assert!(g.db.get(hero).creature && g.db.get(hero).has_subtype("hero"));
        // a group resolves in queue order on the fast path and in reverse on the stack path: the Wall goes first in both
        let order = if stack { [HORN, WALL] } else { [WALL, HORN] };
        let mut horn = None;
        for n in order {
            let m = perm(&mut g, P0, n);
            if n == HORN {
                horn = Some(m);
            }
        }
        g.perm_mut(horn.unwrap()).data.set(sim_core::state::DataKey::Ctype, sim_core::state::Val::Str("hero"));
        let island = card(&g, "Island");
        g.player_mut(P0).library.push(island); // a card that is no Hero on top as the upkeep begins
        upkeep(&mut g, P0);
        assert!(g.player(P0).hand.contains(&hero), "stack={stack}: the Hero put on top is taken as the Horn resolves");
        assert_eq!(g.player(P0).library.last(), Some(&island), "stack={stack}");
    }
}

const AJANI: &str = "Ajani Fells the Godsire";

#[test]
fn a_saga_probed_in_its_upkeep_batch_adds_one_lore_counter() {
    // Ajani Fells the Godsire is second in its controller's upkeep batch, so it is probed first (both paths): the probe is a
    // run up to the trigger window and must not add a lore counter. One counter makes chapter II (a 2/1 Cat Warrior); two
    // would skip it and sacrifice the Saga at chapter III.
    for stack in [false, true] {
        reset();
        let mut g = table_n(2, stack);
        install(&mut g, WALL, plain, false, true);
        perm(&mut g, P0, WALL);
        let saga = perm(&mut g, P0, AJANI);
        let lore = |g: &Game| g.perm(saga).data.int(sim_core::state::DataKey::Lore);
        assert_eq!(lore(&g), 1);
        upkeep(&mut g, P0);
        assert_eq!(lore(&g), 2, "stack={stack}");
        assert!(g.perm(saga).on_bf, "chapter II, not III: it is still there");
        let tokens = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).on_bf).count();
        assert_eq!(tokens, 1, "stack={stack}: the 2/1 Cat Warrior of chapter II");
    }
}

/// an enters trigger with a window and nothing else
fn etb_window(g: &mut Game, src: Src, _p: PlayerId, _m: sim_core::ids::PermId) -> Res {
    let o = owner(g, src);
    trigger_window(g, o, Some(src), "fixture: enters", None)?;
    Ok(())
}

#[test]
fn summon_bahamut_counts_its_enters_statistic_once() {
    // the hook counted "bahamut_enters" before its window, so a probe counted it too and urdragon's report showed it twice.
    // A Wall of Omens whose enters trigger goes first in the batch makes Bahamut's the second, probed one on the fast path.
    for stack in [false, true] {
        reset();
        let mut g = table_n(2, stack);
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, WALL).unwrap().etb = Some(etb_window);
        g.registry = Arc::new(r);
        perm(&mut g, P0, WALL);
        let m = perm(&mut g, P0, "Summon: Bahamut");
        assert!(g.perm(m).on_bf);
        assert_eq!(g.player(P0).stats.get("bahamut_enters").copied(), Some(1), "stack={stack}");
    }
}
