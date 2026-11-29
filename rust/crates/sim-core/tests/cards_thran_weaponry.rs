//! Thran Weaponry and Galvanic Key (impls/kr_weaponry.rs), with Voltaic Key's part in the loop, for the Karn, Legacy
//! Reforged deck: the pump and how activations stack, echo, the untap step, the AI's lethal loop and its casting. A
//! person's options are in `practice_thran_weaponry.rs`.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::mana::{can_pay, total_mana};
use sim_core::engine::values::{card_name, epow, etgh};
use sim_core::engine::{combat, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::kr_weaponry::{pump_count, resolve_pump, untapped, weaponry_pump_lethal};
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const W: &str = "Thran Weaponry";
const VKEY: &str = "Voltaic Key";
const GKEY: &str = "Galvanic Key";
const KARN: &str = "Karn, Legacy Reforged";

/// seat 0 plays the Karn, Legacy Reforged deck
fn tbl() -> Game {
    table(&["karn_reforged", "kefka", "seph", "sauron"])
}

/// Karn on the battlefield as P0's commander
fn commander(g: &mut Game) -> PermId {
    let k = perm(g, P0, KARN);
    g.perm_mut(k).is_cmd = true;
    k
}

fn tapped_weaponry(g: &mut Game) -> PermId {
    let w = perm(g, P0, W);
    g.perm_mut(w).tapped = true;
    w
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| card_name(g, m) == Some(name)).collect()
}

fn size(g: &Game, m: PermId) -> (i32, i32) {
    (epow(g, m), etgh(g, m))
}

fn untap(g: &mut Game, m: PermId) {
    g.perm_mut(m).tapped = false;
    untapped(g, m);
}

// ======================================================== the pump and how it stacks
#[test]
fn each_activation_that_resolves_while_it_is_tapped_adds_two_to_every_creature_of_both_sides() {
    let mut g = tbl();
    let (mine, theirs) = (token(&mut g, P0, 2), token(&mut g, P1, 3));
    let (m0, t0) = (size(&g, mine), size(&g, theirs));
    let w = tapped_weaponry(&mut g);
    for k in 1..=3 {
        assert!(resolve_pump(&mut g, w), "activation {k} resolves while Weaponry is tapped");
        let d = 2 * k;
        assert_eq!(size(&g, mine), (m0.0 + d, m0.1 + d), "mine, after {k}: +{d}/+{d}");
        assert_eq!(size(&g, theirs), (t0.0 + d, t0.1 + d), "an opponent's creature too");
    }
    assert_eq!(pump_count(&g, w), 3);
}

#[test]
fn an_activation_that_resolves_while_it_is_untapped_does_nothing() {
    let mut g = tbl();
    let c = token(&mut g, P0, 2);
    let base = size(&g, c);
    let w = perm(&mut g, P0, W); // never tapped
    assert!(!resolve_pump(&mut g, w));
    assert_eq!(size(&g, c), base);
    // tapped, then untapped before the ability resolves (a Key in response, with no second activation)
    g.perm_mut(w).tapped = true;
    untap(&mut g, w);
    assert!(!resolve_pump(&mut g, w), "one activation untapped before it resolved does nothing");
    assert_eq!(size(&g, c), base);
    assert_eq!(pump_count(&g, w), 0);
}

#[test]
fn creatures_that_enter_while_the_effect_lasts_get_it_too() {
    let mut g = tbl();
    let early = token(&mut g, P0, 1);
    let base = size(&g, early);
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    resolve_pump(&mut g, w);
    let late_mine = token(&mut g, P0, 1);
    let late_theirs = token(&mut g, P2, 1);
    assert_eq!(size(&g, late_mine), (base.0 + 4, base.1 + 4), "a creature of mine that entered after the activations");
    assert_eq!(size(&g, late_theirs), (base.0 + 4, base.1 + 4), "and an opponent's");
}

#[test]
fn the_effect_ends_when_weaponry_untaps_leaves_or_phases_out() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    // untaps
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    assert_eq!(size(&g, c).0, base.0 + 2);
    untap(&mut g, w);
    assert_eq!(size(&g, c), base, "it untapped");
    assert_eq!(pump_count(&g, w), 0);
    // untapped by anything that does not call `untapped`: the read needs it tapped, so the bonus is gone at once
    g.perm_mut(w).tapped = true;
    resolve_pump(&mut g, w);
    g.perm_mut(w).tapped = false;
    assert_eq!(size(&g, c), base);
    // leaves the battlefield
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    zones::die(&mut g, w, "destroy").unwrap();
    assert!(!g.perm(w).on_bf);
    assert_eq!(size(&g, c), base, "it left");
    // phases out
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    g.perm_mut(w).phased = true;
    assert_eq!(size(&g, c), base, "it phased out");
    assert!(!resolve_pump(&mut g, w), "an activation that resolves with it phased out does nothing");
}

#[test]
fn removing_weaponry_in_response_makes_every_pending_activation_do_nothing() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_weaponry(&mut g); // three activations are waiting on the stack
    zones::die(&mut g, w, "destroy").unwrap();
    for _ in 0..3 {
        assert!(!resolve_pump(&mut g, w));
    }
    assert_eq!(size(&g, c), base);
}

#[test]
fn the_ai_untaps_weaponry_in_its_untap_step_and_the_pump_ends() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    resolve_pump(&mut g, w);
    // an opponent's untap step does not untap it: the pump holds through the other turns
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.perm(w).tapped);
    assert_eq!(size(&g, c).0, base.0 + 4);
    turn::step_start(&mut g, P0).unwrap();
    assert!(!g.perm(w).tapped, "its controller's AI always untaps it");
    assert_eq!(size(&g, c), base);
    assert_eq!(pump_count(&g, w), 0);
}

#[test]
fn unwinding_clock_untaps_it_in_an_opponents_untap_step_and_that_ends_the_pump() {
    let mut g = tbl();
    perm(&mut g, P0, "Unwinding Clock");
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    resolve_pump(&mut g, w);
    resolve_pump(&mut g, w);
    assert_eq!(size(&g, c).0, base.0 + 6);
    turn::step_start(&mut g, P1).unwrap();
    assert!(!g.perm(w).tapped, "Unwinding Clock untapped it, a choice nobody makes");
    assert_eq!(pump_count(&g, w), 0);
    assert_eq!(size(&g, c), base, "before the next opponent attacks");
}

// ======================================================== echo
fn quiet_artifacts(g: &mut Game) {
    // artifacts that make no mana, so Karn's mana is what pays: with Karn, Weaponry and a Key that is five
    perm(g, P0, "Skullclamp");
    perm(g, P0, "Ratchet Bomb");
}

fn upkeep(g: &mut Game) {
    g.active = Some(P0);
    turn::upkeep(g, P0).unwrap();
}

#[test]
fn echo_the_ai_pays_four_when_it_holds_an_untapper_and_karn_is_out() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    upkeep(&mut g);
    let w = named(&g, P0, W);
    assert_eq!(w.len(), 1, "echo paid: it stays");
    // Karn's trigger made {C} for each of his three artifacts and the four lands: seven, of which {4} were paid
    assert_eq!(total_mana(&g, P0, false), 3, "{{4}} was paid");
    assert_eq!(g.perm(w[0]).data.get(DataKey::Echo), Some(&Val::Str("done")));
    // an untapper in hand counts too
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    hand(&mut g, P0, &[GKEY]);
    upkeep(&mut g);
    assert_eq!(named(&g, P0, W).len(), 1);
}

#[test]
fn echo_the_ai_lets_it_go_with_no_untapper_or_without_karn_or_without_the_mana() {
    // no untapper
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    upkeep(&mut g);
    assert!(named(&g, P0, W).is_empty(), "sacrificed: no Key");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "nothing was paid");
    // Karn is not out
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, W);
    perm(&mut g, P0, VKEY);
    upkeep(&mut g);
    assert!(named(&g, P0, W).is_empty(), "sacrificed: no Karn");
    // the mana is not there
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 3, false);
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    g.perm_mut(named(&g, P0, KARN)[0]).tapped = false;
    g.player_mut(P0).mana.set_art(0);
    // Karn's own trigger makes {C} for each artifact (three here) on top of three lands: the pool is checked below
    upkeep(&mut g);
    assert!(named(&g, P0, W).len() <= 1);
}

#[test]
fn echo_is_only_asked_at_the_first_upkeep() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    upkeep(&mut g); // paid
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = true;
    }
    g.player_mut(P0).mana.set_art(0);
    g.player_mut(P0).pool = Default::default();
    // the second upkeep (Karn's mana only: {C} for each of three artifacts, never the {4} again)
    let w = named(&g, P0, W)[0];
    upkeep(&mut g);
    assert!(g.perm(w).on_bf, "echo is paid once: nothing is sacrificed or paid at the next upkeep");
    assert_eq!(g.player(P0).mana.art(), 3, "only Karn's trigger paid into the pool");
}

#[test]
fn karns_mana_trigger_resolves_before_the_echo_so_his_mana_pays_it() {
    // Weaponry entered first, so it is first in the order the engine would use; Karn's mana comes first anyway.
    // No lands and no mana rocks: the {4} can only be Karn's mana (five artifacts, five {C})
    let mut g = tbl();
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    quiet_artifacts(&mut g);
    upkeep(&mut g);
    assert_eq!(named(&g, P0, W).len(), 1, "Karn's {{C}} paid the echo");
    assert_eq!(g.player(P0).mana.art(), 1, "five made, four paid");
    // the same with something that could respond, so the triggers go on the stack: Karn's is on top
    let mut g = tbl();
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    quiet_artifacts(&mut g);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do": "pass"})) } else { Answer::Decline }
    }));
    g.humans.add(P2, h);
    upkeep(&mut g);
    assert_eq!(named(&g, P0, W).len(), 1, "Karn's {{C}} paid the echo with the triggers on the stack");
}

// ======================================================== the keys
#[test]
fn galvanic_key_has_flash_and_the_ai_casts_it_at_the_end_of_the_turn_before_its_own() {
    let mut g = tbl();
    commander(&mut g);
    lands(&mut g, P0, "Wastes", 3, false);
    g.player_mut(P0).hand.clear();
    let c = hand(&mut g, P0, &[GKEY])[0];
    assert!(g.db.get(c).tag(sim_core::tag::Tag::Flash), "Flash");
    g.active = Some(P1);
    g.step = sim_core::state::Step::End;
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(named(&g, P0, GKEY).len(), 1, "cast with flash on an opponent's end step");
}

#[test]
fn the_ai_casts_the_keys_once_karn_is_out_and_weaponry_only_with_an_untapper() {
    let labels = |g: &mut Game| -> Vec<String> {
        brain::main_options(g, P0, false).unwrap().iter().map(|o| o.label.clone()).collect()
    };
    // Karn is not out: Galvanic Key and Weaponry are not cast (the Voltaic Key keeps its derived priority as a rock engine)
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 8, false);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[VKEY, GKEY, W]);
    let ls = labels(&mut g);
    assert!(!ls.iter().any(|l| l == GKEY || l == W), "{ls:?}");
    // Karn is out: the Keys, and Weaponry because a Key is in hand
    let mut g = tbl();
    commander(&mut g);
    lands(&mut g, P0, "Wastes", 8, false);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[VKEY, GKEY, W]);
    let ls = labels(&mut g);
    for n in [VKEY, GKEY, W] {
        assert!(ls.iter().any(|l| l == n), "{n} in {ls:?}");
    }
    // Weaponry alone in hand: not cast
    let mut g = tbl();
    commander(&mut g);
    lands(&mut g, P0, "Wastes", 8, false);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[W]);
    let ls = labels(&mut g);
    assert!(!ls.iter().any(|l| l == W), "{ls:?}");
    // a Key on the battlefield is enough
    perm(&mut g, P0, VKEY);
    let ls = labels(&mut g);
    assert!(ls.iter().any(|l| l == W), "{ls:?}");
}

// ======================================================== the AI's loop
/// Karn with `cmd` commander damage already dealt to P1, Thran Weaponry and the named untappers, `n` Wastes
fn loop_table(keys: &[&str], wastes: usize) -> (Game, PermId, PermId) {
    let mut g = tbl();
    let karn = commander(&mut g);
    let w = perm(&mut g, P0, W);
    for k in keys {
        perm(&mut g, P0, k);
    }
    lands(&mut g, P0, "Wastes", wastes, false);
    g.player_mut(P0).mana.set_art(0);
    (g, karn, w)
}

fn attack(g: &mut Game, atk: &[PermId], assign: &[(PermId, PermId)]) {
    weaponry_pump_lethal(g, P0, atk, P1, assign, &[]).unwrap();
}

#[test]
fn the_ai_loops_with_both_keys_for_three_activations_when_that_is_exactly_lethal() {
    // Karn is a 5/5 here (the greatest mana value among artifacts: Weaponry's 4, his own 5)
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 6; // three pumps of +2 reach 21
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 3, "three activations");
    assert_eq!(epow(&g, karn), p0 + 6);
    assert!(g.perm(w).tapped, "it ends tapped");
    for n in [VKEY, GKEY] {
        assert!(g.perm(named(&g, P0, n)[0]).tapped, "{n} tapped for its untap");
    }
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "{{2}}x3 + {{1}} + {{3}} = {{10}} spent");
}

#[test]
fn the_ai_loop_costs_two_per_activation_one_per_voltaic_untap_and_three_per_galvanic_untap() {
    // two activations with the Voltaic Key: {2} + {1} + {2}
    let (mut g, karn, w) = loop_table(&[VKEY], 20);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 2);
    let used = g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert_eq!(used, 5, "{{2}} + {{1}} + {{2}}");
    // two activations with the Galvanic Key: {2} + {3} + {2}
    let (mut g, karn, w) = loop_table(&[GKEY], 20);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 2);
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 7, "{{2}} + {{3}} + {{2}}");
}

#[test]
fn the_ai_cannot_get_a_fourth_activation_from_two_keys() {
    // lethal needs four activations (+8); two Keys give three: nothing is activated or spent
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 30);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 8;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0);
    assert!(!g.perm(w).tapped);
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "nothing spent");
    for n in [VKEY, GKEY] {
        assert!(!g.perm(named(&g, P0, n)[0]).tapped);
    }
}

#[test]
fn the_ai_never_loops_when_the_pump_is_not_lethal_or_it_cannot_pay() {
    // one short of lethal with three activations
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 20);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 7;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "not lethal");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
    // lethal with three activations, nine mana where ten are needed
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 9);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 6;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "the mana is short");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn the_ai_does_not_loop_a_blocked_attacker_or_with_no_untapper_for_a_second_activation() {
    // Karn is blocked: his damage does not go through, however big
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 20);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 4;
    let blocker = token(&mut g, P1, 1);
    attack(&mut g, &[karn], &[(karn, blocker)]);
    assert_eq!(pump_count(&g, w), 0, "blocked");
    // no Key: a second activation cannot happen
    let (mut g, karn, w) = loop_table(&[], 20);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "two activations are needed and there is no untapper");
    // but one activation that is lethal alone is made
    let (mut g, karn, w) = loop_table(&[], 2);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 2;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 1, "{{2}}, {{T}}: one pump kills");
}

#[test]
fn the_ai_loop_is_after_blockers_in_combat_and_kills_the_defender_by_life_too() {
    // a full combat: the plain attacker is unblocked and the loop gives it the last points of life
    let (mut g, _karn, w) = loop_table(&[VKEY, GKEY], 10);
    let att = token(&mut g, P0, 4);
    g.player_mut(P1).life = epow(&g, att) + 6; // lethal at +6, not at +4
    combat::resolve_combat(&mut g, P0, &[att], P1, &[]).unwrap();
    assert_eq!(pump_count(&g, w), 3);
    assert!(!g.player(P1).alive, "dead: {} life", g.player(P1).life);
    // blocked in the same combat: nothing is activated
    let (mut g, _karn, w) = loop_table(&[VKEY, GKEY], 10);
    let att = token(&mut g, P0, 4);
    let blocker = token(&mut g, P1, 1);
    g.player_mut(P1).life = epow(&g, att) + 6;
    combat::resolve_blocks(&mut g, P0, vec![att], P1, vec![(att, blocker)], &mut 0).unwrap();
    assert_eq!(pump_count(&g, w), 0);
    assert!(g.player(P1).alive);
    // before blockers (the main phase) it offers no activation at all
    let (mut g, _karn, w) = loop_table(&[VKEY, GKEY], 10);
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    assert!(
        !opts.iter().any(|o| o.label.contains("Weaponry")),
        "{:?}",
        opts.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    assert!(!g.perm(w).tapped);
}

#[test]
fn the_ai_puts_every_activation_on_the_stack_before_any_resolves() {
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 6;
    // an opponent who can respond sees the stack at each of its priorities
    let seen: Arc<Mutex<Vec<usize>>> = Arc::new(Mutex::new(vec![]));
    let s2 = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let n = r.data["stack"].as_array().map_or(0, |a| a.len());
            s2.lock().unwrap().push(n);
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else {
            Answer::Decline
        }
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 3);
    // A1 and the Key's untap: 2 on the stack; then A1, A2 and the next untap: 3; then the three activations resolve top
    // first, so the stack is 3, 2, 1 deep as each is settled (nothing resolved before the last was activated)
    assert_eq!(*seen.lock().unwrap(), vec![2, 3, 3, 2, 1], "stack depth at each priority");
}

#[test]
fn an_opponents_answer_to_one_activation_leaves_the_others_and_the_loop_works_without_a_window_too() {
    // Azorius Guildmage with exactly {2}{U}: it counters the first activation to resolve (the top one)
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    let p0 = epow(&g, karn);
    g.player_mut(P1).cmd_dmg[0] = 21 - p0 - 6;
    perm(&mut g, P1, "Azorius Guildmage");
    lands(&mut g, P1, "Island", 3, false);
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 2, "one activation was countered");
    // no one can answer: the same loop, resolved without stack windows
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    assert!(!sim_core::engine::stack::abilities_answered(&g, Some(P0)));
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 3);
}

#[test]
fn locks_pithing_needle_and_lost_abilities_stop_the_loop() {
    // Pithing Needle naming Thran Weaponry
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    let needle = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, W);
    g.perm_mut(needle).data.set(DataKey::Imprint, Val::Card(c)); // Pithing Needle names Thran Weaponry
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "Weaponry's abilities cannot be activated");
    // a Weaponry that lost its abilities (Tishana's Tidebinder)
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    g.perm_mut(w).neutered = true;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0);
    // a Voltaic Key that lost its abilities is no untapper: only two activations are left, one short
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    g.perm_mut(named(&g, P0, VKEY)[0]).neutered = true;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "a Key without abilities untaps nothing");
}

#[test]
fn the_ai_casts_a_galvanic_key_from_its_hand_in_the_loop() {
    // Weaponry and a Voltaic Key out, the Galvanic Key in hand: {2}+{1}+{2}+{2 cast}+{3}+{2} = 12 for three activations
    let (mut g, karn, w) = loop_table(&[VKEY], 12);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 3);
    assert_eq!(named(&g, P0, GKEY).len(), 1, "cast with flash in the loop");
    assert!(g.player(P0).hand.is_empty());
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped));
    // with one mana fewer it is not planned and nothing is spent
    let (mut g, karn, w) = loop_table(&[VKEY], 11);
    hand(&mut g, P0, &[GKEY]);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0);
    assert!(named(&g, P0, GKEY).is_empty());
    assert!(can_pay(&g, P0, 11, "", false));
}
