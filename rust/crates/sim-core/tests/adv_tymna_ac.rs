//! Independent adversarial tests for U1/U4 and F1/F2. Ignored tests retain confirmed findings.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain, search};
use sim_core::engine::{cast, combat, life, mana, stack, tutors, zones};
use sim_core::flow::Stop;
use sim_core::hooks::{Action, Opt};
use sim_core::impls::{combos, doomsday, library_out as out, tymna_lines};
use sim_core::state::{Ctx, StackItem, StackKind, Step};
use std::sync::{Arc, Mutex};

const FB: &str = "Fblthp, Impossibly Lost";
const DOOM: &str = "Doctor Doom, Unrivaled";
const DD: &str = "Doomsday";
const NECRO: &str = "Necropotence";
const CONSULT: &str = "Demonic Consultation";
const GIFTS: &str = "Gifts Ungiven";

fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios", "sheoldred", "gix"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn labels(g: &mut Game) -> Vec<String> {
    brain::main_options(g, P0, false).unwrap().into_iter().map(|o| o.label).collect()
}

fn go(g: &mut Game, prefix: &str) {
    let opts = brain::main_options(g, P0, false).unwrap();
    let opt = opts.iter().find(|o| o.label.starts_with(prefix)).unwrap_or_else(|| {
        panic!("missing {prefix}: {:?}; {:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>(), g.log)
    });
    assert!(act::perform(g, P0, opt.act.as_ref().unwrap()).unwrap(), "{:?}", g.log);
}

fn won(g: &Game, name: &str) {
    assert_eq!(g.winner, Some(P0), "{:?}", g.log);
    assert_eq!(g.wintype, Some(name));
}

fn fblthp_game() -> (Game, PermId, PermId) {
    let mut g = tbl();
    let f = perm(&mut g, P0, FB);
    g.perm_mut(f).sick = true;
    let a = token(&mut g, P0, 2);
    (g, f, a)
}

fn vault_game() -> Game {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    g
}

fn answer(g: &mut Game, spell: &'static str, when: &'static str, target: &'static str, mana: &[(char, u32)]) {
    hand(g, P1, &[spell]);
    pool(g, P1, mana);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut done = done.lock().unwrap();
            if !*done && r.prompt.contains(when) {
                *done = true;
                return Answer::Action(json!({"do":"cast", "card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        Answer::Pick(r.choices.iter().position(|s| s.contains(target)).unwrap_or(0))
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
}

#[test]
#[ignore = "finding 1: combat batch invents later triggers after the source leaves or loses abilities"]
fn double_strike_cannot_retrigger_a_source_shuffled_in_first_strike() {
    let (mut g, f, a) = fblthp_game();
    zones::leave(&mut g, a).unwrap();
    perm(&mut g, P0, "Fencing Ace");
    g.player_mut(P0).library.truncate(20);
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.perm(f).on_bf);
    assert_eq!(g.player(P0).hand.len(), 2, "only the first-strike trigger exists: {:?}", g.log);
}

#[test]
#[ignore = "finding 1: combat batch invents later triggers after the source leaves or loses abilities"]
fn lethal_first_strike_does_not_invent_a_regular_damage_trigger() {
    let (mut g, _, a) = fblthp_game();
    zones::leave(&mut g, a).unwrap();
    let ace = perm(&mut g, P0, "Fencing Ace");
    g.player_mut(P1).life = 1;
    g.player_mut(P0).library.truncate(20);
    // The person explicitly sends the only attacker at P1; P2 remains in the game.
    seat(&mut g, P0, vec![picks(&[0]), pick(0)]);
    assert!(combat::double_strike(&g, ace));
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.player(P1).alive && g.player(P2).alive, "{:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), 2, "P1 left after first strike: {:?}", g.log);
}

#[test]
#[ignore = "finding 3: a phased source is incorrectly shuffled into the library"]
fn fblthp_phased_in_response_stays_on_battlefield() {
    let (mut g, f, a) = fblthp_game();
    hand(&mut g, P0, &["Teferi's Protection", CONSULT]);
    pool(&mut g, P0, &[('W', 3)]);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains("Fblthp") {
                *d = true;
                return Answer::Action(json!({"do":"cast", "card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.contains("Fblthp")), "{:?}", h.asked());
    assert!(g.player(P0).life_locked, "the protection resolved: {:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), 3, "draw two despite the phased source");
    assert!(g.perm(f).on_bf && g.perm(f).phased, "phased objects are treated as nonexistent: {:?}", g.log);
}

#[test]
fn pending_marker_is_restored_after_cancelled_trigger() {
    let (mut g, _, a) = fblthp_game();
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Cancel));
    h.set_autopass("all");
    g.humans.add(P1, h);
    assert_eq!(out::fblthp_damage(&mut g, P0, &[a]), Err(Stop::Cancelled));
    assert_eq!(g.player(P0).lib_win_pending, 0);
}

#[test]
fn pending_and_exile_intent_are_restored_after_cancelled_emptier() {
    let (mut g, _, a) = fblthp_game();
    hand(&mut g, P0, &[CONSULT]);
    pool(&mut g, P0, &[('B', 1)]);
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Cancel));
    h.set_autopass("all");
    g.humans.add(P1, h);
    assert_eq!(out::fblthp_damage(&mut g, P0, &[a]), Err(Stop::Cancelled));
    assert_eq!(g.player(P0).lib_win_pending, 0);
    assert!(g.exile_intent.is_none());
}

#[test]
fn narset_empty_library_wins_even_when_both_draws_are_forbidden() {
    let (mut g, _, a) = fblthp_game();
    perm(&mut g, P1, "Narset, Parter of Veils");
    g.player_mut(P0).library.clear();
    let stamp = g.turn_stamp();
    g.player_mut(P0).draw_st = Some(stamp);
    g.player_mut(P0).draw_n = 1;
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    won(&g, "Fblthp");
    assert_eq!(g.player(P0).lib_win_pending, 0);
}

#[test]
fn narset_one_card_remaining_does_not_win_if_no_draw_is_allowed() {
    let (mut g, f, a) = fblthp_game();
    perm(&mut g, P1, "Narset, Parter of Veils");
    g.player_mut(P0).library.truncate(1);
    let stamp = g.turn_stamp();
    g.player_mut(P0).draw_st = Some(stamp);
    g.player_mut(P0).draw_n = 1;
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    assert!(!g.over && !g.perm(f).on_bf);
    assert_eq!(g.player(P0).library.len(), 2);
}

#[test]
#[ignore = "finding 1: combat batch invents later triggers after the source leaves or loses abilities"]
fn countered_first_strike_trigger_does_not_retrigger_a_neutered_source() {
    let (mut g, f, a) = fblthp_game();
    zones::leave(&mut g, a).unwrap();
    perm(&mut g, P0, "Fencing Ace");
    g.player_mut(P0).library.truncate(20);
    answer(&mut g, "Tishana's Tidebinder", "Fblthp", "Fblthp", &[('U', 3)]);
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(f).neutered, "{:?}", g.log);
    assert!(g.player(P0).hand.is_empty(), "no ability for regular damage: {:?}", g.log);
    assert!(g.perm(f).on_bf);
    assert_eq!(g.player(P0).lib_win_pending, 0);
}

#[test]
#[ignore = "finding 5: armed mana reservation remains active on an opponents turn"]
fn armed_reservation_does_not_survive_into_an_opponents_turn() {
    let (mut g, _, _) = fblthp_game();
    hand(&mut g, P0, &[CONSULT]);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(out::arm_fblthp(&mut g, P0).unwrap());
    g.active = Some(P1);
    g.step = Step::End;
    assert!(!out::fblthp_armed_now(&g, P0), "an armed attack is only relevant during its controller's turn");
}

#[test]
fn armed_reservation_does_not_survive_the_next_own_turn() {
    let (mut g, _, _) = fblthp_game();
    hand(&mut g, P0, &[CONSULT]);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(out::arm_fblthp(&mut g, P0).unwrap());
    g.player_mut(P0).turns += 1;
    assert!(!out::fblthp_armed_now(&g, P0));
}

#[test]
#[ignore = "finding 5: armed mana reservation remains active on an opponents turn"]
fn opponent_turn_reservation_does_not_drop_a_tutor() {
    let (mut g, _, _) = fblthp_game();
    hand(&mut g, P0, &[CONSULT, "Vampiric Tutor"]);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(out::arm_fblthp(&mut g, P0).unwrap());
    g.active = Some(P1);
    g.step = Step::End;
    let c = card(&g, "Vampiric Tutor");
    let mut opts = vec![Opt {
        utility: 1.0,
        label: "use the black mana now".into(),
        act: Some(Action::Cast { card: c, zone: None }),
    }];
    tymna_lines::filter_opts(&mut g, P0, &mut opts).unwrap();
    assert_eq!(opts.len(), 1, "the attack reservation expired when the turn ended");
}

#[test]
fn doom_haste_removed_reinstates_summoning_sickness() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DOOM);
    g.perm_mut(d).sick = true;
    let e = perm(&mut g, P0, "Lightning Greaves");
    g.perm_mut(e).attached = Some(d);
    assert_eq!(out::doom_ready(&g, P0), Some(d));
    zones::leave(&mut g, e).unwrap();
    assert_eq!(out::doom_ready(&g, P0), None);
    assert!(!out::doom_activate(&mut g, P0).unwrap());
}

#[test]
fn opponents_abolisher_only_locks_doom_on_that_opponents_turn() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DOOM);
    perm(&mut g, P1, "Grand Abolisher");
    assert_eq!(out::doom_ready(&g, P0), Some(d));
    g.active = Some(P1);
    assert_eq!(out::doom_ready(&g, P0), None);
    g.active = Some(P2);
    assert_eq!(out::doom_ready(&g, P0), Some(d));
}

#[test]
fn doom_two_cards_at_one_life_loses_instead_of_winning() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    g.player_mut(P0).library.truncate(2);
    g.player_mut(P0).life = 1;
    out::doom_activate(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).library.len(), 1);
    assert_ne!(g.winner, Some(P0));
    life::check_state(&mut g).unwrap();
    assert!(!g.player(P0).alive);
}

#[test]
fn doom_options_keep_the_draw_floor_and_next_alive_seat() {
    for n in [0, 1, 2, 3] {
        for active in [P1, P2] {
            let mut g = tbl();
            let d = perm(&mut g, P0, DOOM);
            g.active = Some(active);
            g.step = Step::End;
            g.player_mut(P0).library.truncate(n);
            let imp = *g.registry.get(card(&g, DOOM)).unwrap();
            let opts = imp.options.unwrap()(&mut g, d, P0, None).unwrap();
            assert_eq!(!opts.is_empty(), n <= 1 || (n >= 3 && active == P2), "library {n}, active {active:?}");
            if n == 3 && active == P2 {
                g.player_mut(P0).life = 1;
                assert!(imp.options.unwrap()(&mut g, d, P0, None).unwrap().is_empty());
            }
        }
    }
}

#[test]
fn vault_necro_removed_in_response_leaves_a_four_card_recovery_pile() {
    let mut g = vault_game();
    answer(&mut g, "Nature's Claim", DD, NECRO, &[('G', 1)]);
    go(&mut g, "Doomsday (Vault, Doctor Doom");
    assert!(!has_perm(&g, P0, NECRO), "{:?}", g.log);
    assert_eq!(g.player(P0).library.len(), 4, "Doom draws once after the failed vault: {:?}", g.log);
    assert!(g.player(P0).necro_wait.is_empty());
    assert!(g.player(P0).alive && !g.over && g.player(P0).hand.contains(&card(&g, FB)));
}

#[test]
fn countered_fblthp_after_doomsday_still_vaults_the_backup_safely() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    token(&mut g, P0, 2);
    hand(&mut g, P0, &[DD, FB]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 2, false);
    answer(&mut g, "Counterspell", FB, FB, &[('U', 2)]);
    go(&mut g, "Doomsday (Vault, Fblthp");
    assert!(!has_perm(&g, P0, FB), "Fblthp was countered: {:?}", g.log);
    assert_eq!(g.player(P0).necro_wait.len(), 5, "vault the backup: {:?}", g.log);
    assert!(g.player(P0).library.is_empty() && g.player(P0).alive && !g.over);
    assert!(g.player(P0).fblthp_armed.is_none());
    assert!(g.player(P0).necro_wait.iter().any(|x| x.0 == card(&g, DOOM)));
}

#[test]
fn vault_life_arithmetic_and_short_piles() {
    for (life, k) in [(2, 1), (3, 1), (4, 1), (5, 1), (7, 2), (11, 4), (12, 5), (13, 5)] {
        let mut g = vault_game();
        g.player_mut(P0).life = life;
        g.player_mut(P0).library.truncate(k);
        g.player_mut(P0).gy.clear();
        let offered = labels(&mut g).iter().any(|s| s.starts_with("Doomsday (Vault, Doctor Doom"));
        // With a tiny library the cheaper Necropotence line is ready; exercise the forced resolution separately.
        assert!(!offered, "a cheaper line exists: life {life}, k {k}");
        let c = card(&g, DD);
        assert!(cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
        assert_eq!(g.player(P0).life, life / 2);
        assert_eq!(g.player(P0).library.len(), k);
        assert!(g.player(P0).dd_novel.is_none());
    }
}

#[test]
#[ignore = "finding 6: Doomsday keeps fewer than five cards when basic land names repeat"]
fn novel_pile_does_not_exile_duplicate_basics_to_keep_fewer_than_five() {
    let mut g = tbl();
    let island = card(&g, "Island");
    let swamp = card(&g, "Swamp");
    g.player_mut(P0).library = vec![island, island, island, swamp, swamp, swamp];
    g.player_mut(P0).gy.clear();
    hand(&mut g, P0, &[DD]);
    let c = card(&g, DD);
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).library.len(), 5, "Doomsday requires five cards, not five names: {:?}", g.log);
}

#[test]
fn doomsday_plan_marker_is_cleared_when_a_person_cancels_the_counter_window() {
    let mut g = vault_game();
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Cancel));
    h.set_autopass("all");
    g.humans.add(P1, h);
    let c = card(&g, DD);
    assert_eq!(doomsday::go_doomsday(&mut g, P0, c.0 as i64), Err(Stop::Cancelled));
    assert!(g.player(P0).dd_novel.is_none());
}

#[test]
fn countered_doomsday_does_not_leave_a_plan_or_exile_cards() {
    let mut g = vault_game();
    let before = g.player(P0).library.clone();
    answer(&mut g, "Counterspell", DD, DD, &[('U', 2)]);
    go(&mut g, "Doomsday (Vault, Doctor Doom");
    assert_eq!(g.player(P0).library, before);
    assert_eq!(g.player(P0).life, 40);
    assert!(g.player(P0).dd_novel.is_none());
    assert!(g.player(P0).necro_wait.is_empty());
}

#[test]
fn gifts_intent_does_not_apply_to_a_different_player() {
    let mut g = tbl();
    g.gifts_intent = Some((P0, card(&g, GIFTS)));
    let n = g.player(P1).library.len();
    tutors::pile_tutor(&mut g, P1, 4, 2).unwrap();
    assert_eq!(g.player(P1).library.len(), n - 4);
}

#[test]
fn gifts_intent_does_not_change_intuition() {
    let mut g = tbl();
    g.gifts_intent = Some((P0, card(&g, GIFTS)));
    let n = g.player(P0).library.len();
    tutors::pile_tutor(&mut g, P0, 3, 1).unwrap();
    assert_eq!(g.player(P0).library.len(), n - 3);
}

#[test]
fn silence_static_lock_gate_and_phased_sources() {
    for key in ["tymna_thrasios", "thrasios", "karn_gilded", "gix"] {
        for name in ["Grand Abolisher", "Teferi, Time Raveler"] {
            let mut g = table(&[key, "sheoldred"]);
            g.active = Some(P0);
            g.step = Step::Main1;
            let m = perm(&mut g, P0, name);
            assert_eq!(doomsday::silence_up(&g, P0), key == "tymna_thrasios", "{key}: {name}");
            g.perm_mut(m).phased = true;
            assert!(!doomsday::silence_up(&g, P0));
            g.perm_mut(m).phased = false;
            g.perm_mut(m).neutered = true;
            assert!(!doomsday::silence_up(&g, P0));
        }
    }
}

#[test]
fn opponent_abolisher_does_not_lock_its_controllers_own_spells() {
    let mut g = vault_game();
    perm(&mut g, P1, "Grand Abolisher");
    assert!(!doomsday::silence_up(&g, P0));
    let c = card(&g, DD);
    assert!(cast::castable(&g, P0, c, "hand"));
    g.active = Some(P1);
    assert!(!doomsday::silence_up(&g, P0));
}

#[test]
fn no_novel_doomsday_under_opposition_agent_or_spell_limit() {
    for name in ["Opposition Agent", "Rule of Law"] {
        let mut g = vault_game();
        perm(&mut g, P1, name);
        let c = card(&g, DD);
        assert!(doomsday::novel_plan(&g, P0, c).is_err());
        assert!(!labels(&mut g).iter().any(|s| s.starts_with("Doomsday (")));
    }
}

#[test]
fn reservation_dry_run_keeps_real_mana_rng_and_hand_unchanged() {
    let mut g = tbl();
    hand(&mut g, P0, &[CONSULT, "Dark Ritual"]);
    lands(&mut g, P0, "Swamp", 1, false);
    let c = card(&g, "Dark Ritual");
    let before = g.clone();
    let opts = vec![Opt { utility: 1.0, label: "Dark Ritual".into(), act: Some(Action::Cast { card: c, zone: None }) }];
    let kept = out::keep_payable(&mut g, P0, (0, "B".into()), opts);
    assert_eq!(kept.len(), 1);
    assert_eq!(g.player(P0).hand, before.player(P0).hand);
    assert_eq!(g.player(P0).pool.text(), before.player(P0).pool.text());
    assert!(g.player(P0).lands.iter().all(|&m| !g.perm(m).tapped));
    let mut rng = before.rng.clone();
    assert_eq!(g.rng.next_u64(), rng.next_u64());
    assert!(mana::can_pay(&g, P0, 0, "B", false));
}

#[test]
fn gix_necropotence_remains_a_quiet_combo_piece() {
    let mut g = table(&["gix", "sheoldred"]);
    let c = card(&g, NECRO);
    let before = combos::missing_pieces(&g, P0);
    hand(&mut g, P0, &[NECRO]);
    assert!(!combos::is_piece_name(&g.db.get(c).name));
    assert_eq!(combos::missing_pieces(&g, P0), before);
}

#[test]
#[ignore = "finding 1: combat batch invents later triggers after the source leaves or loses abilities"]
fn double_strike_does_not_create_a_false_library_out_win() {
    let (mut g, _, a) = fblthp_game();
    zones::leave(&mut g, a).unwrap();
    perm(&mut g, P0, "Fencing Ace");
    g.player_mut(P0).library.truncate(3);
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.over, "the first trigger draws two, then shuffles Fblthp into the two-card library: {:?}", g.log);
    assert_eq!(g.player(P0).library.len(), 2);
}

#[test]
#[ignore = "finding 2: combat batch loses the trigger of a source dying in the same damage step"]
fn source_dying_to_simultaneous_combat_damage_still_triggers() {
    let (mut g, f, a) = fblthp_game();
    g.perm_mut(f).sick = false;
    g.perm_mut(a).fly = true;
    token(&mut g, P1, 3);
    g.player_mut(P0).library.truncate(20);
    // Fblthp is blocked and dies; the flying token hits the same player in that damage step.
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(0)]);
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.perm(f).on_bf, "the blocker killed Fblthp: {:?}", g.log);
    assert_eq!(g.player(P1).life, 38, "the flying token connected");
    assert_eq!(g.player(P0).hand.len(), 2, "the ability triggered before state-based death: {:?}", g.log);
}

#[test]
#[ignore = "finding 8: the winning empty-library attack still requires an emptier"]
fn already_empty_library_needs_no_emptier_to_arm_a_winning_attack() {
    let (mut g, _, _) = fblthp_game();
    g.player_mut(P0).library.clear();
    assert!(out::fblthp_armable(&g, P0, false));
    assert!(out::fblthp_armable(&g, P0, true), "there is no library left to empty");
    assert!(labels(&mut g).iter().any(|s| s == "Fblthp line"));
}

#[test]
fn fblthp_left_and_returned_is_a_different_object() {
    let (mut g, f, a) = fblthp_game();
    hand(&mut g, P0, &["Ephemerate", CONSULT]);
    pool(&mut g, P0, &[('W', 1)]);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains("Fblthp") {
                *d = true;
                return Answer::Action(json!({"do":"cast", "card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        Answer::Pick(r.choices.iter().position(|s| s.contains(FB)).unwrap_or(0))
    }));
    g.humans.add(P0, h);
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    assert!(!g.perm(f).on_bf);
    let returned = perms_named(&g, P0, FB);
    assert_eq!(returned.len(), 1, "the new object must not be shuffled: {:?}", g.log);
    assert_ne!(returned[0], f);
    assert_eq!(g.player(P0).hand.len(), 3);
}

#[test]
#[ignore = "finding 7: inherited Gifts intent suppresses an unrelated later search"]
fn gifts_intent_expires_after_settling_an_inherited_stack() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DOOM);
    let gf = card(&g, GIFTS);
    hand(&mut g, P0, &[GIFTS]);
    g.gifts_intent = Some((P0, gf));
    // A real Gifts spell paused in its counter window, as a look-ahead copy can inherit it.
    let item = StackItem {
        id: 991,
        kind: StackKind::Spell,
        controller: P0,
        card: Some(gf),
        ctx: Ctx::default(),
        name: GIFTS.into(),
        zone: "hand",
        imp: 3.0,
        aff: vec![],
        passed: vec![],
        countered: false,
        countered_by: None,
        generic: false,
    };
    g.player_mut(P0).hand.clear();
    g.stack.push(item);
    let mut copy = search::clone(&mut g);
    copy.in_search = true;
    stack::settle_stack(&mut copy).unwrap();
    assert!(copy.stack.is_empty());
    let stale = copy.gifts_intent;
    zones::leave(&mut copy, d).unwrap();
    let n = copy.player(P0).library.len();
    tutors::pile_tutor(&mut copy, P0, 4, 2).unwrap();
    assert_eq!(
        copy.player(P0).library.len(),
        n - 4,
        "a later Gifts is unrelated to the completed line; intent {stale:?}"
    );
    assert!(copy.gifts_intent.is_none(), "the restoring Rust frame is absent from a search copy");
}

#[test]
fn a_vault_countered_twice_leaves_no_stale_plan() {
    let mut g = vault_game();
    answer(&mut g, "Counterspell", DD, DD, &[('U', 2)]);
    go(&mut g, "Doomsday (Vault, Doctor Doom");
    assert!(g.player(P0).dd_novel.is_none());
    // Recover the same physical card for a later cast, with a fresh counter window.
    let c = card(&g, DD);
    g.player_mut(P0).gy.retain(|&x| x != c);
    g.player_mut(P0).hand.push(c);
    for m in g.player(P0).lands.clone() {
        g.perm_mut(m).tapped = false;
    }
    answer(&mut g, "Counterspell", DD, DD, &[('U', 2)]);
    go(&mut g, "Doomsday (Vault, Doctor Doom");
    assert!(g.player(P0).dd_novel.is_none());
    assert_eq!(g.player(P0).life, 40);
    assert!(g.player(P0).necro_wait.is_empty());
}

#[test]
fn teferi_flash_grant_does_not_offer_the_unimplemented_end_step_vault() {
    let mut g = vault_game();
    g.active = Some(P2);
    g.step = Step::End;
    g.player_mut(P0).sorc_flash = Some(g.player(P0).turns);
    let c = card(&g, DD);
    assert!(cast::castable(&g, P0, c, "hand"));
    assert!(doomsday::doomsday_options(&mut g, c, P0, None).unwrap().is_empty());
}

#[test]
fn karn_exile_importance_and_resolution_preserve_both_replacements() {
    for outlet in ["Laboratory Maniac", "Jace, Wielder of Mysteries"] {
        for spell in [CONSULT, "Tainted Pact"] {
            let mut g = table(&["karn_gilded", "sheoldred"]);
            g.active = Some(P0);
            g.step = Step::Main1;
            g.player_mut(P0).hand.clear();
            g.player_mut(P1).hand.clear();
            perm(&mut g, P0, outlet);
            let c = hand(&mut g, P0, &[spell])[0];
            let imp = *g.registry.get(c).unwrap();
            assert_eq!(imp.spell_imp.unwrap()(&g, P0, c), 9.0);
            g.exile_intent = Some((P0, c));
            assert!(cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
            g.exile_intent = None;
            assert!(g.player(P0).library.is_empty(), "{outlet}, {spell}");
            zones::draw(&mut g, P0, 1, false).unwrap();
            assert_eq!(g.winner, Some(P0));
        }
    }
}

#[test]
fn oracle_decline_reason_and_rng_are_stable_with_either_emptier() {
    for spell in [CONSULT, "Tainted Pact"] {
        let mut g = table(&["thrasios", "sheoldred"]);
        g.active = Some(P0);
        g.step = Step::Main1;
        g.player_mut(P0).hand.clear();
        hand(&mut g, P0, &[DD, spell]);
        let mut rng = g.rng.clone();
        let c = card(&g, DD);
        for _ in 0..2 {
            assert!(matches!(
                doomsday::plan_cast_why(&g, P0, c, doomsday::Scn::Main),
                Err("Demonic Consultation or Tainted Pact in hand")
            ));
            assert!(doomsday::doomsday_options(&mut g, c, P0, Some(false)).unwrap().is_empty());
        }
        assert_eq!(g.rng.next_u64(), rng.next_u64());
        assert!(g.player(P0).stats.keys().all(|s| !s.contains("novel")));
    }
}

#[test]
#[ignore = "finding 4: a copy shuffles its copied identity instead of its physical card"]
fn copied_fblthp_shuffles_its_physical_card_not_the_copied_card() {
    let mut g = tbl();
    let original = perm(&mut g, P0, FB);
    let copied = perm(&mut g, P0, "Spark Double");
    let spark = card(&g, "Spark Double");
    assert_eq!(&*g.perm(copied).name, FB);
    assert_eq!(g.perm(copied).phys, Some(spark));
    zones::exile_perm(&mut g, original).unwrap();
    let a = token(&mut g, P0, 2);
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    assert!(!g.perm(copied).on_bf);
    assert!(g.player(P0).library.contains(&spark), "the actual copy card must be shuffled: {:?}", g.log);
    assert!(!g.player(P0).library.contains(&card(&g, FB)), "the original remains in exile");
}

#[test]
fn vault_life_floor_including_odd_totals_and_zero_life_win() {
    for life in 1..=15 {
        let mut g = vault_game();
        g.player_mut(P0).life = life;
        let offered = labels(&mut g).iter().any(|s| s.starts_with("Doomsday (Vault, Doctor Doom"));
        assert_eq!(offered, life >= 12, "life {life}");
        if offered {
            go(&mut g, "Doomsday (Vault, Doctor Doom");
            won(&g, "Doctor Doom");
            assert_eq!(g.player(P0).life, life / 2 - 6);
        }
    }
}

#[test]
fn gifts_line_at_two_or_three_life_wins_before_zero_life_state_check() {
    for life in [2, 3] {
        let mut g = tbl();
        perm(&mut g, P0, DOOM);
        hand(&mut g, P0, &[DD, GIFTS]);
        lands(&mut g, P0, "Swamp", 3, false);
        lands(&mut g, P0, "Island", 4, false);
        g.player_mut(P0).life = life;
        go(&mut g, "Doomsday (Gifts, Doctor Doom");
        won(&g, "Doctor Doom");
        assert_eq!(g.player(P0).life, 0);
    }
}

#[test]
#[ignore = "finding 9: the Gifts plan ignores its controllers Rule of Law"]
fn own_rule_of_law_stops_the_two_spell_gifts_plan() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    perm(&mut g, P0, "Rule of Law");
    hand(&mut g, P0, &[DD, GIFTS]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 4, false);
    let c = card(&g, DD);
    let plan = doomsday::novel_plan(&g, P0, c);
    assert!(plan.is_err(), "Gifts would be an illegal second spell: {plan:?}");
    assert!(!labels(&mut g).iter().any(|s| s.starts_with("Doomsday (Gifts")));
}

#[test]
fn f2_does_not_add_own_spell_windows_for_other_decks_or_other_spells() {
    for key in ["tymna_thrasios", "thrasios", "gix", "sheoldred"] {
        for spell in ["Teferi's Protection", "Dark Ritual"] {
            if key == "tymna_thrasios" && spell == "Teferi's Protection" {
                continue; // the intended positive window is covered by practice_tymna_cast
            }
            let mut g = table(&[key, "sheoldred"]);
            g.active = Some(P0);
            g.step = Step::Main1;
            g.player_mut(P0).hand.clear();
            g.player_mut(P1).hand.clear();
            perm(&mut g, P0, "Near-Death Experience");
            perm(&mut g, P0, NECRO);
            let c = hand(&mut g, P0, &[spell])[0];
            let h = Arc::new(ScriptHuman::from_fn(|r| {
                if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
            }));
            g.humans.add(P0, h.clone());
            cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
            assert!(!h.asked().iter().any(|r| r.kind == "priority" && r.prompt.contains("You cast")), "{key}: {spell}");
        }
    }
}

#[test]
#[ignore = "finding 10: a resolved Doomsday permanently suppresses later novel options"]
fn an_earlier_resolved_doomsday_does_not_disable_future_novel_options() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    hand(&mut g, P0, &[DD, GIFTS]);
    lands(&mut g, P0, "Swamp", 6, false);
    lands(&mut g, P0, "Island", 4, false);
    let c = card(&g, DD);
    assert!(mana::pay_spell(&mut g, P0, c, 0, "BBB", false).unwrap());
    assert!(cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
    assert_eq!(g.player(P0).library.len(), 5);
    assert!(doomsday::active(&g, P0));
    // A later recovered Doomsday, with Gifts still held: the board has another complete winning line.
    g.player_mut(P0).gy.retain(|&x| x != c);
    g.player_mut(P0).hand.push(c);
    assert_eq!(doomsday::novel_plan(&g, P0, c), Ok(doomsday::NovelKind::Gifts));
    assert!(
        !doomsday::doomsday_options(&mut g, c, P0, Some(false)).unwrap().is_empty(),
        "a lifetime doomsday statistic must not disable a new novel line"
    );
}
