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
const P2: PlayerId = PlayerId(2);
const WALL: &str = "Wall of Omens";
const RING: &str = "Sol Ring";
const SIGNET: &str = "Arcane Signet";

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

/// A table of three seats with the dirty fixture on P1's Wall of Omens (the middle seat: it is second in the batch
/// whichever way the order runs) and the clean one on P0's Sol Ring and P2's Arcane Signet, the audit on, then P0's upkeep.
/// `stack`: an Azorius Guildmage that cannot pay is on the table, so nobody can respond and the stack path probes every
/// trigger; otherwise the fast path probes all but the one that resolves first.
fn audited(d: Dirt, stack: bool) -> ProbeAudit {
    set_dirt(d);
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    // all three are marked `checks_on_trigger`: the fast path probes only the hooks with an intervening "if"
    for (name, f) in [(WALL, dirty_hook as sim_core::hooks::PlayerFn), (RING, clean_hook), (SIGNET, clean_hook)] {
        let c = r.card(&g.db, name).unwrap();
        c.upkeep = Some(f);
        *c = c.checks_on_trigger(Event::Upkeep);
    }
    g.registry = Arc::new(r);
    if stack {
        perm(&mut g, P2, "Azorius Guildmage");
    }
    assert_eq!(abilities_answered(&g, None), stack);
    perm(&mut g, P0, RING);
    perm(&mut g, P1, WALL);
    perm(&mut g, P2, SIGNET);
    g.probe_audit = Some(Default::default());
    g.active = Some(P0);
    fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    *g.probe_audit.take().unwrap()
}

#[test]
fn trigger_probe_audit_flags_a_probe_that_changes_the_game() {
    for stack in [true, false] {
        let a = audited(Dirt::Life, stack);
        assert_eq!(a.impure.len(), 1, "stack={stack} {a:?}");
        assert!(a.impure.iter().next().unwrap().starts_with("Wall of Omens [Upkeep]: players"), "{a:?}");
        assert!(a.stat_only.is_empty() && a.rng_only.is_empty(), "{a:?}");
        // the stack path probes all three; the fast path all but the first to resolve
        assert_eq!(a.probes, if stack { 3 } else { 2 }, "stack={stack} {a:?}");
    }
}

#[test]
fn a_clean_probe_is_not_named() {
    for stack in [true, false] {
        let a = audited(Dirt::None, stack);
        assert!(a.impure.is_empty() && a.stat_only.is_empty() && a.rng_only.is_empty(), "{a:?}");
        assert_eq!(a.probes, if stack { 3 } else { 2 }, "stack={stack}");
    }
}

#[test]
fn a_probe_that_only_writes_a_report_statistic_is_listed_apart() {
    for stack in [true, false] {
        let a = audited(Dirt::Report, stack);
        assert!(a.impure.is_empty(), "{a:?}");
        assert_eq!(a.stat_only.iter().cloned().collect::<Vec<_>>(), vec!["Wall of Omens [Upkeep]: fixture_report"]);
    }
}

#[test]
fn a_probe_that_writes_a_statistic_game_code_reads_is_impure() {
    for stack in [true, false] {
        let a = audited(Dirt::ReadStat, stack);
        assert_eq!(a.impure.len(), 1, "{a:?}");
        assert!(a.impure.iter().next().unwrap().contains("combo_attempt"), "{a:?}");
    }
}

#[test]
fn a_probe_that_only_draws_from_the_rng_is_drift_not_impure() {
    for stack in [true, false] {
        let a = audited(Dirt::Rng, stack);
        assert!(a.impure.is_empty() && a.stat_only.is_empty(), "{a:?}");
        assert_eq!(a.rng_only.iter().cloned().collect::<Vec<_>>(), vec!["Wall of Omens [Upkeep]"]);
    }
}

// ====================================================================== the census over real cards
/// Every seating of the census: each of JD's decks at each of its tiers with three rotations of three opponents of that
/// tier's pool, and each pool tier t3-t6 alone with five rotations of four of its decks.
fn seatings() -> Vec<Vec<&'static str>> {
    let mut out = vec![];
    for d in decks().iter().filter(|d| !d.tiers.is_empty()) {
        for t in &d.tiers {
            let pool = tier(t);
            for i in 0..3 {
                let mut seats = vec![&*d.key];
                seats.extend((0..3).map(|j| pool[(i + j) % pool.len()]));
                out.push(seats);
            }
        }
    }
    for t in ["t3", "t4", "t5", "t6"] {
        let pool = tier(t);
        for i in 0..5 {
            out.push((0..4).map(|j| pool[(i + j) % pool.len()]).collect());
        }
    }
    out
}

/// the `card | event` keys of the drops file (`trigger_probe_drops.txt`): one line per trigger the probe pass may
/// remove, with the Oracle reason: `card | event | CR 603.4 intervening if: "<words>"` or `card | event | CR 603.3d no
/// legal target`. A line that has neither reason does not belong there: the hook checks a resolution-time condition
/// before its window and is fixed (a `probe-safe` commit), never listed.
fn listed_drops() -> std::collections::BTreeSet<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/trigger_probe_drops.txt")).unwrap();
    let mut out = std::collections::BTreeSet::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = line.split(" | ").collect();
        assert!(
            f.len() == 3 && (f[2].starts_with("CR 603.4 intervening if: \"") || f[2] == "CR 603.3d no legal target"),
            "a drops line needs a card, an event and a rules reason: {line:?}"
        );
        out.insert(format!("{} [{}]", f[0], f[1]));
    }
    out
}

/// The first green run (seeds 1-4, 260 games) showed 306 no-response-path probes of 7 hooks (Felidar Sovereign, Genesis
/// Chamber, Guardian Project, Land Tax, Ophiomancer, Revel in Riches, Tinybones); F1 and F2 are half of that, rounded down.
const F1: u64 = 153;
const F2: usize = 3;

#[test]
fn fast_path_probes_change_nothing_and_drop_only_what_the_rules_drop() {
    let seatings = seatings();
    // seeds 1-4 (about 260 games); TRIGGER_CENSUS_SEEDS=n widens it to seeds 1-n for a one-off look
    let n: u64 = std::env::var("TRIGGER_CENSUS_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let seeds: Vec<u64> = (1..=n).collect();
    let jobs: Vec<(usize, u64)> = (0..seatings.len()).flat_map(|i| seeds.iter().map(move |&s| (i, s))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let total = std::sync::Mutex::new(ProbeAudit::default());
    let games = jobs.len();
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) {
            sc.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(&(i, seed)) = jobs.get(k) else { break };
                    let mut g = play_audited(&seatings[i], seed);
                    let a = g.probe_audit.take().expect("the audit stays on");
                    let mut t = total.lock().unwrap();
                    t.batches += a.batches;
                    t.multi += a.multi;
                    t.lone += a.lone;
                    t.skipped_first += a.skipped_first;
                    t.probes += a.probes;
                    t.fast_probes += a.fast_probes;
                    t.fast_probed.extend(a.fast_probed);
                    t.fast_impure.extend(a.fast_impure);
                    t.impure.extend(a.impure);
                    t.stat_only.extend(a.stat_only);
                    t.rng_only.extend(a.rng_only);
                    t.dropped.extend(a.dropped);
                }
            });
        }
    });
    let t = total.into_inner().unwrap();
    let per = |n: u64| n as f64 / games as f64;
    println!(
        "census: {games} adaptive games; per game: {:.1} fast-path batches ({:.1} of two or more, {:.1} lone), {:.1} first-to-resolve hooks skipped, {:.1} probes of both paths ({} in all), {:.1} no-response-path probes ({} in all)",
        per(t.batches),
        per(t.multi),
        per(t.lone),
        per(t.skipped_first),
        per(t.probes),
        t.probes,
        per(t.fast_probes),
        t.fast_probes
    );
    // the stack path's probes (a person seated, or an ability answer in hand) are the work list of ticket T6s: report only
    let stack_impure: Vec<&String> = t.impure.iter().filter(|l| !t.fast_impure.contains(*l)).collect();
    println!("stack path, report only (T6s work list) ({}):", stack_impure.len());
    for l in &stack_impure {
        println!("  {l}");
    }
    for (name, list) in [
        ("fast_probed", &t.fast_probed),
        ("fast_impure", &t.fast_impure),
        ("stat_only", &t.stat_only),
        ("rng_only", &t.rng_only),
        ("dropped", &t.dropped),
    ] {
        println!("{name} ({}):", list.len());
        for l in list {
            println!("  {l}");
        }
    }
    // not vacuous: half of what the first green run showed, rounded down (F1 and F2, see the comment above them)
    assert!(
        t.fast_probes >= F1,
        "the census probes enough to mean something: {} no-response-path probes",
        t.fast_probes
    );
    assert!(t.fast_probed.len() >= F2, "the census probes enough hooks: {:?}", t.fast_probed);
    assert!(
        t.fast_impure.is_empty(),
        "a no-response-path probe changed the game before its window: {:#?}",
        t.fast_impure
    );
    let listed = listed_drops();
    let unlisted: Vec<_> = t.dropped.iter().filter(|d| !listed.contains(*d)).collect();
    assert!(
        unlisted.is_empty(),
        "the probe pass dropped a trigger that is not in trigger_probe_drops.txt: {unlisted:#?}"
    );
}

// ====================================================================== the census on the stack path (2a-1: reporting only)
/// `play_audited` with every batch of triggers forced onto the stack path (`Game::force_stack_path`: each trigger is
/// probed as it goes on the stack and the table gets a priority round on it), so the hooks a probe could not reach on the
/// no-response path are probed too.
fn play_audited_stack(keys: &[&str], seed: u64) -> Game {
    use sim_core::format::Rules;
    use sim_core::settings::{AiMode, Profile, Settings};
    let seats: Vec<_> = keys.iter().map(|k| seat_spec(k)).collect();
    let mut settings = Settings::new(Profile::Loose, AiMode::Adaptive, 1.0);
    settings.rules = Rules::COMMANDER;
    settings.table = sim_core::format::TableAi::COMMANDER;
    let mut g = sim_core::engine::turn::setup_game(db(), registry(), Arc::new(settings), seed, &seats, false);
    g.probe_audit = Some(Default::default());
    g.force_stack_path = true;
    sim_core::engine::turn::run_rounds(&mut g, 20);
    g
}

/// Every probe the stack path makes (every trigger, not only the flagged ones) changes nothing, asks no one, gives its
/// window to the controller the trigger had, and drops only what the rules drop. In 2a-1 this only REPORTS the lists
/// (the work list of 2a-2, the T6s sweep, which switches the asserts on): seeds 1-60 by default (about 12 s),
/// `TRIGGER_CENSUS_STACK_SEEDS=n` widens it to seeds 1-n. The choose pass's lists (`chooser_illegal`, `late_choice`,
/// `unregistered_choice`) are asserted empty.
#[test]
fn stack_path_probes_change_nothing_and_drop_only_what_the_rules_drop() {
    let seatings = seatings();
    let n: u64 = std::env::var("TRIGGER_CENSUS_STACK_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    let jobs: Vec<(usize, u64)> = (0..seatings.len()).flat_map(|i| (1..=n).map(move |s| (i, s))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let total = std::sync::Mutex::new(ProbeAudit::default());
    let games = jobs.len();
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) {
            // (the sim workers' stack: a chain of deaths, two Grave Pacts with Tergrid returning an undying creature,
            // resolves hundreds of triggers deep)
            let worker = std::thread::Builder::new().stack_size(256 << 20);
            let run = || {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(&(i, seed)) = jobs.get(k) else { break };
                    let mut g = play_audited_stack(&seatings[i], seed);
                    let a = g.probe_audit.take().expect("the audit stays on");
                    let mut t = total.lock().unwrap();
                    t.probes += a.probes;
                    t.stack_probes += a.stack_probes;
                    t.impure.extend(a.impure);
                    t.stat_only.extend(a.stat_only);
                    t.rng_only.extend(a.rng_only);
                    t.stack_dropped.extend(a.stack_dropped);
                    t.ctl_mismatch.extend(a.ctl_mismatch);
                    t.prompt_in_probe.extend(a.prompt_in_probe);
                    t.chooser_illegal.extend(a.chooser_illegal);
                    t.late_choice.extend(a.late_choice);
                    t.unregistered_choice.extend(a.unregistered_choice);
                    t.choose_passes += a.choose_passes;
                }
            };
            worker.spawn_scoped(sc, run).unwrap();
        }
    });
    let t = total.into_inner().unwrap();
    println!(
        "stack-path census (forced), report only: {games} adaptive games, {} probes in all, {} stack-path probes",
        t.probes, t.stack_probes
    );
    for (name, list) in [
        ("impure", &t.impure),
        ("stack_dropped", &t.stack_dropped),
        ("ctl_mismatch", &t.ctl_mismatch),
        ("prompt_in_probe", &t.prompt_in_probe),
        ("chooser_illegal", &t.chooser_illegal),
        ("late_choice", &t.late_choice),
        ("unregistered_choice", &t.unregistered_choice),
        ("stat_only", &t.stat_only),
        ("rng_only", &t.rng_only),
    ] {
        println!("{name} ({}):", list.len());
        for l in list {
            println!("  {l}");
        }
    }
    println!("choose passes: {}", t.choose_passes);
    assert!(t.stack_probes > 0, "the forced census probes on the stack path");
    assert!(t.chooser_illegal.is_empty(), "an AI chooser picked an illegal target or mode: {:#?}", t.chooser_illegal);
    assert!(t.late_choice.is_empty(), "a hook chose as it resolved, though it was on the stack: {:#?}", t.late_choice);
    assert!(
        t.unregistered_choice.is_empty(),
        "a hook reaches target_window but is not in impls::push_choice: {:#?}",
        t.unregistered_choice
    );
}
