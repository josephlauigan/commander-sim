//! Thran Weaponry and Galvanic Key played by a person (human/abilities.rs `weaponry`, `galvanic_key`, `untap_key`;
//! impls/kr_weaponry.rs for the echo, the untap choice and the priority window): the options are listed, cost what the
//! Oracle text says, refuse without spending anything, and a person can run the loop by hand: activate Weaponry, answer
//! with a Key on it, activate it again, and let them resolve.

mod play_common;
use play_common::*;
use sim_core::engine::values::{card_name, epow, etgh};
use sim_core::engine::{turn, zones};
use sim_core::human::human::{AbilityKind, abilities_of, apply};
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
    let mut g = table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"]);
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
    assert_eq!(epow(&g, late), 1, "a creature that enters later gets nothing from an effect that already began");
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
        g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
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

// ======================================================== fixes after the adversarial review
/// a person who is shown the game at every question: `f` sees it with the request (`Human::ask` has the `&Game`)
type Look = Box<dyn Fn(&Game, &Request) + Send + Sync>;

struct Spy {
    inner: Arc<ScriptHuman>,
    f: Look,
}

impl sim_core::control::Human for Spy {
    fn ask(&self, g: &Game, seat: PlayerId, req: Request) -> Answer {
        (self.f)(g, &req);
        self.inner.ask(g, seat, req)
    }
    fn tell(&self, seat: PlayerId, kind: sim_core::sym::Sym, text: &str) {
        self.inner.tell(seat, kind, text)
    }
}

// ---- F3: state-based actions run before the next priority
#[test]
fn a_creature_that_needed_the_pump_is_dead_before_the_next_priority_prompt_after_the_key_untaps_weaponry() {
    let mut g = tbl();
    let c = token(&mut g, P0, 1);
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
    let key = perm(&mut g, P0, VKEY);
    g.perm_mut(w).tapped = true;
    sim_core::impls::kr_weaponry::resolve_pump(&mut g, w); // the creature is 3/3
    perm(&mut g, P1, "Elesh Norn, Grand Cenobite"); // -2/-2 for it: 1/1 overall
    assert!(g.perm(c).on_bf);
    pool(&mut g, P0, &[('C', 3)]);
    let (ak, aw) = (use_json(&g, key), use_json(&g, w));
    let seen: Arc<std::sync::Mutex<Vec<bool>>> = Arc::new(std::sync::Mutex::new(vec![]));
    let s2 = seen.clone();
    let n = AtomicUsize::new(0);
    let actions = [ak, aw];
    let inner = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            let i = n.fetch_add(1, Ordering::SeqCst);
            return Answer::Action(actions.get(i).cloned().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if r.prompt.ends_with(": which ability?") {
            return Answer::Pick(0);
        }
        if r.prompt == "Voltaic Key: untap which artifact?" {
            return Answer::Pick(r.choices.iter().position(|c| c.contains(W)).unwrap());
        }
        Answer::Pick(0)
    }));
    g.humans.add(
        P0,
        Arc::new(Spy {
            inner,
            f: Box::new(move |g, r| {
                if r.kind == "priority" {
                    s2.lock().unwrap().push(g.perm(c).on_bf);
                }
            }),
        }),
    );
    main_phase(&mut g);
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.first(), Some(&true), "alive at the first prompt: {seen:?}");
    assert_eq!(seen.get(1), Some(&false), "dead before the next prompt, with the Key resolved: {seen:?}");
    assert!(!g.perm(c).on_bf);
}

// ---- F5: no choice without the ability
#[test]
fn a_weaponry_that_lost_its_abilities_offers_no_untap_choice_and_gets_it_back_with_them() {
    for (neutered, asked) in [(true, false), (false, true)] {
        let mut g = tbl();
        let w = perm(&mut g, P0, W);
        g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
        g.perm_mut(w).tapped = true;
        g.perm_mut(w).neutered = neutered;
        let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
            if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(1) }
        }));
        g.humans.add(P0, h.clone());
        turn::step_start(&mut g, P0).unwrap();
        assert_eq!(prompts(&h).iter().any(|p| p == UNTAP), asked, "{:?}", prompts(&h));
        assert_eq!(g.perm(w).tapped, asked, "untapped without a choice, or kept tapped by the answer");
    }
}

// ---- F10: targets
#[test]
fn a_key_menu_does_not_list_an_artifact_its_own_controller_cannot_target() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).tapped = true;
    let cloak = perm(&mut g, P0, "Whispersilk Cloak");
    g.perm_mut(cloak).attached = Some(w);
    let ring = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    let key = perm(&mut g, P0, GKEY);
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, key);
    person(&mut g, vec![a], "{3}, {T}", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" {
            assert!(r.choices.iter().all(|c| !c.contains(W)), "shroud: {:?}", r.choices);
            assert!(r.choices.iter().any(|c| c.contains("Sol Ring")));
        }
        None
    });
    main_phase(&mut g);
    assert!(g.perm(w).tapped);
}

// ---- F11: Forensic Gadgeteer
#[test]
fn forensic_gadgeteer_discounts_weaponry_and_galvanic_key() {
    // Galvanic Key {3} -> {2}, exactly two in the pool
    let mut g = tbl();
    perm(&mut g, P0, "Forensic Gadgeteer");
    let key = perm(&mut g, P0, GKEY);
    let ring = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    pool(&mut g, P0, &[('C', 2)]);
    let a = use_json(&g, key);
    person(&mut g, vec![a], "{3}, {T}", |r| r.choices.iter().position(|c| c.contains("Sol Ring")));
    main_phase(&mut g);
    assert!(!g.perm(ring).tapped && g.perm(key).tapped, "activated for {{2}}");
    assert_eq!(pool_total(&g, P0), 0);
    // Weaponry {2} -> {1}
    let mut g = tbl();
    perm(&mut g, P0, "Forensic Gadgeteer");
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
    pool(&mut g, P0, &[('C', 1)]);
    let a = use_json(&g, w);
    person(&mut g, vec![a], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert!(g.perm(w).tapped);
    assert_eq!(pool_total(&g, P0), 0, "{{1}} paid");
    // control: no Gadgeteer, one mana is refused
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    pool(&mut g, P0, &[('C', 1)]);
    let a = use_json(&g, w);
    person(&mut g, vec![a], "{2}, {T}", |_| None);
    main_phase(&mut g);
    assert!(!g.perm(w).tapped);
}

// ---- F13: the neutered guard in the function itself, and Rings copies
#[test]
fn a_stale_handler_of_a_permanent_that_lost_its_abilities_refuses_and_spends_nothing() {
    for (name, cost) in [(W, 2), (VKEY, 1), (GKEY, 3)] {
        let mut g = tbl();
        let m = perm(&mut g, P0, name);
        let ring = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(ring).tapped = true;
        pool(&mut g, P0, &[('C', cost)]);
        let abilities = abilities_of(&mut g, P0, m).unwrap();
        let act = abilities
            .into_iter()
            .find_map(|(_, k)| if let AbilityKind::Extra(a) = k { Some(a) } else { None })
            .unwrap_or_else(|| panic!("no ability on {name}"));
        g.perm_mut(m).neutered = true;
        let why = act(&mut g, P0, m).unwrap();
        assert!(why.is_some_and(|w| w.contains("lost its abilities")), "{name}");
        assert!(!g.perm(m).tapped, "{name}: not tapped");
        assert_eq!(pool_total(&g, P0), cost, "{name}: nothing paid");
    }
}

#[test]
fn a_rings_of_brighthearth_copy_of_weaponrys_ability_adds_a_second_pump() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
    perm(&mut g, P0, "Rings of Brighthearth");
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    pool(&mut g, P0, &[('C', 4)]); // {2} + {2} for the copy
    let a = use_json(&g, w);
    let h = person(&mut g, vec![a], "{2}, {T}", |_| Some(0));
    main_phase(&mut g);
    assert!(prompts(&h).iter().any(|p| p.starts_with("Rings of Brighthearth: pay {2} to copy")), "{:?}", prompts(&h));
    assert_eq!(pump_count(&g, w), 2, "the copy and the original each resolved while Weaponry was tapped");
    assert_eq!(size(&g, c), (base.0 + 4, base.1 + 4));
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_rings_copy_of_a_key_untaps_a_second_artifact_the_person_picks() {
    for key_name in [VKEY, GKEY] {
        let mut g = tbl();
        let key = perm(&mut g, P0, key_name);
        perm(&mut g, P0, "Rings of Brighthearth");
        let (r1, r2) = (perm(&mut g, P0, "Sol Ring"), perm(&mut g, P0, "Mana Vault"));
        g.perm_mut(r1).tapped = true;
        g.perm_mut(r2).tapped = true;
        let cost = if key_name == VKEY { 1 } else { 3 };
        pool(&mut g, P0, &[('C', cost + 2)]);
        let a = use_json(&g, key);
        let label = if key_name == VKEY { "{1}, {T}" } else { "{3}, {T}" };
        let n = std::sync::atomic::AtomicUsize::new(0);
        person(&mut g, vec![a], label, move |r| {
            if r.prompt.contains("untap which artifact?") {
                // the first question is the original's target, the second the copy's
                let k = n.fetch_add(1, Ordering::SeqCst);
                let want = if k == 0 { "Sol Ring" } else { "Mana Vault" };
                r.choices.iter().position(|c| c.contains(want))
            } else {
                Some(0)
            }
        });
        main_phase(&mut g);
        assert!(!g.perm(r1).tapped && !g.perm(r2).tapped, "{key_name}: both untapped");
        assert_eq!(pool_total(&g, P0), 0);
    }
}

// ---- open question (b): a flash Key held only in hand, at the default auto-pass
#[test]
fn a_person_with_a_galvanic_key_only_in_hand_gets_priority_on_their_own_activation_and_can_flash_it_in() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    pool(&mut g, P0, &[('C', 9)]); // {2} + {2} for the Key + {3} + {2}
    let aw = use_json(&g, w);
    // activate, flash the Key in (it is the second permanent), untap Weaponry with it, activate again
    let acts = vec![aw.clone(), json!({"do": "cast", "card": 0}), json!({"do": "use", "perm": 1}), aw];
    let h = person(&mut g, acts, "{", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" {
            r.choices.iter().position(|c| c.contains(W))
        } else {
            None
        }
    });
    main_phase(&mut g);
    let ps = prompts(&h);
    assert!(ps.iter().any(|p| p.starts_with("You activate Thran Weaponry")), "{ps:?}");
    assert!(has_perm(&g, P0, GKEY), "the Key was flashed in with the activation on the stack: {ps:?}");
    assert_eq!(pump_count(&g, w), 2, "two activations resolved with Weaponry tapped: {ps:?}");
    assert_eq!(size(&g, c), (base.0 + 4, base.1 + 4));
    let _ = (card_name, epow, etgh);
}

// ======================================================== fixes after the second review
fn spy(g: &mut Game, inner: Arc<ScriptHuman>, f: impl Fn(&Game, &Request) + Send + Sync + 'static) {
    g.humans.add(P0, Arc::new(Spy { inner, f: Box::new(f) }));
}

// ---- N7: no priority between a completed untap effect and the state check
#[test]
fn a_rings_copy_of_tezzerets_untap_ends_the_pump_and_kills_before_the_copies_priority_prompt() {
    let mut g = tbl();
    let c = token(&mut g, P0, 1);
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
    g.perm_mut(w).tapped = true;
    sim_core::impls::kr_weaponry::resolve_pump(&mut g, w);
    perm(&mut g, P1, "Elesh Norn, Grand Cenobite"); // -2/-2: the pumped creature is 1/1 overall
    assert!(g.perm(c).on_bf);
    perm(&mut g, P0, "Rings of Brighthearth");
    let t = perm(&mut g, P0, "Tezzeret the Seeker");
    pool(&mut g, P0, &[('C', 2)]); // the Rings copy
    let seen: Arc<std::sync::Mutex<Vec<(String, bool)>>> = Arc::new(std::sync::Mutex::new(vec![]));
    let s2 = seen.clone();
    let a = use_json(&g, t);
    let n = AtomicUsize::new(0);
    let inner = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            let i = n.fetch_add(1, Ordering::SeqCst);
            return Answer::Action(if i == 0 { a.clone() } else { json!({"do": "pass"}) });
        }
        if r.prompt.ends_with(": which ability?") {
            return Answer::Pick(r.choices.iter().position(|c| c.contains("untap")).unwrap_or(0));
        }
        Answer::Pick(0)
    }));
    spy(&mut g, inner, move |g, r| {
        if r.kind == "priority" {
            s2.lock().unwrap().push((r.prompt.clone(), g.perm(c).on_bf));
        }
    });
    main_phase(&mut g);
    let seen = seen.lock().unwrap().clone();
    let copies =
        seen.iter().find(|(p, _)| p.contains("The copy of")).unwrap_or_else(|| panic!("no copies prompt: {seen:?}"));
    assert!(!copies.1, "dead before the copies prompt: {seen:?}");
    assert!(!g.perm(c).on_bf);
}

// ---- N5: artifact lands are targets
#[test]
fn the_key_menu_lists_artifact_lands_too() {
    let mut g = tbl();
    let key = perm(&mut g, P0, GKEY);
    let cit = lands(&mut g, P0, "Darksteel Citadel", 1, true)[0];
    let plain = lands(&mut g, P0, "Wastes", 1, true)[0];
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, key);
    let h = person(&mut g, vec![a], "{3}, {T}", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" {
            assert!(r.choices.iter().any(|c| c.contains("Darksteel Citadel")), "{:?}", r.choices);
            assert!(
                r.choices.iter().all(|c| !c.contains("Wastes")),
                "a nonartifact land is no target: {:?}",
                r.choices
            );
            r.choices.iter().position(|c| c.contains("Darksteel Citadel"))
        } else {
            None
        }
    });
    main_phase(&mut g);
    assert!(prompts(&h).iter().any(|p| p == "Galvanic Key: untap which artifact?"));
    assert!(!g.perm(cit).tapped, "the artifact land untapped");
    assert!(g.perm(plain).tapped);
    // an opposing artifact land is a target too, and an untapped one is not listed (only tapped artifacts and the Key)
    let mut g = tbl();
    let key = perm(&mut g, P0, GKEY);
    let theirs = lands(&mut g, P1, "Darksteel Citadel", 1, true)[0];
    lands(&mut g, P0, "Darksteel Citadel", 1, false); // untapped: not offered
    pool(&mut g, P0, &[('C', 3)]);
    let a = use_json(&g, key);
    person(&mut g, vec![a], "{3}, {T}", |r| {
        if r.prompt == "Galvanic Key: untap which artifact?" {
            assert_eq!(r.choices.iter().filter(|c| c.contains("Darksteel Citadel")).count(), 1, "{:?}", r.choices);
            r.choices.iter().position(|c| c.contains("Darksteel Citadel"))
        } else {
            None
        }
    });
    main_phase(&mut g);
    assert!(!g.perm(theirs).tapped, "an opponent's artifact land");
}

// ---- N6: ward
#[test]
fn a_key_on_an_opposing_warded_artifact_pays_the_ward_or_does_nothing() {
    for (pays, untapped) in [(true, true), (false, false)] {
        let mut g = tbl();
        let key = perm(&mut g, P0, GKEY);
        let cube = perm(&mut g, P1, "Cosmic Cube"); // ward {2}
        g.perm_mut(cube).tapped = true;
        pool(&mut g, P0, &[('C', 5)]); // {3} for the Key, {2} for the ward
        let a = use_json(&g, key);
        let h = person(&mut g, vec![a], "{3}, {T}", move |r| {
            if r.prompt == "Galvanic Key: untap which artifact?" {
                r.choices.iter().position(|c| c.contains("Cosmic Cube"))
            } else if r.prompt.contains("ward") {
                Some(if pays { 0 } else { 1 })
            } else {
                None
            }
        });
        main_phase(&mut g);
        assert!(prompts(&h).iter().any(|p| p.contains("ward")), "{:?}", prompts(&h));
        assert_eq!(!g.perm(cube).tapped, untapped, "ward {}", if pays { "paid" } else { "declined" });
        assert_eq!(pool_total(&g, P0), if pays { 0 } else { 2 });
        assert!(g.perm(key).tapped, "the Key's cost was paid either way");
    }
}

// ---- N4: Disruptor Flute in practice
#[test]
fn a_disruptor_flute_stops_the_persons_activations_without_a_payment() {
    for name in [W, VKEY, GKEY] {
        let mut g = tbl();
        let m = perm(&mut g, P0, name);
        g.perm_mut(m).data.set(DataKey::Echo, Val::Player(P0));
        let f = perm(&mut g, P1, "Disruptor Flute");
        let c = card(&g, name);
        g.flutes.push((f, c));
        let ring = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(ring).tapped = true;
        pool(&mut g, P0, &[('C', 3)]);
        let a = use_json(&g, m);
        let h = person(&mut g, vec![a], "{", |_| None);
        main_phase(&mut g);
        assert!(!g.perm(m).tapped, "{name}: not activated");
        assert_eq!(pool_total(&g, P0), 3, "{name}: nothing paid");
        assert!(h.told_kind("invalid").iter().any(|t| t.contains("Disruptor Flute")), "{name}: {:?}", h.told());
    }
}

// ---- the shroud test with a prompt and a legal-target control
#[test]
fn the_key_menu_is_asked_and_leaves_out_a_shrouded_weaponry_but_lists_it_when_nothing_shrouds_it() {
    for (cloaked, listed) in [(true, false), (false, true)] {
        let mut g = tbl();
        let w = perm(&mut g, P0, W);
        g.perm_mut(w).tapped = true;
        if cloaked {
            let cloak = perm(&mut g, P0, "Whispersilk Cloak");
            g.perm_mut(cloak).attached = Some(w);
        }
        let ring = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(ring).tapped = true;
        let key = perm(&mut g, P0, GKEY);
        pool(&mut g, P0, &[('C', 3)]);
        let a = use_json(&g, key);
        let h = person(&mut g, vec![a], "{3}, {T}", move |r| {
            if r.prompt == "Galvanic Key: untap which artifact?" {
                assert_eq!(r.choices.iter().any(|c| c.contains(W)), listed, "{:?}", r.choices);
                r.choices.iter().position(|c| c.contains("Sol Ring"))
            } else {
                None
            }
        });
        main_phase(&mut g);
        assert!(prompts(&h).iter().any(|p| p == "Galvanic Key: untap which artifact?"), "the menu must be asked");
        assert!(!g.perm(ring).tapped, "the Key resolved on the legal target");
    }
}

// ---- Rings copies of the corrected pump: a creature entering between the original and its copy
#[test]
fn a_rings_copy_covers_the_creatures_there_when_it_resolves_not_those_of_the_first_activation() {
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0));
    perm(&mut g, P0, "Rings of Brighthearth");
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    pool(&mut g, P0, &[('C', 4)]);
    let a = use_json(&g, w);
    person(&mut g, vec![a], "{2}, {T}", |_| Some(0));
    main_phase(&mut g);
    assert_eq!(pump_count(&g, w), 2);
    assert_eq!(
        size(&g, c),
        (base.0 + 4, base.1 + 4),
        "both the copy and the original covered the creature that was there"
    );
    let late = token(&mut g, P1, 2);
    assert_eq!(size(&g, late), base, "a creature that enters after both gets nothing");
}

// ---- F10: the target is re-checked as the ability resolves (a real response from the table)
#[test]
fn an_opposing_artifact_that_phases_out_in_response_is_not_untapped() {
    for (respond, untapped) in [(true, false), (false, true)] {
        let mut g = tbl();
        let key = perm(&mut g, P0, GKEY);
        let signet = perm(&mut g, P1, "Arcane Signet");
        g.perm_mut(signet).tapped = true;
        pool(&mut g, P0, &[('C', 3)]);
        g.player_mut(P1).hand.clear();
        hand(&mut g, P1, &["Teferi's Protection"]);
        pool(&mut g, P1, &[('W', 1), ('C', 2)]);
        let done = std::sync::Mutex::new(false);
        let h1 = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            if r.kind == "priority" {
                let mut d = done.lock().unwrap();
                if respond && !*d && r.prompt.contains("activates Galvanic Key") {
                    *d = true;
                    return Answer::Action(json!({"do": "cast", "card": 0}));
                }
                return Answer::Action(json!({"do": "pass"}));
            }
            Answer::Pick(0)
        }));
        h1.set_autopass("all");
        g.humans.add(P1, h1.clone());
        let a = use_json(&g, key);
        person(&mut g, vec![a], "{3}, {T}", |r| {
            if r.prompt == "Galvanic Key: untap which artifact?" {
                r.choices.iter().position(|c| c.contains("Arcane Signet"))
            } else {
                None
            }
        });
        main_phase(&mut g);
        assert!(g.perm(key).tapped, "the Key's cost was paid");
        assert_eq!(pool_total(&g, P0), 0);
        assert_eq!(
            !g.perm(signet).tapped,
            untapped,
            "Teferi's Protection {}",
            if respond { "cast: phased out, not untapped" } else { "not cast: untapped" }
        );
        if respond {
            assert!(g.perm(signet).phased, "the response happened: {:?}", h1.told());
        }
    }
}
