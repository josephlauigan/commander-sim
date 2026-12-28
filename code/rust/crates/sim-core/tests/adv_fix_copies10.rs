//! Independent adversarial checks of a82e3f290..d497d8e9b. Ignored tests reproduce open defects.
mod play_common;

use sim_core::cardcode::transform_away;
use sim_core::cards::Types;
use sim_core::engine::remade::{self, Gift, Kind};
use sim_core::engine::{chars, life, stack, turn, values, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    g.active = Some(P0);
    g
}

fn settle(g: &mut Game) {
    life::check_state(g).unwrap();
    stack::settle_stack(g).unwrap();
}

fn destroy(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
    settle(g);
}

fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) -> PermId {
    let a = perm(g, P0, name);
    g.attach(a, m);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
    a
}

fn pt(g: &Game, m: PermId) -> (i32, i32) {
    (values::epow(g, m), values::etgh(g, m))
}

#[test]
#[ignore = "adv10: temporary keywords have no timestamp and are not restored over an older loss"]
fn a_temporary_keyword_returns_after_only_the_newer_loss_ends() {
    // CR 613.1f, 613.7: first strike was granted between the two losses, and survives the older one.
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let older = perm(&mut g, P0, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(older));
    sim_core::impls::yoshimaru_p7::emp_plus(&mut g, P1, m).unwrap();
    assert!(chars::has_keyword(&g, m, "first strike"));
    let newer = perm(&mut g, P0, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(newer));
    assert!(!chars::has_keyword(&g, m, "first strike"));
    destroy(&mut g, newer);
    assert!(g.perm(m).neutered, "the older Tidebinder still removes printed abilities");
    assert!(chars::has_keyword(&g, m, "first strike"), "the newer grant must be restored");
}

#[test]
#[ignore = "adv10: reanimating a land creature treats a base setting as a pump"]
fn a_later_reanimation_of_an_elk_sets_base_pt_before_counters_and_pumps() {
    // A later land-animation effect sets base 2/2 in layer 7b, rather than correcting its current size.
    let mut g = game();
    let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 2, 2, &[], false);
    transform_away(&mut g, m, intern("elk")).unwrap();
    g.perm_mut(m).plus = 2;
    g.perm_mut(m).eot_pt = (1, 1);
    assert_eq!(pt(&g, m), (6, 6));
    sim_core::impls::lands::animate(&mut g, P1, m, 2, 2, &[], false);
    assert_eq!(pt(&g, m), (5, 5), "base 2/2 plus two counters and a +1/+1 pump");
    remade::apply(&mut g, m, Kind::Kasmina, None);
    assert_eq!(pt(&g, m), (4, 4), "the later base 1/1 leaves both counters and the earlier pump");
}

#[test]
fn temporary_grants_and_losses_end_in_every_order() {
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut g = game();
        let m = perm(&mut g, P1, "Serra Angel");
        let sources = [perm(&mut g, P0, "Tishana's Tidebinder"), perm(&mut g, P0, "Tishana's Tidebinder")];
        remade::apply(&mut g, m, Kind::Bound, Some(sources[0]));
        remade::give(&mut g, m, Gift::INDESTRUCTIBLE, true, "grant");
        remade::apply(&mut g, m, Kind::Bound, Some(sources[1]));
        let mut alive = [true; 3];
        for end in order {
            alive[end] = false;
            match end {
                0 => destroy(&mut g, sources[0]),
                1 => remade::take_back(&mut g, m, "grant"),
                2 => destroy(&mut g, sources[1]),
                _ => unreachable!(),
            }
            assert_eq!(values::indestructible(&g, m), alive[1] && !alive[2], "{order:?}: ended {end}");
            assert_eq!(g.perm(m).fly, !alive[0] && !alive[2], "{order:?}: ended {end}");
        }
    }
}

#[test]
fn an_extra_turn_ends_showdown_and_preserves_counters() {
    let mut g = game();
    turn::step_start(&mut g, P0).unwrap();
    let m = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(m).plus = 2;
    remade::apply(&mut g, m, Kind::Showdown, None);
    remade::give(&mut g, m, Gift::INDESTRUCTIBLE, true, "grant");
    assert!(!g.perm(m).fly && values::indestructible(&g, m));
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.perm(m).fly && !values::indestructible(&g, m));
    assert_eq!(pt(&g, m), (6, 6));
}

#[test]
fn a_later_animation_of_a_songed_permanent_applies_now() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    aura(&mut g, m, "Song of the Dryads", "forest");
    assert_eq!(values::ptypes(&g, m), Types::LAND);
    let animated = sim_core::impls::lands::animate(&mut g, P1, m, 2, 2, &[], false);
    assert!(g.is_creature(animated));
    assert_eq!(pt(&g, animated), (2, 2));
}
