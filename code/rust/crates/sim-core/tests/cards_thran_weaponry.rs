//! Thran Weaponry and Galvanic Key (impls/kr_weaponry.rs), with Voltaic Key's part in the loop, for the Karn, Legacy
//! Reforged deck: the pump and how activations stack, echo, the untap step, the AI's lethal loop and its casting. A
//! person's options are in `practice_thran_weaponry.rs`.

use sim_core::ai::{act, brain};
use sim_core::control::Answer;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::life::check_state;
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
const P3: PlayerId = PlayerId(3);

const W: &str = "Thran Weaponry";
const VKEY: &str = "Voltaic Key";
const GKEY: &str = "Galvanic Key";
const KARN: &str = "Karn, Legacy Reforged";

/// seat 0 plays the Karn, Legacy Reforged deck
fn tbl() -> Game {
    table(&["jin_gitaxias", "kefka", "seph", "sauron"])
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
    g.perm_mut(w).data.set(DataKey::Echo, Val::Player(P0)); // its echo is settled: an upkeep does not sacrifice it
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
fn a_creature_that_enters_later_gets_nothing_from_an_earlier_activation_only_from_later_ones() {
    // CR 611.2c: the creatures an effect changes are fixed when it begins
    let mut g = tbl();
    let early = token(&mut g, P0, 1);
    let base = size(&g, early);
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w); // covers `early`
    let late = token(&mut g, P2, 1); // an opponent's, entering after the first activation
    assert_eq!(size(&g, late), base, "no bonus from an activation that resolved before it entered");
    resolve_pump(&mut g, w); // covers both
    assert_eq!(size(&g, early), (base.0 + 4, base.1 + 4), "two activations");
    assert_eq!(size(&g, late), (base.0 + 2, base.1 + 2), "only the second one");
    // a noncreature artifact animated later is not retroactively in the first effect
    let c = perm(&mut g, P0, "Skullclamp");
    g.perm_mut(c).data.set(DataKey::Anim, Val::Bool(true));
    g.perm_mut(c).pow = 1;
    g.perm_mut(c).tgh = 1;
    assert!(g.is_creature(c));
    assert_eq!(size(&g, c), (1, 1), "an artifact that became a creature after both activations gets neither");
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
    assert_eq!(g.perm(w[0]).data.get(DataKey::Echo), Some(&Val::Player(P0)));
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
    // the mana is not there: Karn, Weaponry and the Key make {C}{C}{C} and nothing else pays
    let mut g = tbl();
    perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    upkeep(&mut g);
    assert!(named(&g, P0, W).is_empty(), "sacrificed: three mana cannot pay {{4}}");
    assert_eq!(g.player(P0).mana.art(), 3, "Karn's mana was not touched");
    assert!(g.player(P0).gy.contains(&card(&g, W)), "it is in the graveyard");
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
fn the_ai_offers_the_keys_once_karn_is_out_and_weaponry_only_with_an_untapper_and_casts_them() {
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
    // and the cast goes through: Weaponry is on the battlefield, paid for
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label == W).unwrap();
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert_eq!(named(&g, P0, W).len(), 1, "cast");
    assert!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count() >= 4, "{{4}} paid");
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
    // P1 is the last opponent alive: the kill ends the game, so the AI's gate lets it loop (the gate has its own tests)
    g.player_mut(P2).alive = false;
    g.player_mut(P3).alive = false;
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

// ======================================================== fixes after the adversarial review
fn tapped_pumped(g: &mut Game, n: usize) -> PermId {
    let w = tapped_weaponry(g);
    for _ in 0..n {
        resolve_pump(g, w);
    }
    w
}

// ---- F2, F3: the duration ends on every real untap and phase-out, and state-based actions follow
#[test]
fn an_untap_by_any_effect_ends_the_pump_for_good_a_later_tap_for_mana_does_not_bring_it_back() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_pumped(&mut g, 2);
    assert_eq!(size(&g, c).0, base.0 + 4);
    g.perm_mut(w).tapped = false; // Tezzeret's +1, a generic untap, Seedborn Muse: nothing calls `untapped`
    check_state(&mut g).unwrap();
    assert_eq!(size(&g, c), base);
    g.perm_mut(w).tapped = true; // tapped again for mana (Urza), not activated
    check_state(&mut g).unwrap();
    assert_eq!(size(&g, c), base, "the expired effect does not return");
    assert_eq!(pump_count(&g, w), 0);
}

#[test]
fn phasing_out_ends_the_pump_for_good_phasing_in_tapped_revives_nothing() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_pumped(&mut g, 1);
    g.perm_mut(w).phased = true;
    check_state(&mut g).unwrap();
    g.perm_mut(w).phased = false; // phases in still tapped
    assert!(g.perm(w).tapped);
    assert_eq!(size(&g, c), base, "the duration ended as it phased out");
    // a Weaponry that left the battlefield has no effect either (a new permanent is a new object)
    zones::die(&mut g, w, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert_eq!(size(&g, c), base);
}

#[test]
fn static_orb_untapping_and_retapping_weaponry_inside_the_untap_step_does_not_end_the_pump() {
    let mut g = tbl();
    perm(&mut g, P1, "Static Orb");
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    for _ in 0..2 {
        let r = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(r).tapped = true; // the two permanents the AI keeps untapped under the Orb
    }
    let w = tapped_pumped(&mut g, 1);
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.perm(w).tapped, "the Orb left it tapped: it never untapped");
    assert_eq!(pump_count(&g, w), 1);
    assert_eq!(size(&g, c), (base.0 + 2, base.1 + 2), "the pump continues");
    // control: with no Orb it untaps and the pump ends
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_pumped(&mut g, 1);
    turn::step_start(&mut g, P0).unwrap();
    assert!(!g.perm(w).tapped);
    assert_eq!(size(&g, c), base);
}

#[test]
fn a_creature_that_only_the_pump_kept_alive_dies_when_the_pump_ends() {
    // Elesh Norn, Grand Cenobite: -2/-2 for the pumped creature's controller
    let mut g = tbl();
    let c = token(&mut g, P0, 1);
    let w = tapped_pumped(&mut g, 1);
    perm(&mut g, P1, "Elesh Norn, Grand Cenobite");
    assert!(g.perm(c).on_bf, "pumped: 1/1 overall");
    g.perm_mut(w).tapped = false;
    check_state(&mut g).unwrap();
    assert!(!g.perm(c).on_bf, "-1/-1 once the pump has ended");
}

// ---- F4: echo follows control
#[test]
fn echo_is_due_again_when_weaponry_changes_hands() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    let w = perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    upkeep(&mut g); // paid
    assert!(g.perm(w).on_bf);
    assert!(gain_control(&mut g, P1, w, Duration::Permanent));
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap(); // P1's AI has no Key and no Karn: it lets it go
    assert!(!g.perm(w).on_bf, "echo triggered again for the new controller");
}

// ---- F7: the lethal test uses the engine's own checks
#[test]
fn the_ai_does_not_loop_into_a_fog_gisela_a_player_who_cannot_lose_but_does_for_a_commander_kill_under_a_life_lock() {
    let setup = || {
        let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
        g.player_mut(P1).cmd_dmg[0] = 0;
        (g, karn, w)
    };
    // an unblocked 5/5 (a plain attacker, not the commander), life 11: three pumps are +6 = 11, exactly lethal
    let att = |g: &mut Game| token(g, P0, 5);
    // control: lethal
    let (mut g, _karn, w) = setup();
    let a = att(&mut g);
    g.player_mut(P1).life = epow(&g, a) + 6;
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 3, "control");
    // a fog (Spore Frog's) this turn
    let (mut g, _karn, w) = setup();
    let a = att(&mut g);
    g.player_mut(P1).life = epow(&g, a) + 6;
    g.fog = Some(g.turn_stamp());
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "a fog prevents the damage");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "nothing spent");
    // Gisela, Blade of Goldnight halves the damage to the defender
    let (mut g, _karn, w) = setup();
    let a = att(&mut g);
    g.player_mut(P1).life = epow(&g, a) + 6;
    perm(&mut g, P1, "Gisela, Blade of Goldnight");
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "damage to the defender is halved");
    // Platinum Angel: the defender can't lose
    let (mut g, _karn, w) = setup();
    let a = att(&mut g);
    g.player_mut(P1).life = epow(&g, a) + 6;
    perm(&mut g, P1, "Platinum Angel");
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "a player who can't lose");
    // Flare of Fortitude's life lock stops the life branch but not 21 commander damage
    let (mut g, karn, w) = setup();
    g.player_mut(P1).life_locked = true;
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 2;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 1, "one pump: 21 commander damage, life locked or not");
    let (mut g, _karn, w) = setup();
    let a = att(&mut g);
    g.player_mut(P1).life_locked = true;
    g.player_mut(P1).life = 1;
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "a life lock stops the life branch");
}

// ---- F8: Weaponry is not its own mana source
#[test]
fn urzas_mana_cannot_tap_weaponry_to_pay_for_its_own_activation() {
    // one Wastes and Weaponry's own Urza mana would make {2}; the activation needs Weaponry untapped for its {T}
    let (mut g, karn, w) = loop_table(&[], 1);
    perm(&mut g, P0, "Urza, Lord High Artificer");
    for m in g.player(P0).perms.clone() {
        if m != w {
            g.perm_mut(m).tapped = true; // Karn is attacking; Urza and his Construct are artifacts too: more Urza mana
        }
    }
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 2;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "no legal payment");
    assert!(!g.perm(w).tapped);
    // control: a second Wastes pays and the activation is legal
    let (mut g, karn, w) = loop_table(&[], 2);
    perm(&mut g, P0, "Urza, Lord High Artificer");
    for m in g.player(P0).perms.clone() {
        if m != w {
            g.perm_mut(m).tapped = true;
        }
    }
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 2;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 1);
}

// ---- F9: a hand Key that cannot activate is not an untapper
#[test]
fn a_galvanic_key_in_hand_that_a_needle_names_is_not_counted_and_nothing_is_spent() {
    let (mut g, karn, w) = loop_table(&[VKEY], 12);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6; // three activations
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, GKEY);
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "two activations at most, one short");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "nothing spent");
    assert_eq!(g.player(P0).hand.len(), 1, "the Key was not cast");
    // control: without the Needle the Key is cast and used
    let (mut g, karn, w) = loop_table(&[VKEY], 12);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 3);
}

// ---- Power Artifact: the AI's loop pays the reduced cost of the permanent that is enchanted
#[test]
fn a_power_artifact_on_weaponry_makes_the_loop_cheaper() {
    // BUG-REPRODUCING (on the Unit 1 tip it needs {2} + {1} + {2} = 5 for two activations): Weaponry {2} -> {1} with the
    // Aura on it, Voltaic Key {1}: {1} + {1} + {1} = 3 for two activations
    let (mut g, karn, w) = loop_table(&[VKEY], 3);
    g.attach_to = Some(w);
    let aura = perm(&mut g, P0, "Power Artifact");
    g.attach_to = None;
    g.perm_mut(aura).attached = Some(w);
    if !g.auras.contains(&aura) {
        g.auras.push(aura);
    }
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 2);
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 3);
    // the Aura is on Weaponry and not on the Key: the Key's untap is {1} either way, and a Key that is enchanted pays
    // its own reduced cost (a Galvanic Key {3} -> {1})
    let key = named(&g, P0, VKEY)[0];
    assert_eq!(sim_core::impls::kr_weaponry::weaponry_cost(&g, P0, w), 1);
    assert_eq!(sim_core::impls::kr_weaponry::voltaic_cost(&g, P0, key), 1);
    // control: the same position with no Aura cannot pay for two activations with three mana
    let (mut g, karn, w) = loop_table(&[VKEY], 3);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0);
}

#[test]
fn the_ai_loop_pays_an_enchanted_galvanic_keys_reduced_untap_and_voltaic_keys_stays_one() {
    // BUG-REPRODUCING against the Unit 1 tip for the Galvanic Key ({3} -> {1}: two activations cost 2 + 1 + 2 = 5 instead of 7;
    // it passes on 328bd85a: a coverage gap the review named); Voltaic Key's {1}
    // stays {1}, so that half is PRESERVATION (five lands pay for two activations with or without the Aura)
    let aura_on_key = |g: &mut Game, key: PermId| {
        g.attach_to = Some(key);
        let a = perm(g, P0, "Power Artifact");
        g.attach_to = None;
        g.perm_mut(a).attached = Some(key);
        if !g.auras.contains(&a) {
            g.auras.push(a);
        }
    };
    for (key_name, aura, lands, pumps) in
        [(GKEY, true, 5, 2), (GKEY, false, 5, 0), (VKEY, true, 5, 2), (VKEY, false, 5, 2)]
    {
        let (mut g, karn, w) = loop_table(&[key_name], lands);
        if aura {
            let k = named(&g, P0, key_name)[0];
            aura_on_key(&mut g, k);
        }
        g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 4;
        attack(&mut g, &[karn], &[]);
        assert_eq!(pump_count(&g, w), pumps, "{key_name}, Aura {aura}, {lands} mana");
        if pumps == 2 {
            // 2 + 1 + 2 with the reduced Galvanic Key or a Voltaic Key: all five lands
            assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 5);
        }
    }
}

// ---- F10: targets
#[test]
fn a_key_does_not_target_an_artifact_its_own_controller_cannot_target() {
    let (mut g, karn, w) = loop_table(&[VKEY, GKEY], 10);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 6;
    let cloak = perm(&mut g, P0, "Whispersilk Cloak"); // shroud for the creature it equips
    g.perm_mut(cloak).attached = Some(w);
    let k = named(&g, P0, VKEY)[0];
    assert!(!sim_core::impls::kr_weaponry::key_target_ok(&g, k, w), "shroud applies to its own controller too");
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "no Key can untap it: one activation is not enough");
    // a phased-out artifact is not a legal target
    let (mut g, _karn, w) = loop_table(&[VKEY], 10);
    let k = named(&g, P0, VKEY)[0];
    assert!(sim_core::impls::kr_weaponry::key_target_ok(&g, k, w));
    g.perm_mut(w).phased = true;
    assert!(!sim_core::impls::kr_weaponry::key_target_ok(&g, k, w));
}

// ---- F11: Forensic Gadgeteer
#[test]
fn forensic_gadgeteer_makes_the_loop_cheaper() {
    // Weaponry {1}, Voltaic Key {1} (never under one): {1} + {1} + {1} = 3 for two activations (it is {5} without)
    let (mut g, karn, w) = loop_table(&[VKEY], 3);
    perm(&mut g, P0, "Forensic Gadgeteer");
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 2);
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 3);
    let key = named(&g, P0, VKEY)[0];
    let galvanic = perm(&mut g, P0, GKEY);
    assert_eq!(sim_core::impls::kr_weaponry::weaponry_cost(&g, P0, w), 1);
    assert_eq!(sim_core::impls::kr_weaponry::voltaic_cost(&g, P0, key), 1);
    assert_eq!(sim_core::impls::kr_weaponry::galvanic_cost(&g, P0, galvanic), 2);
    // the same position without the Gadgeteer cannot pay
    let (mut g, karn, w) = loop_table(&[VKEY], 3);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 4;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0);
}

// ---- F12: the cast values read the real hand and a live commander
#[test]
fn the_cast_values_ignore_exiled_cards_staged_in_the_hand_and_a_phased_out_commander() {
    let labels = |g: &mut Game| -> Vec<String> {
        brain::main_options(g, P0, false).unwrap().iter().map(|o| o.label.clone()).collect()
    };
    // the only Key is exile staged in `hand`
    let mut g = tbl();
    let k = commander(&mut g);
    lands(&mut g, P0, "Wastes", 8, false);
    g.player_mut(P0).hand.clear();
    let ids = hand(&mut g, P0, &[W, VKEY]);
    g.player_mut(P0).impulse_long.push((ids[1], 99));
    assert!(!labels(&mut g).iter().any(|l| l == W), "a Key in exile is no untapper");
    g.player_mut(P0).impulse_long.clear();
    assert!(labels(&mut g).iter().any(|l| l == W), "control: a real Key in hand");
    // Karn phased out: neither Weaponry nor Galvanic Key
    g.perm_mut(k).phased = true;
    hand(&mut g, P0, &[GKEY]);
    let ls = labels(&mut g);
    assert!(!ls.iter().any(|l| l == W || l == GKEY), "{ls:?}");
}

// ---- F13: direct tests of the Keys and a flash Key that cannot activate
#[test]
fn a_flash_galvanic_key_in_hand_that_is_castable_but_cannot_activate_is_not_cast_in_the_loop() {
    // the same position as the Needle case, with the Voltaic Key gone: the lone Weaponry activation is not lethal either
    let (mut g, karn, w) = loop_table(&[], 12);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 4;
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, GKEY);
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0);
    assert_eq!(g.player(P0).hand.len(), 1);
}

// ======================================================== fixes after the second review
/// Weaponry, the named untappers, `wastes` Wastes and a plain 4-power attacker (not the commander): the defender's life is
/// set by the test to what `n` pumps of +2 reach
fn plain_table(keys: &[&str], wastes: usize) -> (Game, PermId, PermId) {
    let (mut g, _karn, w) = loop_table(keys, wastes);
    let a = token(&mut g, P0, 4);
    (g, w, a)
}

fn set_life_for(g: &mut Game, a: PermId, pumps: i32) {
    let l = epow(g, a) + 2 * pumps;
    g.player_mut(P1).life = l;
}

fn spent(g: &Game) -> usize {
    g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count()
}

// ---- N1: a Key cast in the loop keeps its {T} for its own cost
#[test]
fn a_flashed_in_key_cannot_pay_mana_and_also_be_tapped_for_its_own_cost() {
    // Urza and nine Treasures; every artifact but Weaponry is tapped (so Urza's "tap an artifact" can only use the new Key);
    // Galvanic Key in hand: {2} + ({2} cast + {3}) + {2} = nine Treasures, all of them
    let (mut g, _karn, w) = loop_table(&[], 0);
    perm(&mut g, P0, "Urza, Lord High Artificer");
    for m in g.player(P0).perms.clone() {
        if m != w {
            g.perm_mut(m).tapped = true;
        }
    }
    zones::add_treasure(&mut g, P0, 9).unwrap();
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    let a = token(&mut g, P0, 4);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2, "two activations");
    let key = named(&g, P0, GKEY);
    assert_eq!(key.len(), 1);
    assert!(g.perm(key[0]).tapped, "the Key was tapped once, as its cost");
    assert_eq!(
        g.player(P0).tokens_there().treasures,
        0,
        "all nine mana were spent: the Key did not pay for itself with its own Urza mana"
    );
}

// ---- N2: a hand Key must be usable once it is out
#[test]
fn a_hand_key_that_would_enter_tapped_or_could_not_target_weaponry_is_not_counted() {
    // Blind Obedience: artifacts the opponents control enter tapped, so the Key can't pay {T}
    let (mut g, w, a) = plain_table(&[], 9);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    perm(&mut g, P1, "Blind Obedience");
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "no plan");
    assert_eq!(spent(&g), 0, "nothing spent");
    assert_eq!(g.player(P0).hand.len(), 1);
    // control: the same position without the enchantment is played out
    let (mut g, w, a) = plain_table(&[], 9);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2);
    // a shrouded Weaponry (Whispersilk Cloak): the hand Key could not target it
    let (mut g, w, a) = plain_table(&[], 9);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    let cloak = perm(&mut g, P0, "Whispersilk Cloak");
    g.perm_mut(cloak).attached = Some(w);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0);
    assert_eq!(spent(&g), 0);
    assert_eq!(g.player(P0).hand.len(), 1);
}

// ---- N3: loss prevention the engine applies
#[test]
fn the_ai_does_not_loop_against_angels_grace_phyrexian_unlife_or_serras_emblem_but_commander_kills_stay() {
    let life_loop = |setup: &dyn Fn(&mut Game)| -> i64 {
        let (mut g, w, a) = plain_table(&[VKEY, GKEY], 10);
        set_life_for(&mut g, a, 3);
        setup(&mut g);
        attack(&mut g, &[a], &[]);
        assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped) || pump_count(&g, w) == 0);
        pump_count(&g, w)
    };
    assert_eq!(life_loop(&|_| {}), 3, "control");
    assert_eq!(
        life_loop(&|g| {
            let st = g.turn_stamp();
            g.player_mut(P1).flag_turn.insert(sim_core::sym::intern("stax_grace"), st);
        }),
        0,
        "Angel's Grace is active"
    );
    assert_eq!(
        life_loop(&|g| {
            perm(g, P1, "Phyrexian Unlife");
        }),
        0,
        "Phyrexian Unlife: the life branch is refused"
    );
    assert_eq!(
        life_loop(&|g| {
            token(g, P1, 1);
            g.player_mut(P1).emblems.push("serra");
        }),
        0,
        "Serra's emblem: damage can't take the life below 1"
    );
    // commander damage still works under Unlife
    let (mut g, karn, w) = loop_table(&[VKEY], 10);
    perm(&mut g, P1, "Phyrexian Unlife");
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 2;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 1, "21 commander damage is a loss Unlife does not stop");
    // but not under Angel's Grace
    let (mut g, karn, w) = loop_table(&[VKEY], 10);
    let st = g.turn_stamp();
    g.player_mut(P1).flag_turn.insert(sim_core::sym::intern("stax_grace"), st);
    g.player_mut(P1).cmd_dmg[0] = 21 - epow(&g, karn) - 2;
    attack(&mut g, &[karn], &[]);
    assert_eq!(pump_count(&g, w), 0, "Angel's Grace stops both");
}

// ---- N4: Disruptor Flute
#[test]
fn a_disruptor_flute_naming_weaponry_or_a_key_stops_their_activations_in_the_ai_plan() {
    let name_it = |g: &mut Game, n: &str| {
        let f = perm(g, P1, "Disruptor Flute");
        let c = card(g, n);
        g.flutes.push((f, c));
    };
    let (mut g, w, a) = plain_table(&[VKEY], 10);
    set_life_for(&mut g, a, 1);
    name_it(&mut g, W);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "Weaponry's abilities can't be activated");
    assert_eq!(spent(&g), 0, "nothing paid");
    let (mut g, w, a) = plain_table(&[VKEY], 10);
    set_life_for(&mut g, a, 2);
    name_it(&mut g, VKEY);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "a named Voltaic Key is no untapper: one activation is not enough");
    // a Galvanic Key in hand that the Flute names is not cast
    let (mut g, w, a) = plain_table(&[], 10);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    name_it(&mut g, GKEY);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0);
    assert_eq!(g.player(P0).hand.len(), 1);
    // control: nothing named
    let (mut g, w, a) = plain_table(&[VKEY], 10);
    set_life_for(&mut g, a, 2);
    perm(&mut g, P1, "Disruptor Flute");
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2);
}

// ---- F4: control history
#[test]
fn echo_is_due_again_after_a_steal_and_return_and_a_lapsed_echo_does_not_come_back() {
    // steal and return before the next upkeep
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    let w = perm(&mut g, P0, W);
    perm(&mut g, P0, KARN);
    perm(&mut g, P0, VKEY);
    upkeep(&mut g); // paid; marked for P0
    assert!(g.perm(w).on_bf);
    assert!(gain_control(&mut g, P1, w, Duration::Permanent));
    assert!(gain_control(&mut g, P0, w, Duration::Permanent));
    // P0 has no mana now and the Key is gone: echo must be asked again and is not paid
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = true;
    }
    g.player_mut(P0).mana.set_art(0);
    let vk = named(&g, P0, VKEY)[0];
    zones::die(&mut g, vk, "destroy").unwrap();
    upkeep(&mut g);
    assert!(!g.perm(w).on_bf, "it came under P0's control again: echo again, unpaid");
    // abilities off at the first eligible upkeep: no echo then, and none when they come back
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).neutered = true;
    upkeep(&mut g);
    assert!(g.perm(w).on_bf, "no echo trigger without the ability");
    g.perm_mut(w).neutered = false;
    upkeep(&mut g);
    assert!(g.perm(w).on_bf, "it did not come under P0's control since their last upkeep: no late echo");
    // control: a Weaponry that was never handled is asked at its first upkeep with abilities
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    upkeep(&mut g);
    assert!(!g.perm(w).on_bf, "sacrificed: no Key, no Karn");
    // phased out across the upkeep counts the same
    let mut g = tbl();
    let w = perm(&mut g, P0, W);
    g.perm_mut(w).phased = true;
    upkeep(&mut g);
    g.perm_mut(w).phased = false;
    upkeep(&mut g);
    assert!(g.perm(w).on_bf);
}

// ---- planner refresh
#[test]
fn a_planner_forecast_that_untaps_weaponry_does_not_revive_its_pump_on_a_later_tap() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let w = tapped_pumped(&mut g, 1);
    sim_core::ai::planner::next_turn(&mut g, P0).unwrap();
    assert!(!g.perm(w).tapped, "the forecast untapped it");
    g.perm_mut(w).tapped = true; // tapped again for mana in the forecast
    assert_eq!(size(&g, c), base);
    assert_eq!(pump_count(&g, w), 0);
}

// ---- two Weaponries, and a creature that leaves and returns
#[test]
fn two_weaponries_stack_independently_and_a_creature_that_returns_is_a_new_object() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    let (w1, w2) = (tapped_weaponry(&mut g), tapped_weaponry(&mut g));
    resolve_pump(&mut g, w1);
    resolve_pump(&mut g, w2);
    resolve_pump(&mut g, w2);
    assert_eq!(size(&g, c), (base.0 + 6, base.1 + 6), "three activations on two sources");
    untap(&mut g, w2);
    check_state(&mut g).unwrap();
    assert_eq!(size(&g, c), (base.0 + 2, base.1 + 2), "only the first source's effect is left");
    // a creature that dies and a new one entering is not covered by the old record
    zones::die(&mut g, c, "destroy").unwrap();
    let d = token(&mut g, P1, 2);
    assert_eq!(size(&g, d), base, "a new object");
}

// ---- F9/N2: a real removal spell from the table, in the Key's windows
/// P1 is a person with Swords to Plowshares and {W} in the pool: they cast it on P0's plain attacker the first time they
/// get priority with a prompt containing `when`
fn p1_swords_when(g: &mut Game, when: &'static str) -> Arc<ScriptHuman> {
    g.player_mut(P1).hand.clear();
    hand(g, P1, &["Swords to Plowshares"]);
    g.player_mut(P1).pool.add('W', 1);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains(when) {
                *d = true;
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Token")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    h.set_autopass("all");
    g.humans.add(P1, h.clone());
    h
}

#[test]
fn removal_in_response_to_the_flash_key_spell_stops_the_loop_before_the_keys_activation_is_paid() {
    let (mut g, w, a) = plain_table(&[], 9);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    p1_swords_when(&mut g, "casts Galvanic Key");
    attack(&mut g, &[a], &[]);
    assert!(!g.perm(a).on_bf, "the only free attacker was exiled in response");
    let key = named(&g, P0, GKEY);
    assert_eq!(key.len(), 1, "the Key spell resolved");
    assert!(!g.perm(key[0]).tapped, "its activation was not paid for: the attack was no longer lethal");
    assert_eq!(spent(&g), 4, "{{2}} for the first activation and {{2}} for the Key, nothing more");
    // control: with no response the whole loop is paid for
    let (mut g, w2, a) = plain_table(&[], 9);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w2), 2);
    assert_eq!(spent(&g), 9);
    let _ = w;
}

#[test]
fn removal_in_response_to_a_keys_untap_stops_the_loop_before_the_next_activation_is_paid() {
    let (mut g, w, a) = plain_table(&[VKEY, GKEY], 10);
    set_life_for(&mut g, a, 3); // three activations
    p1_swords_when(&mut g, "activates Voltaic Key");
    attack(&mut g, &[a], &[]);
    assert!(!g.perm(a).on_bf, "exiled in response to the first untap");
    assert_eq!(spent(&g), 3, "{{2}} + {{1}}: the loop paid for nothing after the response");
    assert_eq!(pump_count(&g, w), 0, "the held activation resolved with Weaponry untapped: nothing");
    assert!(!g.perm(named(&g, P0, GKEY)[0]).tapped, "the Galvanic Key was never used");
}

// ======================================================== fixes after the final review
#[test]
fn land_creatures_on_both_sides_get_the_pump() {
    let mut g = tbl();
    let mine = lands(&mut g, P0, "Dryad Arbor", 1, false)[0];
    let theirs = lands(&mut g, P1, "Dryad Arbor", 1, false)[0];
    assert!(g.is_creature(mine) && g.is_creature(theirs), "Dryad Arbor is a land creature");
    let (m0, t0) = (size(&g, mine), size(&g, theirs));
    let w = tapped_weaponry(&mut g);
    resolve_pump(&mut g, w);
    resolve_pump(&mut g, w);
    assert_eq!(size(&g, mine), (m0.0 + 4, m0.1 + 4), "mine");
    assert_eq!(size(&g, theirs), (t0.0 + 4, t0.1 + 4), "an opponent's");
}

#[test]
fn the_pump_flag_closes_when_the_last_pump_ends_and_a_later_pump_still_works() {
    let mut g = tbl();
    let c = token(&mut g, P1, 2);
    let base = size(&g, c);
    assert!(!g.pump_live);
    let w = tapped_pumped(&mut g, 2);
    assert!(g.pump_live);
    untap(&mut g, w);
    check_state(&mut g).unwrap();
    assert!(!g.pump_live, "no record left: the cheap path again");
    assert_eq!(size(&g, c), base);
    g.perm_mut(w).tapped = true;
    assert!(resolve_pump(&mut g, w));
    assert!(g.pump_live);
    assert_eq!(size(&g, c), (base.0 + 2, base.1 + 2), "a later pump works");
    // two sources: the flag stays while one still holds a record
    let w2 = tapped_pumped(&mut g, 1);
    untap(&mut g, w);
    check_state(&mut g).unwrap();
    assert!(g.pump_live, "the second Weaponry still has its pump");
    zones::die(&mut g, w2, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert!(!g.pump_live, "it left: nothing in force");
}

// ======================================================== the gate on the AI's loop (F-d, JD 2026-11-29)
/// the loop table with all three opponents alive
fn pod(keys: &[&str], wastes: usize) -> (Game, PermId, PermId) {
    let (mut g, w, a) = plain_table(keys, wastes);
    g.player_mut(P2).alive = true;
    g.player_mut(P3).alive = true;
    (g, w, a)
}

#[test]
fn with_other_opponents_alive_the_ai_loops_with_one_untap_held_back_and_ends_the_pump_after_combat() {
    // two Keys, +4 is lethal: two activations, the Voltaic Key held back, the Galvanic Key in the loop
    let (mut g, w, a) = pod(&[VKEY, GKEY], 10);
    let c = token(&mut g, P2, 2); // a surviving opponent's creature
    let base = size(&g, c);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2, "two activations, not three");
    assert_eq!(size(&g, c), (base.0 + 4, base.1 + 4), "during combat the pump is on every creature");
    assert_eq!(
        spent(&g),
        7,
        "{{2}} + {{3}} + {{2}} in the loop; the {{1}} for the held-back Voltaic Key is still there"
    );
    assert!(!g.perm(named(&g, P0, VKEY)[0]).tapped, "the held-back Key is untouched");
    // after the combat damage the held-back Key untaps Weaponry
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert!(!g.perm(w).tapped, "Weaponry untapped");
    assert_eq!(pump_count(&g, w), 0);
    assert_eq!(size(&g, c), base, "the surviving opponents' creatures are back to normal before their turns");
    assert!(g.perm(named(&g, P0, VKEY)[0]).tapped, "the held-back Key was used");
    assert_eq!(spent(&g), 8, "its {{1}} was paid");
}

#[test]
fn with_other_opponents_alive_and_no_second_untap_the_ai_does_not_loop() {
    // one Key only: it must be held back, so two activations are not available
    let (mut g, w, a) = pod(&[VKEY], 10);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0);
    assert_eq!(spent(&g), 0);
    // a plan that needs three activations with two Keys is out of budget as well
    let (mut g, w, a) = pod(&[VKEY, GKEY], 10);
    set_life_for(&mut g, a, 3);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 0, "lethal only with all three activations");
    assert_eq!(spent(&g), 0);
    // one Key held back and one activation is lethal alone: it loops once and the Key ends the pump
    let (mut g, w, a) = pod(&[VKEY], 10);
    set_life_for(&mut g, a, 1);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 1);
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(pump_count(&g, w), 0);
    assert!(!g.perm(w).tapped);
}

#[test]
fn with_unwinding_clock_out_the_ai_loops_with_every_untapper_and_holds_nothing_back() {
    let (mut g, w, a) = pod(&[VKEY, GKEY], 10);
    perm(&mut g, P0, "Unwinding Clock");
    set_life_for(&mut g, a, 3);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 3, "all three activations");
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(pump_count(&g, w), 3, "nothing held back: the Clock ends it in the next untap step");
    // as the next opponent's untap step begins, it does
    turn::step_start(&mut g, P1).unwrap();
    assert_eq!(pump_count(&g, w), 0);
}

#[test]
fn the_last_opponent_alive_is_always_looped_with_every_untapper() {
    let (mut g, w, a) = plain_table(&[VKEY, GKEY], 10);
    set_life_for(&mut g, a, 3);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 3);
    for k in [VKEY, GKEY] {
        assert!(g.perm(named(&g, P0, k)[0]).tapped, "{k} was used in the loop");
    }
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(pump_count(&g, w), 3, "nothing was held back: the game ends with the kill");
}

// ---- fixes after the gate review
/// the pod table without Karn as an attacker (he stays tapped): one plain 4-power attacker for P0
fn pod_for_combat(keys: &[&str], wastes: usize) -> (Game, PermId, PermId, PermId) {
    let (mut g, w, a) = pod(keys, wastes);
    for m in g.player(P0).perms.clone() {
        if card_name(&g, m) == Some(KARN) {
            g.perm_mut(m).tapped = true;
        }
    }
    let c = token(&mut g, P2, 2); // a surviving opponent's creature
    (g, w, a, c)
}

#[test]
fn a_whole_combat_loops_and_the_held_back_key_ends_the_pump_before_the_surviving_opponents_turns() {
    let (mut g, w, a, c) = pod_for_combat(&[VKEY, GKEY], 10);
    let base = size(&g, c);
    set_life_for(&mut g, a, 2);
    g.active = Some(P0);
    g.step = sim_core::state::Step::Combat;
    g.forced_attack = Some((P1, "all"));
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.player(P1).alive, "the pump killed P1: {:?}", g.player(P1).life);
    assert!(!g.perm(w).tapped, "the held-back Key untapped Weaponry at the end of combat");
    assert_eq!(pump_count(&g, w), 0);
    assert!(g.perm(named(&g, P0, VKEY)[0]).tapped, "the held-back Voltaic Key was used");
    assert_eq!(size(&g, c), base, "a surviving opponent's creature is back to normal");
}

#[test]
fn a_hand_galvanic_key_cast_in_a_hold_back_loop_and_a_second_galvanic_key_is_not_the_held_one() {
    // Voltaic Key held back, the Galvanic Key cast from hand in the loop: {2} + {2} + {3} + {2} + {1} reserved
    let (mut g, w, a) = pod(&[VKEY], 10);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2);
    assert!(!g.perm(named(&g, P0, VKEY)[0]).tapped, "the held Key was not used in the loop");
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(pump_count(&g, w), 0);
    assert!(g.perm(named(&g, P0, VKEY)[0]).tapped);
    // a Galvanic Key on the battlefield is the held one; a second one is cast from hand and is the one used in the loop
    let (mut g, w, a) = pod(&[GKEY], 12);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[GKEY]);
    set_life_for(&mut g, a, 2);
    let old = named(&g, P0, GKEY)[0];
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2);
    assert!(!g.perm(old).tapped, "the held Galvanic Key was not the one cast-and-used");
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(pump_count(&g, w), 0, "the held Key ended the pump");
    assert!(g.perm(old).tapped);
}

#[test]
fn a_held_key_that_was_tapped_or_a_mark_left_by_a_pump_that_ended_does_nothing() {
    // the held Key is tapped before the end of combat (a payment, an effect): the pump stays, the mark is cleared
    let (mut g, w, a) = pod(&[VKEY, GKEY], 10);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    assert_eq!(pump_count(&g, w), 2);
    g.perm_mut(named(&g, P0, VKEY)[0]).tapped = true;
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(pump_count(&g, w), 2, "nothing could end it");
    assert!(g.perm(w).data.get(DataKey::PumpEnd).is_none(), "the mark is cleared");
    // a pump that ended some other way takes its mark with it: a later loop that holds nothing back spends nothing on it
    let (mut g, w, a) = pod(&[VKEY, GKEY], 10);
    set_life_for(&mut g, a, 2);
    attack(&mut g, &[a], &[]);
    g.perm_mut(w).tapped = false; // untapped by some other effect
    check_state(&mut g).unwrap();
    assert!(g.perm(w).data.get(DataKey::PumpEnd).is_none(), "the pump is gone and so is its mark");
    for k in [VKEY, GKEY] {
        g.perm_mut(named(&g, P0, k)[0]).tapped = false;
    }
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
    perm(&mut g, P0, "Unwinding Clock"); // the next loop is under condition 2 and holds nothing back
    let b = token(&mut g, P0, 4);
    set_life_for(&mut g, b, 1); // one activation is lethal: no Key in the plan
    attack(&mut g, &[b], &[]);
    assert_eq!(pump_count(&g, w), 1);
    let before = spent(&g);
    sim_core::impls::kr_weaponry::end_of_combat(&mut g, P0).unwrap();
    assert_eq!(spent(&g), before, "no mana went on an old mark");
    assert_eq!(pump_count(&g, w), 1, "the Clock ends it at the next untap step");
}
