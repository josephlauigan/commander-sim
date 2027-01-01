//! The classes behind the review of the mana sources (fix-mana4-adv): the other cards of each, beside the review's own
//! witnesses in adv_fix_mana4.rs.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{can_pay, pay, total_mana};
use sim_core::impls::lands::{animate, count};
use sim_core::state::Step;

fn board() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g
}

fn animated(g: &mut Game, p: PlayerId, name: &str) -> (PermId, PermId) {
    let l = lands(g, p, name, 1, false)[0];
    (l, animate(g, p, l, 2, 2, &[], false))
}

// ------------------------------------------------------------------ an animated land is still a land

#[test]
fn daze_returns_an_animated_island() {
    let mut g = board();
    let (island, body) = animated(&mut g, P0, "Island");
    assert_eq!(sim_core::impls::t6_counters::islands(&g, P0), vec![island]);
    let daze = hand(&mut g, P0, &["Daze"])[0];
    assert!(sim_core::impls::t6_counters::pay_alt_cost(&mut g, P0, daze, None).unwrap().ok());
    assert_eq!(count(&g, P0), 0);
    assert!(!g.player(P0).perms.contains(&body), "the creature is gone with the land");
    let card = g.db.id("Island").unwrap();
    assert!(g.player(P0).hand.contains(&card), "the Island is back in hand");
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    assert_eq!(count(&g, P0), 0, "and it does not come back at the turn's end");
}

#[test]
fn an_animated_land_can_be_the_land_sacrificed() {
    let mut g = board();
    let (_, body) = animated(&mut g, P0, "Swamp");
    sim_core::impls::t3_korvold::sac_worst_land(&mut g, P0).unwrap();
    assert_eq!(count(&g, P0), 0);
    assert!(!g.player(P0).perms.contains(&body));
    let card = g.db.id("Swamp").unwrap();
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == card).count(), 1);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == card).count(), 1, "the card goes there once");
}

#[test]
fn fellwar_stone_sees_an_opponents_animated_land() {
    let mut g = board();
    animated(&mut g, P1, "Swamp");
    perm(&mut g, P0, "Fellwar Stone");
    assert!(can_pay(&g, P0, 0, "B", false));
}

// ------------------------------------------------------------------ "{1}, {T}: add two" sources

#[test]
fn a_signet_makes_nothing_by_itself_and_one_net_mana_with_a_land() {
    let mut g = board();
    let s = perm(&mut g, P0, "Boros Signet");
    assert_eq!(total_mana(&g, P0, false), 0);
    assert!(!can_pay(&g, P0, 0, "R", false));
    lands(&mut g, P0, "Forest", 1, false);
    assert_eq!(total_mana(&g, P0, false), 2);
    assert!(can_pay(&g, P0, 0, "RW", false));
    assert!(!can_pay(&g, P0, 1, "RW", false), "the Forest's mana went into the Signet");
    assert!(pay(&mut g, P0, 0, "RW", false).unwrap().ok());
    assert!(g.perm(s).tapped);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_filter_land_is_activated_with_a_rocks_mana() {
    let mut g = board();
    lands(&mut g, P0, "Sungrass Prairie", 1, false);
    assert!(!can_pay(&g, P0, 0, "W", false));
    perm(&mut g, P0, "Sol Ring");
    assert!(can_pay(&g, P0, 1, "GW", false), "one of Sol Ring's two activates the Prairie");
    assert!(!can_pay(&g, P0, 2, "GW", false));
}

#[test]
fn a_filter_land_lent_an_ability_activates_a_signet() {
    let mut g = board();
    let lantern = perm(&mut g, P0, "Chromatic Lantern");
    g.perm_mut(lantern).tapped = true;
    lands(&mut g, P0, "Skycloud Expanse", 1, false);
    perm(&mut g, P0, "Azorius Signet");
    assert_eq!(total_mana(&g, P0, false), 2);
    assert!(can_pay(&g, P0, 0, "WU", false), "the Expanse's lent ability is the only mana that needs no mana");
    assert!(pay(&mut g, P0, 0, "WU", false).unwrap().ok());
}

#[test]
fn a_persons_automatic_payment_pays_into_the_signet() {
    let mut g = board();
    perm(&mut g, P0, "Boros Signet");
    lands(&mut g, P0, "Forest", 1, false);
    seat(&mut g, P0, vec![]);
    assert!(sim_core::human::mana::tap_to_pay(&mut g, P0, 0, "RW").unwrap());
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped));
    assert_eq!(pool_total(&g, P0), 2, "the Forest's mana is in the Signet: its pair waits to be spent");
}

#[test]
fn a_phased_out_land_is_neither_sacrificed_nor_counted() {
    let mut g = board();
    let l = lands(&mut g, P0, "Swamp", 2, false);
    sim_core::engine::zones::teferis_protection(&mut g, P0);
    assert_eq!(count(&g, P0), 0);
    sim_core::impls::t3_korvold::sac_worst_land(&mut g, P0).unwrap();
    sim_core::impls::lands::sac_land(&mut g, P0, l[0]).unwrap();
    sim_core::impls::fixes::destroy_land(&mut g, P0, l[1]).unwrap();
    assert_eq!(g.player(P0).lands, l);
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn the_ais_count_of_open_mana_takes_the_signets_one_off() {
    let mut g = board();
    perm(&mut g, P0, "Boros Signet");
    assert_eq!(sim_core::ai::brain::open_mana(&g, P0, None), 0);
    lands(&mut g, P0, "Forest", 1, false);
    assert_eq!(sim_core::ai::brain::open_mana(&g, P0, None), 2);
}

#[test]
fn next_turns_mana_counts_a_signet_as_one() {
    let mut g = board();
    lands(&mut g, P0, "Forest", 1, false);
    let before = sim_core::engine::mana::next_turn_mana(&g, P0);
    perm(&mut g, P0, "Boros Signet");
    assert_eq!(sim_core::engine::mana::next_turn_mana(&g, P0), before + 1);
}
