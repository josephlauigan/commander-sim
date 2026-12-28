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
