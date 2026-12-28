//! Regression coverage for the ninth mana repair round.
mod play_common;
use play_common::*;
use sim_core::engine::mana::{can_pay, mana_units};

#[test]
fn recursive_unit_valuation_child() {
    let Ok(name) = std::env::var("MANA10_VALUE") else { return };
    let mut g = table(&["kefka", "seph"]);
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).cmd_in_zone = false;
    lands(&mut g, P0, "Swamp", 3, false);
    perm(&mut g, P0, "Bog Witch");
    perm(&mut g, P0, &name);
    hand(&mut g, P0, &["Asylum Visitor", "Sign in Blood", "Swamp", "Vampire Nighthawk"]);
    assert!(can_pay(&g, P0, 1, "B", false));
    assert!(!mana_units(&g, P0, false).is_empty());
}

#[test]
fn card_valuation_can_ask_for_units_without_reentering_itself() {
    for name in
        ["Containment Construct", "Faith of the Devoted", "Moonstone, Harsh Mistress", "Marvin, Murderous Mimic"]
    {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "recursive_unit_valuation_child"])
            .env("MANA10_VALUE", name)
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

fn bare(ident: &str) -> Game {
    let mut g = table(&["kefka", "seph"]);
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).ident = sim_core::cards::Colors::from_letters(ident);
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    g
}

#[test]
fn empty_pool_forgets_the_previous_payment_reservation() {
    let mut pool = sim_core::human::mana::ManaPool::default();
    pool.keep = [1; 7];
    pool.empty();
    assert_eq!(pool.keep, [0; 7]);
}

#[test]
fn every_pool_payment_consumes_only_the_haste_mana_it_spent() {
    use sim_core::human::mana::{ManaPool, Spending};
    let g = bare("R");
    for (spell, expected) in [(None, 2), (Some("Sol Ring"), 2), (Some("Goblin Lackey"), 1)] {
        let mut pool = ManaPool::default();
        pool.add('R', 3);
        pool.haste = 2;
        pool.spending = spell.map(|n| Spending::Card(card(&g, n)));
        assert!(pool.pay(&g, P0, 1, ""));
        assert_eq!(pool.haste, expected, "{spell:?}");
        assert!(pool.pay(&g, P0, 2, ""));
        assert_eq!(pool.haste, 0);
    }
}

