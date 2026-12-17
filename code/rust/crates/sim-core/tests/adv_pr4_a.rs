//! Independent PR4 attacks. Fixtures supply earlier, windowed effects; card hooks stay unmodified unless a test
//! explicitly clears the new flag to compare with main's no-response behavior.
use sim_core::control::Answer;
use sim_core::engine::hooks::{fire_trigger, trigger_controller};
use sim_core::engine::stack::{abilities_answered, apnap, apnap_resolution_order, queue_triggers, trigger_window};
use sim_core::engine::zones::{die, draw, landfall};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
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
    static LOG: RefCell<Vec<(PlayerId, &'static str)>> = const { RefCell::new(Vec::new()) };
}

fn game(n: usize, stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired", "trostani_retired"][..n]);
    if stack {
        let human = Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" {
                Answer::Action(serde_json::json!({"do": "pass"}))
            } else if r.kind == "choose" {
                Answer::Pick(r.choices.iter().position(|c| c.contains("Sol Ring")).unwrap_or(0))
            } else {
                Answer::Decline
            }
        }));
        human.set_autopass("all");
        g.humans.add(PlayerId((n - 1) as u8), human);
    }
    assert_eq!(abilities_answered(&g, None), stack);
    g.probe_audit = Some(Default::default());
    g
}

fn hook(g: &Game, src: PermId, event: Event, call: Call) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event, call })
}

fn upkeep(g: &Game, src: PermId) -> Trigger {
    hook(g, src, Event::Upkeep, Call::Player { p: P0 })
}

fn plain(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let p = trigger_controller(g, src);
    if trigger_window(g, p, Some(src), "fixture", None)? {
        LOG.with(|l| l.borrow_mut().push((p, g.perm(src).name)));
    }
    Ok(())
}

fn install(g: &mut Game) {
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    for name in ["Sol Ring", "Arcane Signet"] {
        r.card(&g.db, name).unwrap().upkeep = Some(plain);
    }
    g.registry = Arc::new(r);
}

#[test]
fn stable_apnap_handles_all_active_seats_and_no_active_player() {
    // CR 603.3b, 101.4: reverse controller groups, retaining each controller's chosen order.
    for n in 2..=4 {
        for active in (0..n).map(|i| Some(PlayerId(i as u8))).chain([None]) {
            let mut g = game(n, false);
            g.active = active;
            let ring = perm(&mut g, P0, "Sol Ring");
            let mut pending = vec![];
            for i in (0..n).rev() {
                for name in ["a", "b"] {
                    let mut t = upkeep(&g, ring);
                    t.controller = PlayerId(i as u8);
                    t.name = Some(name);
                    pending.push(t);
                }
            }
            let first = active.unwrap_or(PlayerId((n - 1) as u8));
            let expected: Vec<_> = (0..n).rev().flat_map(|i| [((first.index() + i) % n) as u8; 2]).collect();
            let mut pending = apnap(&g, pending);
            apnap_resolution_order(&g, &mut pending);
            assert_eq!(pending.iter().map(|t| t.controller.0).collect::<Vec<_>>(), expected);
            for group in pending.chunks(2) {
                assert_eq!((group[0].name, group[1].name), (Some("a"), Some("b")));
            }
        }
    }
}

#[test]
fn empty_single_controller_and_unknown_controller_sort_without_overflow() {
    // CR 603.3b: a single controller keeps its order; an unseated controller is pushed last (sentinel 99).
    let mut g = game(2, false);
    let ring = perm(&mut g, P0, "Sol Ring");
    apnap_resolution_order(&g, &mut []);
    let mut only = vec![upkeep(&g, ring), upkeep(&g, ring)];
    only[0].name = Some("a");
    only[1].name = Some("b");
    let original = only.clone();
    apnap_resolution_order(&g, &mut only);
    assert_eq!(only, original);
    let mut unknown = upkeep(&g, ring);
    unknown.controller = PlayerId(99);
    let mut other = upkeep(&g, ring);
    other.controller = P1;
    let mut ts = apnap(&g, vec![upkeep(&g, ring), unknown, other]);
    apnap_resolution_order(&g, &mut ts);
    assert_eq!(ts.iter().map(|t| t.controller).collect::<Vec<_>>(), [PlayerId(99), P1, P0]);
}

#[test]
fn person_and_ai_resolve_controller_groups_identically_with_first_and_late() {
    // CR 603.3b: first/late are choices inside a controller's group, never across controllers.
    for stack in [false, true] {
        LOG.with(|l| l.borrow_mut().clear());
        let mut g = game(3, stack);
        install(&mut g);
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        let c = r.card(&g.db, "Sol Ring").unwrap();
        c.upkeep = Some(plain);
        *c = c.first(Event::Upkeep);
        let c = r.card(&g.db, "Arcane Signet").unwrap();
        c.upkeep = Some(plain);
        *c = c.late(Event::Upkeep);
        g.registry = Arc::new(r);
        for p in [P0, P1, P2] {
            perm(&mut g, p, "Arcane Signet");
            perm(&mut g, p, "Sol Ring");
        }
        fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
        assert_eq!(
            LOG.with(|l| l.borrow().clone()),
            vec![
                (P2, "Sol Ring"),
                (P2, "Arcane Signet"),
                (P1, "Sol Ring"),
                (P1, "Arcane Signet"),
                (P0, "Sol Ring"),
                (P0, "Arcane Signet"),
            ]
        );
    }
}

fn map_after_draw(flagged: bool) -> Game {
    let mut g = game(2, false);
    let aesi = perm(&mut g, P0, "Aesi, Tyrant of Gyre Strait");
    let map = perm(&mut g, P0, "Archaeomancer's Map");
    g.player_mut(P0).hand.clear();
    let plains = card(&g, "Plains");
    g.player_mut(P0).library = vec![plains; 20];
    lands(&mut g, P0, "Island", 1, true);
    lands(&mut g, P1, "Swamp", 2, true);
    if !flagged {
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Archaeomancer's Map").unwrap().checks_on_trigger = 0;
        g.registry = Arc::new(r);
    }
    // Both players' lands entered during one resolution. Aesi's draw and Map's opponent-land trigger are pending.
    let ts = vec![
        hook(&g, aesi, Event::Landfall, Call::Player { p: P0 }),
        hook(&g, map, Event::Landfall, Call::Player { p: P1 }),
    ];
    queue_triggers(&mut g, ts).unwrap();
    g
}

#[test]
fn map_does_not_require_a_land_in_hand_when_it_triggers() {
    // CR 603.4: Map's intervening condition is the opponent's land count; the optional hand choice is at resolution.
    let before = map_after_draw(false);
    assert_eq!(before.player(P0).lands.len(), 2, "main's unflagged fast path uses the land Aesi drew");
    let after = map_after_draw(true);
    assert_eq!(after.player(P0).lands.len(), 2, "PR4 must retain Map when its Oracle condition holds");
}

fn add_land_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: put a land onto the battlefield", None)? {
        let c = card(g, "Forest");
        g.add_land(p, c, true);
        landfall(g, p)?;
    }
    Ok(())
}

#[test]
fn valakut_empty_pile_cannot_start_triggering_mid_end_step_batch() {
    // CR 603.4: an earlier end-step ability can put a land onto the battlefield and fire Valakut's landfall.
    // An empty pile at the beginning of the step means its end-step ability never triggered.
    let mut g = game(2, false);
    let source = perm(&mut g, P0, "Sol Ring");
    let valakut = perm(&mut g, P0, "Valakut Exploration");
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().end_step = Some(add_land_end);
    g.registry = Arc::new(r);
    let c = card(&g, "Island");
    g.player_mut(P0).library = vec![c];
    assert!(g.player(P0).valakut_cards.is_empty());
    let ts = [source, valakut].map(|s| hook(&g, s, Event::EndStep, Call::Player { p: P0 })).to_vec();
    queue_triggers(&mut g, ts).unwrap();
    assert_eq!(g.player(P0).lands.len(), 1, "the earlier trigger resolved");
    assert_eq!(g.player(P1).life, 40, "newly exiled cards must wait until the next end step");
    assert_eq!(g.player(P0).valakut_cards, vec![c]);
}

#[test]
fn flagged_valakut_probes_clean_and_keeps_its_pile() {
    // CR 603.4, 608.2: a trigger-time probe must not clear its pile before any ability resolves.
    let mut g = game(2, false);
    let source = perm(&mut g, P0, "Sol Ring");
    let valakut = perm(&mut g, P0, "Valakut Exploration");
    let c = card(&g, "Island");
    g.player_mut(P0).valakut_cards = vec![c]; // a previously played impulse card, no longer in hand
    g.player_mut(P0).hand.clear();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().upkeep = Some(plain);
    g.registry = Arc::new(r);
    assert!(g.registry.get(g.perm(valakut).cd.unwrap()).unwrap().is_checked_on_trigger(Event::EndStep));
    let ts = vec![upkeep(&g, source), hook(&g, valakut, Event::EndStep, Call::Player { p: P0 })];
    queue_triggers(&mut g, ts).unwrap();
    let audit = g.probe_audit.as_ref().unwrap();
    assert!(audit.fast_probes >= 1 && audit.fast_impure.is_empty(), "{audit:?}");
    assert_eq!(g.player(P0).valakut_cards, vec![c], "the probe did not clear the pile");
}

fn remove_last_creature(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: sacrifice the last creature", None)? {
        let m = g.perms.iter().find(|m| m.on_bf && g.is_creature(m.id)).unwrap().id;
        die(g, m, "sacrifice")?;
    }
    Ok(())
}

#[test]
fn pestilence_does_not_trigger_retroactively_after_the_last_creature_leaves() {
    // CR 603.4: a delayed end-step sacrifice does not cause Pestilence to trigger after the step has begun.
    let mut g = game(2, false);
    let source = perm(&mut g, P0, "Sol Ring");
    let pest = perm(&mut g, P0, "Pestilence");
    token(&mut g, P1, 1);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().end_step = Some(remove_last_creature);
    g.registry = Arc::new(r);
    let ts = [source, pest].map(|s| hook(&g, s, Event::EndStep, Call::Player { p: P0 })).to_vec();
    queue_triggers(&mut g, ts).unwrap();
    assert!(g.perm(pest).on_bf, "there was a creature when the end step began");
}

fn untap_chamber(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: untap Chamber", None)? {
        let m = g.perms.iter().find(|m| m.on_bf && m.name == "Genesis Chamber").unwrap().id;
        g.perm_mut(m).tapped = false;
    }
    Ok(())
}

#[test]
fn genesis_chamber_flag_prevents_retroactive_trigger_when_untapped_mid_batch() {
    // CR 603.4: "if this artifact is untapped" is a mutable condition, not an event-fixed fact.
    let mut g = game(2, false);
    install(&mut g);
    let source = perm(&mut g, P0, "Sol Ring");
    let chamber = perm(&mut g, P0, "Genesis Chamber");
    g.perm_mut(chamber).tapped = true;
    let creature = perm(&mut g, P0, "Aesi, Tyrant of Gyre Strait");
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Sol Ring").unwrap().upkeep = Some(untap_chamber);
    g.registry = Arc::new(r);
    let ts = vec![upkeep(&g, source), hook(&g, chamber, Event::Etb, Call::Etb { p: P0, m: creature })];
    queue_triggers(&mut g, ts).unwrap();
    assert!(!g.perm(chamber).tapped);
    assert!(!g.player(P0).perms.iter().any(|&m| g.perm(m).token), "Chamber did not trigger while tapped");
    assert!(g.probe_audit.as_ref().unwrap().fast_impure.is_empty());
}

fn add_opponent_creature(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: create a creature", None)? {
        token(g, P1, 1);
    }
    Ok(())
}

#[test]
fn linvala_checks_both_intervening_conditions_before_the_batch() {
    // CR 603.4: Linvala has two distinct ETB abilities, each with its own intervening condition.
    let mut counts = vec![];
    for stack in [false, true] {
        let mut g = game(2, stack);
        let linvala = perm(&mut g, P0, "Linvala, the Preserver");
        token(&mut g, P1, 1); // one creature each: the Angel ability does not trigger
        g.player_mut(P0).life = 30; // the life ability does trigger
        let source = perm(&mut g, P1, "Sol Ring");
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().upkeep = Some(add_opponent_creature);
        g.registry = Arc::new(r);
        let ts = vec![upkeep(&g, source), hook(&g, linvala, Event::Etb, Call::Etb { p: P0, m: linvala })];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.player(P0).life, 35, "the life ability legitimately triggered");
        assert_eq!(g.player(P1).perms.iter().filter(|&&m| g.is_creature(m)).count(), 2);
        counts.push(g.player(P0).perms.iter().filter(|&&m| g.is_creature(m)).count());
    }
    assert_eq!(counts, [1, 1], "each path must check both abilities; the life probe cannot admit the Angel ability");
}

fn change_visitor_control(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: change control", None)? {
        let m = g.perms.iter().find(|m| m.on_bf && m.name == "Asylum Visitor").unwrap().id;
        assert!(sim_core::engine::control::gain_control(g, P1, m, sim_core::engine::control::Duration::Permanent,));
    }
    Ok(())
}

#[test]
fn queued_controller_survives_a_mid_batch_control_change_on_both_paths() {
    // CR 603.3a, 113.8: control of an already-triggered ability does not follow its source's later control change.
    for stack in [false, true] {
        let mut g = game(3, stack);
        let visitor = perm(&mut g, P0, "Asylum Visitor");
        let source = perm(&mut g, P2, "Sol Ring");
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().upkeep = Some(change_visitor_control);
        g.registry = Arc::new(r);
        let c = card(&g, "Island");
        g.player_mut(P0).library = vec![c];
        let ts = vec![upkeep(&g, source), upkeep(&g, visitor)];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.perm(visitor).owner, P1);
        assert_eq!(g.player(P0).hand, vec![c], "stack={stack}: the original controller draws");
        assert_eq!(g.player(P0).life, 39);
        assert!(g.player(P1).hand.is_empty());
    }
}

fn disrupt_win(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if trigger_window(g, g.perm(src).owner, Some(src), "fixture: disrupt upkeep win", None)? {
        sim_core::engine::life::gain(g, P0, 1)?;
        draw(g, P0, 1, false)?;
    }
    Ok(())
}

#[test]
fn real_first_marked_wins_stay_inside_the_active_players_group() {
    // CR 603.3b, 603.4: nonactive triggers resolve before the active player's first-marked wins, which recheck.
    for stack in [false, true] {
        let mut g = game(2, stack);
        perm(&mut g, P0, "Near-Death Experience");
        perm(&mut g, P0, "Triskaidekaphile");
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().upkeep = Some(disrupt_win);
        g.registry = Arc::new(r);
        perm(&mut g, P1, "Sol Ring");
        g.player_mut(P0).life = 1;
        let c = card(&g, "Island");
        g.player_mut(P0).hand = vec![c; 13];
        g.player_mut(P0).library = vec![c];
        fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
        assert_eq!((g.player(P0).life, g.player(P0).hand.len()), (2, 14));
        assert!(!g.over, "stack={stack}: first-marked wins cannot jump the nonactive group");
    }
}

fn windowless_case(which: usize, stack: bool) -> Game {
    let mut g = game(2, stack);
    install(&mut g);
    let source = perm(&mut g, P0, "Sol Ring");
    let (name, event) = [
        ("Gleaming Splendor", Event::Draw),
        ("Marvin, Murderous Mimic", Event::CombatDamage),
        ("The Cabbage Merchant", Event::Upkeep),
    ][which];
    let m = perm(&mut g, P0, name);
    let call = match which {
        0 => {
            g.player_mut(P1).draw_n = 2;
            Call::Player { p: P1 }
        }
        1 => Call::CombatDamage { p: P0, a: m, d: P1, dmg: 1 },
        _ => {
            g.perm_mut(m).data.set(DataKey::Burden, Val::Int(2));
            Call::Player { p: P0 }
        }
    };
    assert!(!g.registry.get(g.perm(m).cd.unwrap()).unwrap().is_checked_on_trigger(event));
    let ts = vec![upkeep(&g, source), hook(&g, m, event, call)];
    queue_triggers(&mut g, ts).unwrap();
    assert!(g.trig_queue.is_empty() && g.stack.is_empty() && !g.trig_probe);
    g
}

#[test]
fn the_former_windowless_hooks_are_pure_when_probed_and_never_probed_on_the_fast_path() {
    // CR 603.3, 608.2: Gleaming Splendor now has its window (its effect is after it: a stack-path probe changes
    // nothing); Marvin's and The Cabbage Merchant's upkeep hooks are bookkeeping (memory of a hit, the Food taps),
    // not triggered abilities: they run at once and are never queued, so nothing probes them. The no-response path
    // adds no probe for any of them (Growing Rites of Itlimoc, a fourth, is flagged: its hook has had a window since PR3).
    for which in 0..3 {
        for stack in [false, true] {
            let g = windowless_case(which, stack);
            let audit = g.probe_audit.as_ref().unwrap();
            assert_eq!(audit.fast_probes, 0, "case={which}, stack={stack}");
            if which == 0 {
                assert!(
                    audit.impure.is_empty() && audit.stack_dropped.is_empty(),
                    "case={which}, stack={stack}: {audit:?}"
                );
            }
            assert!(audit.fast_impure.is_empty());
        }
    }
    let g = game(2, false);
    let cd = |n: &str| g.registry.get(card(&g, n)).unwrap();
    assert!(cd("Marvin, Murderous Mimic").runs_at_once(Event::CombatDamage));
    assert!(cd("Hope of Ghirapur").runs_at_once(Event::CombatDamage));
    assert!(cd("The Cabbage Merchant").runs_at_once(Event::Upkeep));
}

#[test]
fn same_seed_produces_the_same_state_on_each_path() {
    // CR 603.3b, 603.4: deterministic trigger ordering/probing must not depend on audit collection or prior runs.
    for stack in [false, true] {
        for which in 0..3 {
            let a = windowless_case(which, stack);
            let b = windowless_case(which, stack);
            assert_eq!(a.players, b.players);
            assert_eq!(a.perms, b.perms);
            assert_eq!(a.rng, b.rng);
            assert_eq!(format!("{:?}", a.probe_audit), format!("{:?}", b.probe_audit));
        }
    }
}
