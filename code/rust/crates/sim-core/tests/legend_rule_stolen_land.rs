//! CR 704.5j for lands: a player who controls two legendary lands of the same name keeps one, even when neither is a copy
//! (`engine/life.rs` `sba_legend` counts lands when one is a copy or is owned by another player). The loser goes to its
//! owner's graveyard.
mod play_common;
use play_common::*;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::values::card_name;

const DEPTHS: &str = "Dark Depths";

fn live_depths(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).lands.iter().copied().filter(|&l| g.perm(l).on_bf && card_name(g, l) == Some(DEPTHS)).collect()
}

fn depths_in_gy(g: &Game, p: PlayerId) -> usize {
    let c = card(g, DEPTHS);
    g.player(p).gy.iter().filter(|&&x| x == c).count()
}

#[test]
fn a_stolen_legendary_land_and_the_players_own_copy_leave_one_and_the_loser_goes_to_its_owner() {
    let mut g = table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"]);
    let theirs = lands(&mut g, P1, DEPTHS, 1, false)[0];
    assert!(gain_control(&mut g, P0, theirs, Duration::Permanent));
    assert_eq!(g.perm(theirs).orig, P1);
    assert_eq!(live_depths(&g, P0).len(), 1);
    // the player's own Dark Depths arrives: two non-copy legendary lands with one name under one controller
    lands(&mut g, P0, DEPTHS, 1, false);
    sim_core::engine::life::check_state(&mut g).unwrap();
    let left = live_depths(&g, P0);
    assert_eq!(left.len(), 1, "the legend rule left both lands");
    // the one that was put into a graveyard is in its owner's: the survivor's owner is the other player
    let survivor_owner = g.perm(left[0]).orig;
    let loser_owner = if survivor_owner == P0 { P1 } else { P0 };
    assert_eq!(depths_in_gy(&g, loser_owner), 1, "the loser did not reach its owner's graveyard");
    assert_eq!(depths_in_gy(&g, survivor_owner), 0);
}

#[test]
fn each_player_with_their_own_legendary_land_keeps_it() {
    let mut g = table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"]);
    let mine = lands(&mut g, P0, DEPTHS, 1, false)[0];
    let theirs = lands(&mut g, P1, DEPTHS, 1, false)[0];
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(g.perm(mine).on_bf && g.perm(theirs).on_bf, "the rule is per controller");
    assert_eq!((live_depths(&g, P0).len(), live_depths(&g, P1).len()), (1, 1));
    assert_eq!((depths_in_gy(&g, P0), depths_in_gy(&g, P1)), (0, 0));
}
