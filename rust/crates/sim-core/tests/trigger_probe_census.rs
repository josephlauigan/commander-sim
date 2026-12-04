//! The trigger-probe audit and its census (PR4). A probe runs a pending hook up to its `trigger_window` to find out
//! whether it triggers (CR 603.4); until it reaches the window the hook must not change the game. With
//! `Game::probe_audit` on, `stack::probe` compares the players (their report statistics aside), the permanents, the RNG,
//! the step count and the stack structures before and after each probe.
//!
//! The self-tests below put one fixture of each kind on a table and check the lists. The census plays JD's decks
//! against their tiers with the audit on and checks the lists over real cards (added with the fast path's probe pass).

use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::stack::{ProbeAudit, abilities_answered, trigger_window};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const WALL: &str = "Wall of Omens";
const RING: &str = "Sol Ring";

/// what the fixture changes before its window
#[derive(Clone, Copy)]
enum Dirt {
    None,
    Life,
    Report,
    ReadStat,
    Rng,
}

thread_local! {
    static DIRT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

fn dirt() -> Dirt {
    match DIRT.with(|d| d.get()) {
        1 => Dirt::Life,
        2 => Dirt::Report,
        3 => Dirt::ReadStat,
        4 => Dirt::Rng,
        _ => Dirt::None,
    }
}

fn set_dirt(d: Dirt) {
    DIRT.with(|x| {
        x.set(match d {
            Dirt::None => 0,
            Dirt::Life => 1,
            Dirt::Report => 2,
            Dirt::ReadStat => 3,
            Dirt::Rng => 4,
        })
    });
}

/// the dirty fixture: changes the game before its window
fn dirty_hook(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    match dirt() {
        Dirt::None => {}
        Dirt::Life => g.player_mut(o).life += 1,
        Dirt::Report => g.player_mut(o).stat("fixture_report", 1),
        Dirt::ReadStat => g.player_mut(o).stat("combo_attempt", 1),
        Dirt::Rng => {
            let _ = g.rng.choice(&[1, 2, 3]);
        }
    }
    trigger_window(g, o, Some(src), "fixture: dirty", None)?;
    Ok(())
}

/// the clean fixture: the window and nothing before it
fn clean_hook(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    trigger_window(g, o, Some(src), "fixture: clean", None)?;
    Ok(())
}

/// a stack-path table (an Azorius Guildmage that cannot pay: nobody can respond) with the dirty fixture on P1's Wall of
/// Omens and the clean one on P0's Sol Ring, the audit on; P0's upkeep batch, both triggers probed
fn audited(d: Dirt) -> ProbeAudit {
    set_dirt(d);
    let mut g = table(&["gix", "sheoldred"]);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, WALL).unwrap().upkeep = Some(dirty_hook);
    r.card(&g.db, RING).unwrap().upkeep = Some(clean_hook);
    g.registry = Arc::new(r);
    perm(&mut g, P1, "Azorius Guildmage");
    assert!(abilities_answered(&g, None));
    perm(&mut g, P0, RING);
    perm(&mut g, P1, WALL);
    g.probe_audit = Some(Default::default());
    g.active = Some(P0);
    fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    *g.probe_audit.take().unwrap()
}

#[test]
fn trigger_probe_audit_flags_a_probe_that_changes_the_game() {
    let a = audited(Dirt::Life);
    assert_eq!(a.impure.len(), 1, "{a:?}");
    assert!(a.impure.iter().next().unwrap().starts_with("Wall of Omens [Upkeep]: players"), "{a:?}");
    assert!(a.stat_only.is_empty() && a.rng_only.is_empty(), "{a:?}");
    assert_eq!(a.probes, 2, "both triggers are probed on the stack path: {a:?}");
}

#[test]
fn a_clean_probe_is_not_named() {
    let a = audited(Dirt::None);
    assert!(a.impure.is_empty() && a.stat_only.is_empty() && a.rng_only.is_empty(), "{a:?}");
    assert_eq!(a.probes, 2);
}

#[test]
fn a_probe_that_only_writes_a_report_statistic_is_listed_apart() {
    let a = audited(Dirt::Report);
    assert!(a.impure.is_empty(), "{a:?}");
    assert_eq!(a.stat_only.iter().cloned().collect::<Vec<_>>(), vec!["Wall of Omens [Upkeep]: fixture_report"]);
}

#[test]
fn a_probe_that_writes_a_statistic_game_code_reads_is_impure() {
    let a = audited(Dirt::ReadStat);
    assert_eq!(a.impure.len(), 1, "{a:?}");
    assert!(a.impure.iter().next().unwrap().contains("combo_attempt"), "{a:?}");
}

#[test]
fn a_probe_that_only_draws_from_the_rng_is_drift_not_impure() {
    let a = audited(Dirt::Rng);
    assert!(a.impure.is_empty() && a.stat_only.is_empty(), "{a:?}");
    assert_eq!(a.rng_only.iter().cloned().collect::<Vec<_>>(), vec!["Wall of Omens [Upkeep]"]);
}
