//! Thran Weaponry and Galvanic Key played by a person (human/abilities.rs `weaponry`, `galvanic_key`, `untap_key`;
//! impls/kr_weaponry.rs for the echo, the untap choice and the priority window): the options are listed, cost what the
//! Oracle text says, refuse without spending anything, and a person can run the loop by hand: activate Weaponry, answer
//! with a Key on it, activate it again, and let them resolve.

mod play_common;
use play_common::*;
use sim_core::engine::values::{card_name, epow, etgh};
use sim_core::engine::{turn, zones};
use sim_core::human::human::{abilities_of, apply};
use sim_core::impls::kr_weaponry::pump_count;
use sim_core::state::{DataKey, Val};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const W: &str = "Thran Weaponry";
const VKEY: &str = "Voltaic Key";
const GKEY: &str = "Galvanic Key";
const KARN: &str = "Karn, Legacy Reforged";
const ECHO: &str = "Thran Weaponry: pay its echo cost {4}? (otherwise sacrifice it)";
const UNTAP: &str = "Thran Weaponry: untap it? (if you don't, it stays tapped and its +2/+2 stays)";

fn tbl() -> Game {
    let mut g = table(&["karn_reforged", "sauron", "seph", "kefka"]);
    g.log = Some(vec![]);
    g
}

fn index_of(g: &Game, m: PermId) -> usize {
    g.player(P0).perms.iter().position(|&x| x == m).unwrap()
}

fn use_json(g: &Game, m: PermId) -> Value {
    json!({"do": "use", "perm": index_of(g, m)})
}

fn labels(g: &mut Game, m: PermId) -> Vec<String> {
    abilities_of(g, P0, m).unwrap().into_iter().map(|a| a.0).collect()
}

fn size(g: &Game, m: PermId) -> (i32, i32) {
    (epow(g, m), etgh(g, m))
}

fn prompts(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().map(|r| r.prompt.clone()).collect()
}

/// a person whose answers to "priority" come from `actions` in order (then pass), who picks the ability starting with
/// `ab` and answers every other question with `pick` (None: the first choice, or yes)
fn person(
    g: &mut Game,
    actions: Vec<Value>,
    ab: &'static str,
    pick: impl Fn(&Request) -> Option<usize> + Send + Sync + 'static,
) -> Arc<ScriptHuman> {
    let n = AtomicUsize::new(0);
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            let i = n.fetch_add(1, Ordering::SeqCst);
            return Answer::Action(actions.get(i).cloned().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if r.prompt.ends_with(": which ability?") {
            return Answer::Pick(
                r.choices
                    .iter()
                    .position(|c| c.starts_with(ab))
                    .unwrap_or_else(|| panic!("no ability {ab:?} in {:?}", r.choices)),
            );
        }
        match pick(r) {
            Some(k) => Answer::Pick(k),
            None if r.choices.is_empty() => Answer::Yes,
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

fn main_phase(g: &mut Game) {
    sim_core::human::human::human_main(g, P0, false).unwrap();
}

// ======================================================== the options
#[test]
fn thran_weaponry_and_galvanic_key_are_listed_with_their_costs() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    let k = perm(&mut g, P0, GKEY);
    let ls = labels(&mut g, w);
    assert!(ls.iter().any(|x| x.starts_with("{2}, {T}: all creatures get +2/+2")), "{ls:?}");
    let ls = labels(&mut g, k);
    assert!(ls.iter().any(|x| x.starts_with("{3}, {T}: untap target artifact")), "{ls:?}");
}

#[test]
fn an_activation_costs_two_taps_weaponry_and_pumps_every_creature_for_as_long_as_it_stays_tapped() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    let (mine, theirs) = (token(&mut g, P0, 2), token(&mut g, P1, 3));
    let (m0, t0) = (size(&g, mine), size(&g, theirs));
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, w);
    person(&mut g, vec![a], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert!(g.perm(w).tapped, "{{T}} paid");
    assert_eq!(pool_total(&g, P0), 1, "{{2}} paid from the pool");
    assert_eq!(size(&g, mine), (m0.0 + 2, m0.1 + 2));
    assert_eq!(size(&g, theirs), (t0.0 + 2, t0.1 + 2), "an opponent's creature too");
    let late = token(&mut g, P2, 1);
    assert_eq!(epow(&g, late), 1 + 2, "a creature that enters later");
}

#[test]
fn refusals_spend_nothing() {
    // tapped
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).tapped = true;
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, w);
    let h = person(&mut g, vec![a], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert_eq!(pool_total(&g, P0), 3, "nothing paid: tapped");
    assert!(!h.told_kind("invalid").is_empty(), "{:?}", h.told());
    assert_eq!(pump_count(&g, w), 0);
    // short of mana
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    pool(&mut g, P0, &[('C', 1)]);
    let a = use_json(&g, w);
    person(&mut g, vec![a], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert!(!g.perm(w).tapped);
    assert_eq!(pool_total(&g, P0), 1);
    // lost its abilities: not listed, and the function itself refuses
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).neutered = true;
    assert!(labels(&mut g, w).iter().all(|x| !x.contains("+2/+2")));
    // Pithing Needle naming it: not listed
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, W);
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    assert!(labels(&mut g, w).is_empty(), "no activated ability while the Needle names it");
    // an artifact animated this turn is summoning sick and cannot pay {T}
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    pool(&mut g, P0, &[('C', 3)]);
    g.perm_mut(w).sick = true;
    g.perm_mut(w).data.set(DataKey::Anim, Val::Bool(true));
    g.perm_mut(w).pow = 3;
    g.perm_mut(w).tgh = 3;
    assert!(g.is_creature(w), "animated");
    let a = use_json(&g, w);
    let h = person(&mut g, vec![a], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert!(!g.perm(w).tapped && pool_total(&g, P0) == 3, "{:?}", h.told());
}

#[test]
fn galvanic_key_costs_three_taps_and_untaps_the_artifact_the_person_picks_even_an_opponents_or_itself() {
    // Sol Ring of the opponent
    let mut g = tbl();
    let k = perm(&mut g, P0, GKEY);
    let theirs = perm(&mut g, P1, "Arcane Signet");
    g.perm_mut(theirs).tapped = true;
    pool(&mut g, P0, &[('C', 4)]);
    let a = use_json(&g, k);
    let h = person(&mut g, vec![a], "{3}, {T}", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" {
            r.choices.iter().position(|c| c.contains("Arcane Signet"))
        } else {
            None
        }
    });
    main_phase(&mut g);
    assert!(prompts(&h).iter().any(|p| p == "Galvanic Key: untap which artifact?"), "{:?}", prompts(&h));
    assert!(!g.perm(theirs).tapped, "an opponent's artifact");
    assert!(g.perm(k).tapped, "the Key is tapped by the cost");
    assert_eq!(pool_total(&g, P0), 1, "{{3}} paid");
    // itself, and only tapped artifacts and itself are offered
    let mut g = tbl();
    let k = perm(&mut g, P0, GKEY);
    perm(&mut g, P0, "Arcane Signet"); // untapped: not a target
    let ring = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, k);
    person(&mut g, vec![a], "{3}, {T}", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" {
            assert_eq!(r.choices.len(), 3, "Sol Ring, the Key and cancel: {:?}", r.choices);
            assert!(r.choices.iter().all(|c| !c.contains("Arcane Signet")));
            r.choices.iter().position(|c| c.contains("Galvanic Key"))
        } else {
            None
        }
    });
    main_phase(&mut g);
    assert!(!g.perm(k).tapped, "it untapped itself");
    assert!(g.perm(ring).tapped);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn galvanic_key_refusals_and_cancelling_spend_nothing() {
    // short of {3}
    let mut g = tbl();
    let k = perm(&mut g, P0, GKEY);
    let ring = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    pool(&mut g, P0, &[('C', 2)]);
    let a = use_json(&g, k);
    let h = person(&mut g, vec![a], "{3}, {T}", |_| None);
    main_phase(&mut g);
    assert!(!g.perm(k).tapped && g.perm(ring).tapped && pool_total(&g, P0) == 2);
    assert!(h.told_kind("invalid").iter().any(|t| t.contains("Galvanic Key")), "{:?}", h.told());
    // cancelling the target
    let mut g = tbl();
    let k = perm(&mut g, P0, GKEY);
    let ring = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, k);
    person(&mut g, vec![a], "{3}, {T}", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" { Some(r.choices.len() - 1) } else { None }
    });
    main_phase(&mut g);
    assert!(!g.perm(k).tapped && g.perm(ring).tapped);
    assert_eq!(pool_total(&g, P0), 3, "nothing paid");
    // lost its abilities: not listed
    let mut g = tbl();
    let k = perm(&mut g, P0, GKEY);
    g.perm_mut(k).neutered = true;
    assert!(labels(&mut g, k).is_empty());
}

// ======================================================== the loop by hand
fn loop_table() -> (Game, PermId, PermId, PermId, PermId) {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    let key = perm(&mut g, P0, VKEY);
    let (mine, theirs) = (token(&mut g, P0, 2), token(&mut g, P1, 3));
    (g, w, key, mine, theirs)
}

#[test]
fn a_person_runs_the_loop_activate_answer_with_a_key_activate_again_and_the_pumps_stack() {
    let (mut g, w, key, mine, theirs) = loop_table();
    let (m0, t0) = (size(&g, mine), size(&g, theirs));
    pool(&mut g, P0, &[('C', 5)]); // {2} + {1} + {2}
    let (aw, ak) = (use_json(&g, w), use_json(&g, key));
    let h = person(&mut g, vec![aw.clone(), ak, aw], "{", |r| {
        if r.prompt == "Voltaic Key: untap which artifact?" {
            r.choices.iter().position(|c| c.contains(W))
        } else {
            None
        }
    });
    main_phase(&mut g);
    let ps = prompts(&h);
    assert!(
        ps.iter().filter(|p| p.starts_with("You activate Thran Weaponry")).count() >= 1,
        "the person holds priority on their own activation with a Key ready: {ps:?}"
    );
    assert_eq!(pump_count(&g, w), 2, "two activations resolved with Weaponry tapped: {ps:?}");
    assert!(g.perm(w).tapped && g.perm(key).tapped);
    assert_eq!(pool_total(&g, P0), 0, "{{2}} + {{1}} + {{2}}");
    assert_eq!(size(&g, mine), (m0.0 + 4, m0.1 + 4));
    assert_eq!(size(&g, theirs), (t0.0 + 4, t0.1 + 4), "the effect is symmetric");
}

#[test]
fn with_a_galvanic_key_too_a_person_gets_three_activations() {
    let (mut g, w, key, mine, _theirs) = loop_table();
    let gk = perm(&mut g, P0, GKEY);
    let m0 = size(&g, mine);
    pool(&mut g, P0, &[('C', 10)]); // 3 x {2} + {1} + {3}
    let (aw, ak, ag) = (use_json(&g, w), use_json(&g, key), use_json(&g, gk));
    person(&mut g, vec![aw.clone(), ak, aw.clone(), ag, aw], "{", |r| {
        if r.prompt.ends_with(": untap which artifact?") { r.choices.iter().position(|c| c.contains(W)) } else { None }
    });
    main_phase(&mut g);
    assert_eq!(pump_count(&g, w), 3);
    assert_eq!(size(&g, mine), (m0.0 + 6, m0.1 + 6));
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_key_used_after_the_activation_resolved_ends_that_pump() {
    // not the loop: activate, let it resolve (+2/+2), then untap Weaponry with the Key: the effect ends
    let (mut g, w, key, mine, _theirs) = loop_table();
    let m0 = size(&g, mine);
    g.perm_mut(key).tapped = true; // no Key ready in response: the activation just resolves
    pool(&mut g, P0, &[('C', 3)]);
    let aw = use_json(&g, w);
    person(&mut g, vec![aw], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert_eq!(size(&g, mine), (m0.0 + 2, m0.1 + 2));
    g.perm_mut(key).tapped = false;
    let ak = use_json(&g, key);
    person(&mut g, vec![ak], "{1}, {T}", |r| {
        if r.prompt == "Voltaic Key: untap which artifact?" {
            r.choices.iter().position(|c| c.contains(W))
        } else {
            None
        }
    });
    main_phase(&mut g);
    assert!(!g.perm(w).tapped);
    assert_eq!(size(&g, mine), m0, "Weaponry untapped: the +2/+2 is gone");
}

// ======================================================== echo and the untap step
#[test]
fn echo_a_person_is_asked_and_pays_four_or_the_weaponry_is_sacrificed() {
    for (pays, left) in [(true, 1), (false, 0)] {
        let mut g = tbl();
        perm(&mut g, P0, W);
        pool(&mut g, P0, &[('C', 4)]);
        // the one question that matters: yes or no to the echo; everything else passes
        let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            if r.prompt == ECHO {
                if pays { Answer::Pick(0) } else { Answer::Pick(1) }
            } else if r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Decline
            }
        }));
        g.humans.add(P0, h.clone());
        g.active = Some(P0);
        turn::upkeep(&mut g, P0).unwrap();
        assert!(prompts(&h).iter().any(|p| p == ECHO), "{:?}", prompts(&h));
        assert_eq!(perms_named(&g, P0, W).len(), left, "echo {}", if pays { "paid" } else { "not paid" });
        assert_eq!(pool_total(&g, P0), if pays { 0 } else { 4 }, "nothing is spent when it is not paid");
    }
}

#[test]
fn echo_is_not_asked_again_at_the_next_upkeep() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    pool(&mut g, P0, &[('C', 4)]);
    let h = person(&mut g, vec![], "{", |r| if r.prompt == ECHO { Some(0) } else { None });
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    assert!(g.perm(w).on_bf);
    let before = prompts(&h).iter().filter(|p| *p == ECHO).count();
    assert_eq!(before, 1);
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(prompts(&h).iter().filter(|p| *p == ECHO).count(), 1, "asked once");
    assert!(g.perm(w).on_bf);
}

/// Karn's mana trigger and the echo wait together at the upkeep; the person orders them
fn echo_with_karn(first: &'static str) -> (Game, Arc<ScriptHuman>) {
    let mut g = tbl();
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    perm(&mut g, P0, "Skullclamp");
    perm(&mut g, P0, "Ratchet Bomb"); // five artifacts: Karn's trigger makes {C}x5, which nothing else here makes
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.prompt == "Your triggers: which resolves first?" {
            return Answer::Pick(r.choices.iter().position(|c| c.contains(first)).unwrap_or(0));
        }
        if r.prompt == ECHO {
            return Answer::Pick(0);
        }
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Decline }
    }));
    g.humans.add(P0, h.clone());
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    (g, h)
}

#[test]
fn a_person_orders_karns_trigger_before_the_echo_and_pays_it_with_his_mana() {
    let (g, h) = echo_with_karn("Karn");
    assert!(prompts(&h).iter().any(|p| p == "Your triggers: which resolves first?"), "{:?}", prompts(&h));
    assert_eq!(perms_named(&g, P0, W).len(), 1, "Karn's mana first: the echo is paid with it");
    assert_eq!(g.player(P0).pool.total(), 1, "five {{C}} from Karn, four paid: {:?}", prompts(&h));
}

#[test]
fn a_person_who_resolves_the_echo_first_has_no_mana_for_it_and_loses_weaponry() {
    let (g, h) = echo_with_karn("Weaponry");
    assert!(
        perms_named(&g, P0, W).is_empty(),
        "the echo came first: nothing to pay with, sacrificed. {:?}",
        prompts(&h)
    );
}

#[test]
fn the_untap_step_asks_a_person_whether_to_untap_weaponry() {
    for (answer, tapped_after) in [(Answer::Pick(1), true), (Answer::Pick(0), false)] {
        let mut g = tbl();
        let w = perm(&mut g, P0, W);
        g.perm_mut(w).data.set(DataKey::Echo, Val::Str("done"));
        let c = token(&mut g, P1, 2);
        let base = size(&g, c);
        g.perm_mut(w).tapped = true;
        sim_core::impls::kr_weaponry::resolve_pump(&mut g, w);
        let ans = answer.clone();
        let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            if r.prompt == UNTAP {
                ans.clone()
            } else if r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Decline
            }
        }));
        g.humans.add(P0, h.clone());
        turn::step_start(&mut g, P0).unwrap();
        assert!(prompts(&h).iter().any(|p| p == UNTAP), "{:?}", prompts(&h));
        assert_eq!(g.perm(w).tapped, tapped_after);
        let bonus = if tapped_after { 2 } else { 0 };
        assert_eq!(size(&g, c), (base.0 + bonus, base.1 + bonus), "the pump holds only while it stays tapped");
    }
}

#[test]
fn unwinding_clocks_untap_in_an_opponents_untap_step_is_not_a_choice() {
    let mut g = tbl();
    perm(&mut g, P0, "Unwinding Clock");
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).tapped = true;
    sim_core::impls::kr_weaponry::resolve_pump(&mut g, w);
    let h = seat(&mut g, P0, vec![]);
    turn::step_start(&mut g, P1).unwrap();
    assert!(!g.perm(w).tapped, "untapped");
    assert_eq!(pump_count(&g, w), 0);
    assert!(prompts(&h).iter().all(|p| p != UNTAP), "{:?}", prompts(&h));
    let _ = (zones::die, card_name, apply);
}
