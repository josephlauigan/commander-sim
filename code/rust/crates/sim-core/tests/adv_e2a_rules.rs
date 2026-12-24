//! Independent adversarial rules tests for E2a (Thought-Knot Seer, Oblivion Sower, Desolation Twin, Matter Reshaper,
//! Ulamog, the Ceaseless Hunger). Each test states the Oracle/rules result; a failing test is a defect in the PR.
mod play_common;
use play_common::*;
use sim_core::engine::control::{self, Duration};
use sim_core::engine::values::card_name;
use sim_core::engine::{cast, combat, removal, zones};
use sim_core::ids::CardId;
use sim_core::state::Ctx;

const TKS: &str = "Thought-Knot Seer";
const SOWER: &str = "Oblivion Sower";
const TWIN: &str = "Desolation Twin";
const RESHAPER: &str = "Matter Reshaper";
const HUNGER: &str = "Ulamog, the Ceaseless Hunger";

fn duel() -> Game {
    let mut g = table(&["molecule_man", "tymna_esior"]);
    g.log = Some(vec![]);
    g
}

fn tbl() -> Game {
    let mut g = table(&["molecule_man", "tymna_esior", "seph", "kefka"]);
    g.log = Some(vec![]);
    g
}

fn set_hand(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<CardId> {
    g.player_mut(p).hand.clear();
    hand(g, p, names)
}

fn set_top(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| take(g, p, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(p).library.push(c);
    }
}

fn clear_board(g: &mut Game) {
    for i in 0..g.players.len() {
        let q = PlayerId(i as u8);
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
}

fn exile_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).exile.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn person(g: &mut Game, p: PlayerId, f: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(f));
    g.humans.add(p, h.clone());
    h
}

use std::sync::Arc;

fn cast_from_hand(g: &mut Game, p: PlayerId, name: &str) -> bool {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
}

// ------------------------------------------------------------------ Thought-Knot Seer
#[test]
fn seer_stolen_leaves_trigger_is_the_thiefs_and_cannot_target_the_thief() {
    // CR 603.10a / 603.3a: the leaves trigger is controlled by the Seer's controller as it left (the thief P1); "target
    // opponent" means an opponent of P1, never P1 itself. The card goes to its owner's (P0's) graveyard.
    let mut g = tbl();
    let t = perm(&mut g, P0, TKS);
    assert!(control::gain_control(&mut g, P1, t, Duration::Permanent));
    let before: Vec<usize> = (0..4).map(|i| g.player(PlayerId(i)).hand.len()).collect();
    removal::apply_removal(&mut g, Some(P2), t, "destroy", None).unwrap();
    let after: Vec<usize> = (0..4).map(|i| g.player(PlayerId(i)).hand.len()).collect();
    assert_eq!(after[1], before[1], "the thief's own hand must not be the target: {:?}", g.log);
    let drawn: usize = (0..4).map(|i| after[i] - before[i]).sum();
    assert_eq!(drawn, 1, "exactly one opponent of the thief draws: {before:?} {after:?} {:?}", g.log);
}

#[test]
fn seer_stolen_enters_trigger_exiles_from_an_opponent_of_the_thief() {
    // a Seer entering under P1's control (flicker/steal-enters): P1 exiles a card from an opponent's hand of P1, never its own
    let mut g = duel();
    set_hand(&mut g, P0, &["Sol Ring", "Mind Stone"]);
    set_hand(&mut g, P1, &["Arcane Signet"]);
    let c = take(&mut g, P0, TKS);
    zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    assert_eq!(g.player(P1).hand.len(), 1, "P1 keeps its own card: {:?}", g.log);
    assert_eq!(exile_names(&g, P0).len(), 1, "P1's Seer exiled a card from P0's hand: {:?}", g.log);
}

#[test]
fn seer_leaves_by_bounce_or_exile_is_not_doubled_by_teysa() {
    // Teysa Karlov doubles triggers caused by a creature DYING only. A Seer that is bounced or exiled draws one card.
    for how in ["bounce", "exile"] {
        let mut g = duel();
        perm(&mut g, P0, "Teysa Karlov");
        let t = perm(&mut g, P0, TKS);
        let n = g.player(P1).hand.len();
        removal::apply_removal(&mut g, Some(P1), t, how, None).unwrap();
        assert_eq!(g.player(P1).hand.len(), n + 1, "{how}: exactly one card, Teysa does not apply: {:?}", g.log);
    }
}

#[test]
fn seer_leaves_by_death_is_doubled_by_teysa() {
    let mut g = duel();
    perm(&mut g, P0, "Teysa Karlov");
    let t = perm(&mut g, P0, TKS);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), t, "destroy", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n + 2, "dying Seer: Teysa adds one: {:?}", g.log);
}

#[test]
fn seer_two_seers_each_exile_a_card() {
    let mut g = duel();
    set_hand(&mut g, P1, &["Sol Ring", "Mind Stone", "Arcane Signet", "Island"]);
    perm(&mut g, P0, TKS);
    perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1).len(), 2, "{:?}", g.log);
    assert_eq!(g.player(P1).hand.len(), 2);
}

#[test]
fn seer_exiled_card_is_the_opponents_and_stays_when_the_seer_leaves() {
    let mut g = duel();
    set_hand(&mut g, P1, &["Sol Ring"]);
    let t = perm(&mut g, P0, TKS);
    assert!(g.player(P0).exile.is_empty());
    assert_eq!(exile_names(&g, P1), vec!["Sol Ring"]);
    removal::apply_removal(&mut g, Some(P1), t, "destroy", None).unwrap();
    assert_eq!(exile_names(&g, P1), vec!["Sol Ring"], "the exile is permanent: {:?}", g.log);
}

#[test]
fn seer_empty_hand_target_still_gets_leaves_draw() {
    let mut g = duel();
    g.player_mut(P1).hand.clear();
    let t = perm(&mut g, P0, TKS);
    assert!(g.player(P1).exile.is_empty());
    removal::apply_removal(&mut g, Some(P1), t, "destroy", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), 1);
}

#[test]
fn seer_rest_in_peace_does_not_stop_the_exile_or_the_draw() {
    // Rest in Peace changes graveyard arrivals only: the Seer is exiled instead of dying, the leaves trigger still happens
    let mut g = duel();
    perm(&mut g, P1, "Rest in Peace");
    set_hand(&mut g, P1, &["Sol Ring"]);
    let t = perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1), vec!["Sol Ring"], "{:?}", g.log);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), t, "destroy", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n + 1, "{:?}", g.log);
}

#[test]
fn seer_person_sees_the_whole_revealed_hand_including_lands() {
    // "target opponent reveals their hand": a person choosing the card must be shown the lands too (they are revealed)
    let mut g = duel();
    set_hand(&mut g, P1, &["Sol Ring", "Island", "Swamp"]);
    let h = person(&mut g, P0, |r| {
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    perm(&mut g, P0, TKS);
    let mut seen = String::new();
    for r in h.asked() {
        seen.push_str(&r.prompt);
        for c in &r.choices {
            seen.push_str(c);
        }
    }
    for (_, t) in h.told() {
        seen.push_str(&t);
    }
    assert!(seen.contains("Island") && seen.contains("Swamp"), "the revealed lands are shown to the person: {seen}");
}

// ------------------------------------------------------------------ Oblivion Sower
#[test]
fn sower_hexproof_opponent_cannot_be_targeted() {
    // a lone opponent with hexproof (Leyline-style) leaves no legal target: nothing is exiled
    let mut g = duel();
    perm(&mut g, P1, "Shalai, Voice of Plenty");
    let before = g.player(P1).library.len();
    cast_from_hand(&mut g, P0, SOWER);
    assert_eq!(g.player(P1).library.len(), before, "{:?}", g.log);
}

#[test]
fn sower_commander_in_the_top_four_may_go_to_the_command_zone() {
    // CR 903.9a: a commander that would be put into exile from anywhere may go to the command zone instead; the PR's own
    // limit ELD-CMD says the engine always sends an exiled commander there. exile_top ignores it.
    let mut g = duel();
    let c = g.player(P1).cmd;
    g.player_mut(P1).set_cmd_zone(c, false);
    g.player_mut(P1).library.retain(|&x| x != c);
    g.player_mut(P1).library.push(c);
    cast_from_hand(&mut g, P0, SOWER);
    assert!(!g.player(P1).exile.contains(&c), "the commander card is not left in exile: {:?}", g.log);
    assert!(g.player(P1).cmd_zone_of(c), "it is in the command zone: {:?}", g.log);
}

#[test]
fn hunger_attack_commander_in_the_top_twenty_goes_to_the_command_zone() {
    let mut g = duel();
    let u = perm(&mut g, P0, HUNGER);
    let c = g.player(P1).cmd;
    g.player_mut(P1).set_cmd_zone(c, false);
    g.player_mut(P1).library.retain(|&x| x != c);
    g.player_mut(P1).library.push(c);
    g.atk_targets = vec![(u, P1)];
    combat::attack_triggers(&mut g, P0, &[u], P1).unwrap();
    assert!(!g.player(P1).exile.contains(&c), "the commander card is not left in exile: {:?}", g.log);
    assert!(g.player(P1).cmd_zone_of(c), "it is in the command zone: {:?}", g.log);
}

#[test]
fn sower_stolen_land_exiled_goes_to_its_owners_exile() {
    // the Forest is P1's card on P0's battlefield; exiling it sends the card to P1's exile (Hunger's own-land path)
    let mut g = duel();
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    cast_from_hand(&mut g, P0, SOWER);
    let f = g
        .player(P0)
        .lands
        .iter()
        .copied()
        .find(|&l| card_name(&g, l) == Some("Forest"))
        .expect("Sower took the Forest");
    assert_eq!(g.perm(f).orig, P1);
    sim_core::impls::yoshimaru_p7::exile_land(&mut g, f).unwrap();
    assert!(exile_names(&g, P1).contains(&"Forest".to_string()), "back in its owner's exile: {:?}", g.log);
    assert!(!exile_names(&g, P0).contains(&"Forest".to_string()), "not the controller's exile");
}

#[test]
fn sower_library_exactly_empty_and_nonlands_only() {
    let mut g = duel();
    g.player_mut(P1).library.clear();
    cast_from_hand(&mut g, P0, SOWER);
    assert!(g.player(P1).exile.is_empty() && g.player(P1).alive && !g.over, "{:?}", g.log);
}

#[test]
fn sower_takes_lands_exiled_with_a_stolen_mark_is_not_required_but_opponent_lands_in_other_exiles_are_not_taken() {
    let mut g = tbl();
    let other = take(&mut g, P2, "Mountain");
    g.player_mut(P2).exile.push(other);
    set_top(&mut g, P1, &["Island", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    let n1 = g.player(P1).name;
    person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Oblivion Sower: which opponent") {
            return Answer::Pick(r.choices.iter().position(|c| c.contains(&n1)).unwrap());
        }
        if r.prompt.starts_with("Oblivion Sower: put which land") {
            return Answer::Pick(0);
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    cast_from_hand(&mut g, P0, SOWER);
    assert!(g.player(P2).exile.contains(&other), "P2's Mountain stays");
}

// ------------------------------------------------------------------ Desolation Twin
#[test]
fn twin_token_is_a_colorless_ten_ten_eldrazi_creature_named_eldrazi() {
    let mut g = duel();
    cast_from_hand(&mut g, P0, TWIN);
    let toks: Vec<PermId> = g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
    assert_eq!(toks.len(), 1, "{:?}", g.log);
    let t = g.perm(toks[0]);
    assert_eq!((t.pow, t.tgh), (10, 10));
    assert!(t.ttypes.iter().any(|x| &**x == "eldrazi"), "an Eldrazi creature token: {:?}", t.ttypes);
    assert!(t.colors.is_empty(), "colorless");
    assert!(g.is_creature(toks[0]));
}

#[test]
fn twin_doubling_season_makes_two_tokens() {
    let mut g = duel();
    perm(&mut g, P0, "Doubling Season");
    cast_from_hand(&mut g, P0, TWIN);
    let n = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).pow == 10).count();
    assert_eq!(n, 2, "{:?}", g.log);
}

#[test]
fn twin_token_leaving_is_not_a_card_in_any_graveyard() {
    let mut g = duel();
    cast_from_hand(&mut g, P0, TWIN);
    let t = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).token).unwrap();
    removal::apply_removal(&mut g, Some(P1), t, "destroy", None).unwrap();
    assert!(!on(&g, t));
    assert!(g.player(P0).gy.iter().all(|&c| &*g.db.get(c).name != TWIN));
}

// ------------------------------------------------------------------ Matter Reshaper
#[test]
fn reshaper_rest_in_peace_exiles_it_no_dies_trigger() {
    let mut g = duel();
    perm(&mut g, P1, "Rest in Peace");
    let m = perm(&mut g, P0, RESHAPER);
    set_top(&mut g, P0, &["Sol Ring"]);
    let len = g.player(P0).library.len();
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    assert!(!on(&g, m));
    assert_eq!(g.player(P0).library.len(), len, "with Rest in Peace it never dies: no reveal: {:?}", g.log);
}

#[test]
fn reshaper_token_copy_dies_and_triggers() {
    let mut g = duel();
    let m = perm(&mut g, P0, RESHAPER);
    let t = zones::token_copy_of(&mut g, P0, m, &[]).unwrap()[0];
    set_top(&mut g, P0, &["Ghostly Prison"]);
    let len = g.player(P0).library.len();
    removal::apply_removal(&mut g, Some(P1), t, "destroy", None).unwrap();
    assert_eq!(g.player(P0).library.len(), len - 1, "a token copy of Reshaper reveals when it dies: {:?}", g.log);
}

#[test]
fn reshaper_person_putting_a_second_legend_applies_the_legend_rule() {
    let mut g = duel();
    perm(&mut g, P0, "Thrasios, Triton Hero");
    let m = perm(&mut g, P0, RESHAPER);
    set_top(&mut g, P0, &["Thrasios, Triton Hero"]);
    person(&mut g, P0, |r| {
        if r.prompt.starts_with("Matter Reshaper") {
            return Answer::Pick(0);
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    let n = g
        .player(P0)
        .perms
        .iter()
        .filter(|&&x| g.perm(x).on_bf && card_name(&g, x) == Some("Thrasios, Triton Hero"))
        .count();
    assert_eq!(n, 1, "the legend rule leaves one Thrasios once state-based actions are checked: {:?}", g.log);
}

#[test]
fn reshaper_top_card_goes_to_hand_when_player_declines_battlefield() {
    let mut g = duel();
    let m = perm(&mut g, P0, RESHAPER);
    set_top(&mut g, P0, &["Sol Ring"]);
    let ring = card(&g, "Sol Ring");
    person(&mut g, P0, |r| {
        if r.prompt.starts_with("Matter Reshaper") {
            return Answer::Pick(1);
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    assert!(g.player(P0).hand.contains(&ring), "{:?}", g.log);
}

// ------------------------------------------------------------------ Ulamog, the Ceaseless Hunger
fn hunger_person(g: &mut Game, want: [&'static str; 2]) -> Arc<ScriptHuman> {
    let n = std::sync::atomic::AtomicUsize::new(0);
    person(g, P0, move |r| {
        if r.prompt.starts_with("Ulamog, the Ceaseless Hunger: exile which two") {
            let w = want[n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) % 2];
            return Answer::Pick(r.choices.iter().position(|c| c.contains(w)).expect("offered"));
        }
        if r.prompt.to_lowercase().contains("ward") {
            return Answer::Decline;
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    })
}

#[test]
fn hunger_unpaid_ward_counters_the_whole_trigger() {
    // CR 702.21a: ward counters the triggered ability itself; the other target is not exiled either
    let mut g = duel();
    clear_board(&mut g);
    let octavia = perm(&mut g, P1, "Octavia, Living Thesis");
    let ring = perm(&mut g, P1, "Sol Ring");
    hunger_person(&mut g, ["Octavia", "Sol Ring"]);
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(on(&g, octavia), "Octavia's ward was not paid: {:?}", g.log);
    assert!(on(&g, ring), "the countered trigger exiles neither target: {:?}", g.log);
}

#[test]
fn hunger_terror_of_the_peaks_tax_is_for_spells_not_triggers() {
    let mut g = duel();
    clear_board(&mut g);
    let terror = perm(&mut g, P1, "Terror of the Peaks");
    let ring = perm(&mut g, P1, "Sol Ring");
    let life = g.player(P0).life;
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(!on(&g, terror) && !on(&g, ring), "{:?}", g.log);
    assert_eq!(g.player(P0).life, life, "Terror taxes spells that target it, not abilities: {:?}", g.log);
}

#[test]
fn hunger_attack_is_doubled_by_isshin() {
    let mut g = duel();
    perm(&mut g, P0, "Isshin, Two Heavens as One");
    let u = perm(&mut g, P0, HUNGER);
    g.atk_targets = vec![(u, P1)];
    let len = g.player(P1).library.len();
    combat::attack_triggers(&mut g, P0, &[u], P1).unwrap();
    assert_eq!(g.player(P1).library.len(), len.saturating_sub(40), "Isshin adds a second instance: {:?}", g.log);
}

#[test]
fn hunger_copy_attack_trigger_works() {
    let mut g = duel();
    clear_board(&mut g);
    perm(&mut g, P1, HUNGER); // the opposing legend: a copy under P0 is not a second copy under one controller
    let img = perm(&mut g, P0, "Phantasmal Image");
    assert_eq!(card_name(&g, img), Some(HUNGER));
    g.atk_targets = vec![(img, P1)];
    let len = g.player(P1).library.len();
    combat::attack_triggers(&mut g, P0, &[img], P1).unwrap();
    assert_eq!(g.player(P1).library.len(), len - 20, "{:?}", g.log);
}

#[test]
fn hunger_stolen_hunger_attack_hits_its_controllers_defender_not_the_owner() {
    let mut g = tbl();
    let u = perm(&mut g, P0, HUNGER);
    assert!(control::gain_control(&mut g, P1, u, Duration::Permanent));
    g.atk_targets = vec![(u, P0)];
    let (l0, l2) = (g.player(P0).library.len(), g.player(P2).library.len());
    combat::attack_triggers(&mut g, P1, &[u], P0).unwrap();
    assert_eq!(g.player(P0).library.len(), l0 - 20, "P1 attacks P0: {:?}", g.log);
    assert_eq!(g.player(P2).library.len(), l2);
}

#[test]
fn hunger_exiles_stolen_permanent_to_its_owners_exile() {
    // Lyra owned by P0, controlled by P1: Hunger cast by P0 exiles it from P1's board, card to P0's exile
    let mut g = duel();
    clear_board(&mut g);
    let lyra = perm(&mut g, P0, "Lyra Dawnbringer");
    assert!(control::gain_control(&mut g, P1, lyra, Duration::Permanent));
    let ring = perm(&mut g, P1, "Sol Ring");
    let _ = ring;
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(!on(&g, lyra), "{:?}", g.log);
    assert!(exile_names(&g, P0).contains(&"Lyra Dawnbringer".to_string()), "owner's exile: {:?}", g.log);
}

#[test]
fn hunger_exiling_a_seer_makes_its_controllers_opponent_draw() {
    let mut g = duel();
    clear_board(&mut g);
    perm(&mut g, P1, TKS);
    perm(&mut g, P1, "Sol Ring");
    let c = hand(&mut g, P0, &[HUNGER])[0];
    let n0 = g.player(P0).hand.len() - 1;
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).hand.len(), n0 + 1, "P1's Seer left: P0 draws: {:?}", g.log);
}

#[test]
fn seer_hushbringer_stops_the_enters_trigger() {
    // Hushbringer: creatures entering don't cause abilities to trigger (any player's)
    let mut g = duel();
    perm(&mut g, P1, "Hushbringer");
    set_hand(&mut g, P1, &["Sol Ring"]);
    perm(&mut g, P0, TKS);
    assert!(g.player(P1).exile.is_empty(), "{:?}", g.log);
}

#[test]
fn seer_with_abilities_off_has_no_leaves_trigger() {
    let mut g = duel();
    let t = perm(&mut g, P0, TKS);
    g.perm_mut(t).neutered = true;
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), t, "exile", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n, "no leaves trigger when its abilities are off: {:?}", g.log);
}

#[test]
fn reshaper_with_abilities_off_has_no_dies_trigger() {
    let mut g = duel();
    let m = perm(&mut g, P0, RESHAPER);
    g.perm_mut(m).neutered = true;
    set_top(&mut g, P0, &["Sol Ring"]);
    let len = g.player(P0).library.len();
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    assert_eq!(g.player(P0).library.len(), len, "{:?}", g.log);
}

#[test]
fn seer_token_copy_has_both_triggers() {
    let mut g = duel();
    set_hand(&mut g, P1, &["Sol Ring", "Mind Stone"]);
    let t = perm(&mut g, P0, TKS);
    assert_eq!(g.player(P1).exile.len(), 1);
    let tok = zones::token_copy_of(&mut g, P0, t, &[]).unwrap()[0];
    assert_eq!(g.player(P1).exile.len(), 2, "the token copy's enters trigger exiled another card: {:?}", g.log);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), tok, "bounce", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n + 1, "the token's leaves trigger draws: {:?}", g.log);
}

#[test]
fn seer_one_nonland_card_still_exiled_when_hand_is_mostly_lands() {
    let mut g = duel();
    set_hand(&mut g, P1, &["Island", "Swamp", "Mind Stone", "Forest"]);
    perm(&mut g, P0, TKS);
    assert_eq!(exile_names(&g, P1), vec!["Mind Stone"]);
    assert_eq!(g.player(P1).hand.len(), 3);
}

#[test]
fn hunger_exiled_seer_of_the_caster_draws_for_an_opponent_not_the_caster() {
    // P0 targets its own Seer: P0's leaves trigger makes an OPPONENT draw
    let mut g = duel();
    clear_board(&mut g);
    perm(&mut g, P0, TKS);
    perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P0, &[HUNGER])[0];
    let n0 = g.player(P0).hand.len() - 1;
    let n1 = g.player(P1).hand.len();
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).hand.len(), n0, "{:?}", g.log);
    assert_eq!(g.player(P1).hand.len(), n1 + 1, "{:?}", g.log);
}

#[test]
fn sower_commander_land_card_taken_is_still_its_owners() {
    // a land the opponent owns goes to the OWNER's graveyard when destroyed, under any controller (tested for the AI path)
    let mut g = duel();
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    cast_from_hand(&mut g, P0, SOWER);
    let f = g.player(P0).lands.iter().copied().find(|&l| card_name(&g, l) == Some("Forest")).unwrap();
    removal::apply_removal(&mut g, Some(P1), f, "destroy", None).unwrap();
    assert!(g.player(P1).gy.iter().any(|&c| &*g.db.get(c).name == "Forest"), "{:?}", g.log);
}

#[test]
fn sower_taken_land_dies_to_owners_graveyard_under_rest_in_peace_exile() {
    // with Rest in Peace out, the stolen land goes to the owner's exile
    let mut g = duel();
    perm(&mut g, P1, "Rest in Peace");
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    cast_from_hand(&mut g, P0, SOWER);
    let f = g.player(P0).lands.iter().copied().find(|&l| card_name(&g, l) == Some("Forest")).unwrap();
    removal::apply_removal(&mut g, Some(P1), f, "destroy", None).unwrap();
    assert!(g.player(P1).exile.iter().any(|&c| &*g.db.get(c).name == "Forest"), "{:?}", g.log);
    assert!(g.player(P0).exile.is_empty() && g.player(P0).gy.iter().all(|&c| &*g.db.get(c).name != "Forest"));
}

#[test]
fn reshaper_land_on_top_ai_puts_it_and_not_into_hand() {
    let mut g = duel();
    let m = perm(&mut g, P0, RESHAPER);
    set_top(&mut g, P0, &["Forest"]);
    let lands = g.player(P0).lands.len();
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    assert_eq!(g.player(P0).lands.len(), lands + 1, "{:?}", g.log);
}

#[test]
fn seer_leaves_cannot_target_a_hexproof_opponent() {
    // Shalai gives its controller hexproof: the only opponent cannot be the target, so no one draws
    let mut g = duel();
    perm(&mut g, P1, "Shalai, Voice of Plenty");
    let t = perm(&mut g, P0, TKS);
    let n = g.player(P1).hand.len();
    removal::apply_removal(&mut g, Some(P1), t, "bounce", None).unwrap();
    assert_eq!(g.player(P1).hand.len(), n, "{:?}", g.log);
}

#[test]
fn seer_enters_cannot_target_a_hexproof_opponent() {
    let mut g = duel();
    perm(&mut g, P1, "Shalai, Voice of Plenty");
    set_hand(&mut g, P1, &["Sol Ring"]);
    perm(&mut g, P0, TKS);
    assert!(g.player(P1).exile.is_empty(), "{:?}", g.log);
}

#[test]
fn hunger_does_not_target_a_hexproof_creature() {
    let mut g = duel();
    clear_board(&mut g);
    let cary = perm(&mut g, P1, "Sylvan Caryatid");
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P1, "Sol Ring");
    cast_from_hand(&mut g, P0, HUNGER);
    assert!(on(&g, cary), "hexproof: not a legal target: {:?}", g.log);
    assert!(!on(&g, lyra) && !on(&g, ring), "{:?}", g.log);
}
