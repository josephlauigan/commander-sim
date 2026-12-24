//! T-tgt, PR 2a-5a, third round: when no opponent can be named, Orcish Bowmasters' entry ping and Smaug's attack damage go
//! to an opposing creature or planeswalker, never to a permanent of the AI's own (and with none, nothing is named).
use sim_core::engine::stack::{flush_triggers, queue_triggers};
use sim_core::hooks::{Call, Event, TrigAct, Trigger};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game(stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred"]);
    for q in &mut g.players {
        q.hand.clear();
    }
    g.active = Some(P0);
    g.force_stack_path = stack;
    g.ttgt_full = false;
    g.probe_audit = Some(Default::default());
    g
}
fn put(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c = card(g, name);
    let m = g.new_perm(p, Some(c), "", 0, 0);
    g.perm_mut(m).on_bf = true;
    g.perm_mut(m).sick = false;
    g.player_mut(p).perms.push(m);
    if g.registry.get(c).is_some() {
        g.hooks.push(m);
    }
    g.bf_ver += 1;
    m
}
/// P1 cannot be targeted and has no creature that can be: the state a Leyline of Sanctity makes (it is not in the card
/// database), made with Shalai, Voice of Plenty under shroud
fn hexproof_without_a_target(g: &mut Game) {
    let shalai = put(g, P1, "Shalai, Voice of Plenty");
    g.perm_mut(shalai).eot_kw.push("shroud");
}
fn marked(g: &Game, m: PermId) -> i32 {
    sim_core::human::combos::marked(g, m)
}
/// P0's permanents took no damage and are still on the battlefield
fn own_untouched(g: &Game, own: &[PermId], stack: bool) {
    for &m in own {
        assert!(g.perm(m).on_bf, "stack={stack}: a permanent of the AI's own died");
        assert_eq!(marked(g, m), 0, "stack={stack}: a permanent of the AI's own was damaged");
    }
}
fn bowmasters_enters(g: &mut Game, src: PermId) {
    let mut t = Trigger::new(P0, Some(src), TrigAct::EtbOnce { p: P0, m: src });
    t.known = true;
    queue_triggers(g, vec![t]).unwrap();
    flush_triggers(g).unwrap();
}
fn smaug_attacks(g: &mut Game, src: PermId) {
    let t = Trigger::new(
        P0,
        Some(src),
        TrigAct::Hook { event: Event::Attack, call: Call::Attack { p: P0, atk: vec![src], d: P1 } },
    );
    queue_triggers(g, vec![t]).unwrap();
    flush_triggers(g).unwrap();
}

/// one opponent under Shalai, Voice of Plenty: only Shalai (a creature of the opponent's) is a legal target, so the ping
/// goes to her and not to the AI's own best creature or to Bowmasters
#[test]
fn bowmasters_ping_under_shalai_in_one_on_one_does_not_hit_its_own_board() {
    for stack in [true, false] {
        let mut g = game(stack);
        let own = put(&mut g, P0, "Terror of the Peaks");
        let src = put(&mut g, P0, "Orcish Bowmasters");
        let shalai = put(&mut g, P1, "Shalai, Voice of Plenty");
        bowmasters_enters(&mut g, src);
        own_untouched(&g, &[own, src], stack);
        assert_eq!(g.player(P1).life, 40, "stack={stack}: the hexproof player is not hit");
        assert_eq!(marked(&g, shalai), 1, "stack={stack}: the legal opposing creature takes the ping");
    }
}

/// one opponent with hexproof whose creatures cannot be targeted (Leyline of Sanctity's state): nothing opposing can be named, so nothing is hit
#[test]
fn bowmasters_ping_with_hexproof_and_no_targetable_creature_hits_nothing_of_its_own() {
    for stack in [true, false] {
        let mut g = game(stack);
        let own = put(&mut g, P0, "Terror of the Peaks");
        let src = put(&mut g, P0, "Orcish Bowmasters");
        hexproof_without_a_target(&mut g);
        bowmasters_enters(&mut g, src);
        own_untouched(&g, &[own, src], stack);
        assert_eq!(g.player(P1).life, 40, "stack={stack}");
    }
}

/// Smaug's three damage cannot kill Shalai (3/4): the fallback still names an opposing permanent, not Smaug or its own
#[test]
fn smaug_under_shalai_in_one_on_one_does_not_hit_its_own_board() {
    for stack in [true, false] {
        let mut g = game(stack);
        let src = put(&mut g, P0, "Smaug the Magnificent");
        let own = put(&mut g, P0, "Terror of the Peaks");
        g.player_mut(P0).tokens.put("Treasure", 2);
        let shalai = put(&mut g, P1, "Shalai, Voice of Plenty");
        smaug_attacks(&mut g, src);
        own_untouched(&g, &[own, src], stack);
        assert_eq!(g.player(P1).life, 40, "stack={stack}: the hexproof player is not hit");
        assert_eq!(marked(&g, shalai), 2, "stack={stack}: the legal opposing creature takes the damage");
    }
}

/// one opponent with hexproof whose creatures cannot be targeted (Leyline of Sanctity's state): Smaug names nothing and its own board is untouched
#[test]
fn smaug_with_hexproof_and_no_targetable_creature_hits_nothing_of_its_own() {
    for stack in [true, false] {
        let mut g = game(stack);
        let src = put(&mut g, P0, "Smaug the Magnificent");
        let own = put(&mut g, P0, "Terror of the Peaks");
        g.player_mut(P0).tokens.put("Treasure", 5);
        hexproof_without_a_target(&mut g);
        smaug_attacks(&mut g, src);
        own_untouched(&g, &[own, src], stack);
        assert_eq!(g.player(P1).life, 40, "stack={stack}");
    }
}
