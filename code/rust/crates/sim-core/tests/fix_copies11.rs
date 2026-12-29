//! Regression coverage for the eleventh copy-effect repair round.
mod play_common;
use play_common::*;
use sim_core::ids::PlayerId;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

#[test]
fn removal_answers_lethal_before_comparing_a_lands_mana() {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    g.player_mut(P0).life = 1;
    let attacker = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(attacker).sick = false;
    lands(&mut g, P1, "Swamp", 30, false);
    let coffers = lands(&mut g, P1, "Cabal Coffers", 1, false)[0];
    lands(&mut g, P0, "Mountain", 3, false);
    let spell = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[coffers, attacker], 0, None).unwrap());
    assert!(!g.perm(attacker).on_bf);
}

#[test]
fn removal_recognizes_the_basic_under_an_animated_land() {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    let forest = lands(&mut g, P1, "Forest", 1, false)[0];
    let animated = sim_core::impls::lands::animate(&mut g, P1, forest, 30, 30, &[], false);
    let target = perm(&mut g, P1, "Grave Pact");
    lands(&mut g, P0, "Mountain", 3, false);
    let spell = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[animated, target], 0, None).unwrap());
    assert!(g.perm(animated).on_bf);
    assert!(!g.perm(target).on_bf);
}
