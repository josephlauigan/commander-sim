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
fn lost_land_abilities_also_disable_attached_mana() {
    let mut g = bare("G");
    let l = lands(&mut g, P0, "Forest", 1, false)[0];
    let aura = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(aura).attached = Some(l);
    g.perm_mut(l).neutered = true;
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 0);
    assert!(!can_pay(&g, P0, 0, "G", false));
}

#[test]
fn lost_land_abilities_keep_the_basic_types_granted_by_dryad() {
    let mut g = bare("WUBRG");
    let l = lands(&mut g, P0, "Wastes", 1, false)[0];
    perm(&mut g, P0, "Dryad of the Ilysian Grove");
    g.perm_mut(l).neutered = true;
    assert_eq!(sim_core::engine::mana::land_colors_with_board(&g, P0, l), sim_core::cards::Colors::ALL);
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

#[test]
fn a_lent_colour_avoids_tomb_damage_even_if_the_tomb_makes_more() {
    let mut g = bare("B");
    lands(&mut g, P0, "Ancient Tomb", 2, false);
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P1, "Damping Sphere");
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
    g.player_mut(P0).life = 1;
    assert!(sim_core::engine::mana::pay(&mut g, P0, 2, "", false).unwrap().ok());
    assert_eq!(g.player(P0).life, 1);
}

fn pay_then_tax(g: &mut Game, _: PermId, p: PlayerId, _: i64) -> sim_core::flow::Res<bool> {
    assert!(sim_core::engine::mana::pay(g, p, 0, "", false)?.ok());
    Ok(can_pay(g, p, 2, "", false))
}

fn opponent_tax(g: &mut Game, _: PermId, _: PlayerId, _: i64) -> sim_core::flow::Res<bool> {
    Ok(can_pay(g, P1, 2, "", false))
}

#[test]
fn ability_restriction_ends_at_payment_and_belongs_to_the_payer() {
    use sim_core::hooks::Action;
    for other in [false, true] {
        let mut g = bare("G");
        let elf = perm(&mut g, P0, "Llanowar Elves");
        perm(&mut g, if other { P1 } else { P0 }, "Shang-Chi, Master of Kung Fu");
        let a = Action::Ability { src: elf, f: if other { opponent_tax } else { pay_then_tax }, arg: 0 };
        assert!(!sim_core::ai::act::perform(&mut g, P0, &a).unwrap(), "opponent {other}");
        assert!(g.paying_ability.is_none());
    }
}

#[test]
fn person_chooses_ninjutsu_card_and_attacker_before_paying() {
    use sim_core::state::Step;
    use std::sync::Arc;
    for decline in [false, true] {
        let mut g = bare("UB");
        hand(&mut g, P0, &["Ninja of the Deep Hours"]);
        let a = perm(&mut g, P0, "Llanowar Elves");
        let b = perm(&mut g, P0, "Elvish Visionary");
        lands(&mut g, P0, "Island", 2, false);
        g.step = Step::Combat;
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" || r.kind == "respond" {
                Answer::Action(json!({"do":"pass"}))
            } else if decline {
                Answer::Decline
            } else if r.choices.iter().any(|x| x.contains("Elvish Visionary")) {
                Answer::Pick(r.choices.iter().position(|x| x.contains("Elvish Visionary")).unwrap())
            } else if r.choices.is_empty() {
                Answer::Yes
            } else {
                Answer::Pick(0)
            }
        }));
        g.humans.add(P0, h.clone());
        let mut atk = vec![a, b];
        sim_core::cardcode::defend_hooks(&mut g, P0, &mut atk, P1, &mut vec![]).unwrap();
        assert!(!h.asked().is_empty());
        if decline {
            assert_eq!(atk, [a, b]);
            assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
        } else {
            assert!(atk.contains(&a));
            assert!(!atk.contains(&b));
            assert!(g.player(P0).hand.contains(&card(&g, "Elvish Visionary")));
            assert!(atk.iter().any(|&m| g.perm(m).name == "Ninja of the Deep Hours"));
        }
    }
}

#[test]
fn coloured_leftover_counts_past_five_before_lands_first() {
    for n in [7, 12] {
        let mut g = bare("B");
        let ls = lands(&mut g, P0, "Swamp", n, false);
        let ring = perm(&mut g, P0, "Sol Ring");
        assert!(sim_core::engine::mana::pay(&mut g, P0, 2, "", false).unwrap().ok());
        assert!(g.perm(ring).tapped);
        assert!(ls.iter().all(|&m| !g.perm(m).tapped));
    }
}

#[test]
fn exactly_equal_payments_use_lands_before_nonlands() {
    let mut g = bare("");
    let ls = lands(&mut g, P0, "Wastes", 10, false);
    let ring = perm(&mut g, P0, "Sol Ring");
    assert!(sim_core::engine::mana::pay(&mut g, P0, 2, "", false).unwrap().ok());
    assert!(!g.perm(ring).tapped);
    assert_eq!(ls.iter().filter(|&&m| g.perm(m).tapped).count(), 2);
}

#[test]
fn arena_haste_mana_is_spent_on_the_spell_that_requested_it() {
    for arena_first in [false, true] {
        let mut g = bare("R");
        if arena_first {
            lands(&mut g, P0, "Arena of Glory", 1, false);
        }
        lands(&mut g, P0, "Mountain", 3, false);
        if !arena_first {
            lands(&mut g, P0, "Arena of Glory", 1, false);
        }
        let c = card(&g, "Goblin Piledriver");
        assert!(sim_core::testkit::parts::pay_spell(&mut g, P0, c, 1, "R", false).unwrap());
        let arena = g.player(P0).lands.iter().copied().find(|&l| g.perm(l).name == "Arena of Glory").unwrap();
        if g.perm(arena).data.int(sim_core::state::DataKey::Frozen) > 0 {
            assert!(g.haste_cast.is_some());
            assert_eq!(g.player(P0).mana.get(sim_core::engine::pool::Kind::R), 0);
        }
    }
}

#[test]
fn a_combo_that_needs_no_haste_does_not_exert_arena() {
    let mut g = bare("URG");
    let arena = lands(&mut g, P0, "Arena of Glory", 1, false)[0];
    lands(&mut g, P0, "Forest", 1, false);
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Mountain", 2, false);
    perm(&mut g, P0, "Basalt Monolith");
    let c = card(&g, "Kinnan, Bonder Prodigy");
    assert!(sim_core::cardcode::combo_imp(&g, P0, c) >= 9.0);
    assert!(sim_core::testkit::parts::pay_spell(&mut g, P0, c, 0, "GU", false).unwrap());
    assert_eq!(g.perm(arena).data.int(sim_core::state::DataKey::Frozen), 0);
}

#[test]
fn ai_noncreature_payment_preserves_marked_red_for_a_creature() {
    use sim_core::engine::pool::Kind;
    let mut g = bare("R");
    g.player_mut(P0).mana.add(Kind::R, 3);
    g.player_mut(P0).mana.mark_haste(2);
    let ring = card(&g, "Sol Ring");
    assert!(sim_core::testkit::parts::pay_spell(&mut g, P0, ring, 1, "", false).unwrap());
    assert_eq!(g.player(P0).mana.haste(), 2);
    let goblin = card(&g, "Goblin Lackey");
    assert!(sim_core::testkit::parts::pay_spell(&mut g, P0, goblin, 0, "R", false).unwrap());
    assert!(g.haste_cast.is_some());
}

#[test]
fn a_damped_lent_ability_is_not_tripled_again() {
    let mut g = bare("B");
    lands(&mut g, P0, "Ancient Tomb", 2, false);
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P1, "Damping Sphere");
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
    g.player_mut(P0).life = 1;
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 2);
    assert!(!can_pay(&g, P0, 3, "", false));
}

#[test]
fn exact_leftover_ranking_does_not_change_when_floats_use_more_buckets() {
    let mut g = bare("WUBRG");
    perm(&mut g, P0, "Nyxbloom Ancient");
    lands(&mut g, P0, "Underground River", 1, false);
    for n in ["Swamp", "City of Brass"] {
        let l = lands(&mut g, P0, n, 1, false)[0];
        let a = perm(&mut g, P0, "Wild Growth");
        g.perm_mut(a).attached = Some(l);
    }
    perm(&mut g, P0, "Dimir Signet");
    perm(&mut g, P0, "Boros Signet");
    assert!(sim_core::engine::mana::pay(&mut g, P0, 1, "WWUU", false).unwrap().ok());
    assert!(can_pay(&g, P0, 0, "BBBBBBBBB", false));
}

#[test]
fn reserving_haste_mana_does_not_prevent_a_legal_filter_payment() {
    use sim_core::engine::pool::Kind;
    for (red, generic) in [(1, 1), (2, 2)] {
        let mut g = bare("WU");
        g.player_mut(P0).mana.add(Kind::R, red);
        g.player_mut(P0).mana.mark_haste(red);
        perm(&mut g, P0, "Azorius Signet");
        let c = card(&g, "Ninja of the Deep Hours");
        assert!(sim_core::testkit::parts::can_pay_spell(&g, P0, c, generic, "U", false));
        assert!(sim_core::testkit::parts::pay_spell(&mut g, P0, c, generic, "U", false).unwrap());
        assert_eq!(g.haste_cast.is_some(), red == 2);
    }
}

#[test]
fn haste_mana_spent_to_activate_a_filter_does_not_give_the_spell_haste() {
    use sim_core::engine::pool::Kind;
    let mut g = bare("WU");
    g.player_mut(P0).mana.add(Kind::R, 1);
    g.player_mut(P0).mana.mark_haste(1);
    perm(&mut g, P0, "Azorius Signet");
    let c = card(&g, "Ninja of the Deep Hours");
    assert!(sim_core::testkit::parts::pay_spell(&mut g, P0, c, 0, "U", false).unwrap());
    assert!(g.haste_cast.is_none());
}
