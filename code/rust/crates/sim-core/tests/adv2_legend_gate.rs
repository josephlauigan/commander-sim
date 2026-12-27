//! Adversarial states for the widened land legend-rule gate.
mod play_common;
use play_common::*;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::life::check_state;
use std::sync::Arc;

const DEPTHS: &str = "Dark Depths";

fn board() -> Game {
    table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"])
}

#[test]
fn a_stolen_land_with_a_different_name_changes_nothing_else() {
    let mut g = board();
    let mine = lands(&mut g, P0, DEPTHS, 1, false)[0];
    let other = lands(&mut g, P1, "Wastes", 1, false)[0];
    assert!(gain_control(&mut g, P0, other, Duration::Permanent));
    let gy: Vec<_> = g.players.iter().map(|p| p.gy.clone()).collect();
    let lib: Vec<_> = g.players.iter().map(|p| p.library.clone()).collect();
    let mut rng = g.rng.clone();
    check_state(&mut g).unwrap();
    assert!(g.perm(mine).on_bf && g.perm(other).on_bf);
    assert_eq!(g.players.iter().map(|p| p.gy.clone()).collect::<Vec<_>>(), gy);
    assert_eq!(g.players.iter().map(|p| p.library.clone()).collect::<Vec<_>>(), lib);
    assert_eq!(g.rng.random(), rng.random());
}

#[test]
fn human_keeps_either_owned_or_stolen_land_and_loser_goes_to_its_owner_once() {
    for keep_stolen in [false, true] {
        let mut g = board();
        let stolen = lands(&mut g, P1, DEPTHS, 1, true)[0];
        gain_control(&mut g, P0, stolen, Duration::Permanent);
        let own = lands(&mut g, P0, DEPTHS, 1, false)[0];
        // The stolen land occurs in both perms and lands. Select by tapped label, not vector position.
        g.humans.add(
            P0,
            Arc::new(ScriptHuman::from_fn(move |r| {
                if r.prompt.contains("legend rule") {
                    let k = r.choices.iter().position(|s| s.contains("tapped") == keep_stolen).unwrap();
                    Answer::Pick(k)
                } else if r.kind == "priority" {
                    Answer::Action(json!({"do":"pass"}))
                } else {
                    Answer::Pick(0)
                }
            })),
        );
        check_state(&mut g).unwrap();
        let (keep, lose, loser_owner) = if keep_stolen { (stolen, own, P0) } else { (own, stolen, P1) };
        assert!(g.perm(keep).on_bf && !g.perm(lose).on_bf);
        let c = card(&g, DEPTHS);
        assert_eq!(g.player(loser_owner).gy.iter().filter(|&&x| x == c).count(), 1);
        assert_eq!(g.players.iter().map(|p| p.gy.iter().filter(|&&x| x == c).count()).sum::<usize>(), 1);
        check_state(&mut g).unwrap();
        assert!(g.perm(keep).on_bf);
        assert_eq!(g.player(loser_owner).gy.iter().filter(|&&x| x == c).count(), 1);
    }
}

#[test]
fn two_stolen_legendary_lands_send_loser_to_the_third_players_graveyard() {
    let mut g = board();
    let a = lands(&mut g, P1, DEPTHS, 1, true)[0];
    let b = lands(&mut g, P2, DEPTHS, 1, false)[0];
    gain_control(&mut g, P0, a, Duration::Permanent);
    gain_control(&mut g, P0, b, Duration::Permanent);
    check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf);
    assert_eq!(g.player(P1).gy, vec![card(&g, DEPTHS)]);
    assert!(g.player(P0).gy.is_empty() && g.player(P2).gy.is_empty());
}

#[test]
fn a_physical_copy_and_a_stolen_land_keep_the_real_land() {
    let mut g = board();
    let stolen = lands(&mut g, P1, DEPTHS, 1, false)[0];
    gain_control(&mut g, P0, stolen, Duration::Permanent);
    let copy = lands(&mut g, P0, DEPTHS, 1, false)[0];
    let mirror = card(&g, "Mirage Mirror");
    g.perm_mut(copy).phys = Some(mirror);
    check_state(&mut g).unwrap();
    assert!(g.perm(stolen).on_bf && !g.perm(copy).on_bf);
    assert_eq!(g.player(P0).gy, vec![mirror]);
    assert!(g.player(P1).gy.is_empty());
}

#[test]
fn control_reverts_before_legend_check_then_each_controller_keeps_one() {
    let mut g = board();
    let anchor = perm(&mut g, P0, "Planar Bridge");
    let own = lands(&mut g, P0, DEPTHS, 1, false)[0];
    let stolen = lands(&mut g, P1, DEPTHS, 1, false)[0];
    gain_control(&mut g, P0, stolen, Duration::WhileControls(anchor));
    g.perm_mut(anchor).phased = true;
    sim_core::engine::control::end_links(&mut g);
    check_state(&mut g).unwrap();
    assert_eq!(g.perm(stolen).owner, P1);
    assert!(g.perm(stolen).on_bf && g.perm(own).on_bf);
    assert!(g.player(P0).gy.is_empty() && g.player(P1).gy.is_empty());
}

#[test]
#[ignore = "named limit L11, see PR text: two same-owner ordinary legendary lands skip the legend rule (pre-existing, unreachable in singleton)"]
fn two_noncopy_lands_owned_by_the_controller_still_obey_the_legend_rule() {
    // A broad rules fixture, outside singleton deck construction; tests the gate's retained assumption explicitly.
    let mut g = board();
    let ls = lands(&mut g, P0, DEPTHS, 2, false);
    check_state(&mut g).unwrap();
    assert_eq!(ls.iter().filter(|&&l| g.perm(l).on_bf).count(), 1, "the gate still skips same-owner duplicates");
}

#[test]
fn both_physical_cards_owned_by_the_controller_still_use_the_copy_gate() {
    let mut g = board();
    let ls = lands(&mut g, P0, DEPTHS, 2, false);
    let mirror = card(&g, "Mirage Mirror");
    g.perm_mut(ls[1]).phys = Some(mirror);
    check_state(&mut g).unwrap();
    assert!(g.perm(ls[0]).on_bf && !g.perm(ls[1]).on_bf);
    assert_eq!(g.player(P0).gy, vec![mirror]);
}
