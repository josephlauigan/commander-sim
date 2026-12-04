//! Independent adversarial checks for U2/U3, against the Oracle catalog and approved engine design.
//! Ignored tests retain reproducible findings; no U1 stub behavior is asserted.

mod play_common;
use play_common::*;
use sim_core::ai::{act, brain, decks};
use sim_core::engine::{combat, stack, turn, values, zones};
use sim_core::hooks::{Action, Call, Event, Opt};
use sim_core::impls::{near_death as nde, triskaidekaphile as trisk};
use sim_core::state::{Ctx, DataKey, Step, Val};
use std::sync::Arc;
use std::sync::Mutex;

const NDE: &str = "Near-Death Experience";
const NECRO: &str = "Necropotence";
const TP: &str = "Teferi's Protection";
const TRISK: &str = "Triskaidekaphile";
const GREAVES: &str = "Lightning Greaves";

fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios", "sheoldred"]);
    g.log = Some(vec![]);
    g
}

fn islands(g: &mut Game, n: usize) {
    for _ in 0..n {
        hand(g, P0, &["Island"]);
    }
}

fn line() -> Game {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[TP]);
    lands(&mut g, P0, "Plains", 3, false);
    g.player_mut(P0).life = 15;
    g.step = Step::End;
    g
}

fn hook_opts(g: &mut Game, post: Option<bool>) -> Vec<Opt> {
    let s = brain::Situation::new(g, P0);
    brain::hook_options(g, P0, &s, post).unwrap()
}

fn upkeep(g: &mut Game) {
    turn::upkeep(g, P0).unwrap();
    stack::flush_triggers(g).unwrap();
}

fn passing(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h
}

#[test]
fn necro_rejects_nonpositive_overpayment_and_locked_costs_atomically() {
    for (life, n, locked) in [(10, 0, false), (10, -1, false), (10, 11, false), (0, 1, false), (10, 3, true)] {
        for each in [false, true] {
            let mut g = tbl();
            perm(&mut g, P0, NECRO);
            g.player_mut(P0).life = life;
            g.player_mut(P0).life_locked = locked;
            let before = g.players.clone();
            assert!(!nde::necro_activate(&mut g, P0, n, each).unwrap());
            assert_eq!(g.players, before, "life={life}, n={n}, each={each}, locked={locked}");
        }
    }
}

#[test]
fn necro_short_library_pays_full_cost_in_either_mode() {
    for each in [false, true] {
        for size in 0..=2 {
            let mut g = tbl();
            perm(&mut g, P0, NECRO);
            g.player_mut(P0).library.truncate(size);
            assert!(nde::necro_activate(&mut g, P0, 7, each).unwrap());
            assert_eq!(g.player(P0).life, 33);
            assert_eq!(g.player(P0).necro_wait.len(), size);
            assert!(g.player(P0).library.is_empty());
            assert!(!g.player(P0).decked);
        }
    }
}

#[test]
#[ignore = "finding 5: paying to zero exiles cards before the controller is eliminated"]
fn necro_payment_to_zero_eliminates_before_the_ability_exiles() {
    // Paying all remaining life is legal, but state-based actions eliminate its controller before resolution.
    let mut effects = vec![];
    for each in [false, true] {
        let mut g = tbl();
        perm(&mut g, P0, NECRO);
        g.player_mut(P0).life = 2;
        let size = g.player(P0).library.len();
        assert!(nde::necro_activate(&mut g, P0, 2, each).unwrap());
        assert!(!g.player(P0).alive);
        effects.push((each, size, g.player(P0).library.len(), g.player(P0).necro_wait.len()));
    }
    assert!(
        effects.iter().all(|&(_, before, after, waiting)| before == after && waiting == 0),
        "the ability cannot resolve after its controller loses: (each, before, after, waiting)={effects:?}"
    );
}

#[test]
fn necro_ready_turn_and_delivery_are_exact_in_each_window() {
    for (active, step, next) in [(P0, Step::Main1, false), (P0, Step::End, true), (P1, Step::Main1, true)] {
        for each in [false, true] {
            let mut g = tbl();
            perm(&mut g, P0, NECRO);
            g.active = Some(active);
            g.step = step;
            g.player_mut(P0).turns = 7;
            let top: Vec<_> = g.player(P0).library.iter().rev().take(3).copied().collect();
            nde::necro_activate(&mut g, P0, 3, each).unwrap();
            assert_eq!(g.player(P0).necro_wait, top.iter().map(|&c| (c, 7 + u32::from(next))).collect::<Vec<_>>());
            decks::necro_deliver(&mut g, P0).unwrap();
            assert_eq!(g.player(P0).hand.len(), if next { 0 } else { 3 });
            g.player_mut(P0).turns = 8;
            decks::necro_deliver(&mut g, P0).unwrap();
            assert_eq!(g.player(P0).hand, top);
            decks::necro_deliver(&mut g, P0).unwrap();
            assert_eq!(g.player(P0).hand.len(), 3, "delivery is once only");
        }
    }
}

#[test]
fn necro_ignores_inactive_copies_and_uses_a_live_second_copy() {
    for disabled in ["phased", "neutered", "removed"] {
        let mut g = tbl();
        let a = perm(&mut g, P0, NECRO);
        match disabled {
            "phased" => g.perm_mut(a).phased = true,
            "neutered" => g.perm_mut(a).neutered = true,
            _ => zones::leave(&mut g, a).unwrap(),
        }
        assert!(nde::necro_usable(&g, P0).is_none());
        let b = perm(&mut g, P0, NECRO); // nonlegendary copy-equivalent board
        assert_eq!(nde::necro_usable(&g, P0), Some(b));
        assert!(nde::necro_activate(&mut g, P0, 1, true).unwrap());
    }
}

#[test]
fn flute_blocks_necro_for_both_activation_modes() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    let f = perm(&mut g, P1, "Disruptor Flute");
    let c = card(&g, NECRO);
    g.flutes = vec![(f, c)];
    let before = g.players.clone();
    for each in [false, true] {
        assert!(!nde::necro_activate(&mut g, P0, 3, each).unwrap());
    }
    assert_eq!(g.players, before);
}

#[test]
#[ignore = "finding 2: Triskaidekaphile draws through Disruptor Flute"]
fn flute_blocks_trisk_draw() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    lands(&mut g, P0, "Island", 4, false);
    g.active = Some(P1);
    g.step = Step::End;
    assert!(hook_opts(&mut g, None).iter().any(|o| o.label.contains("{3}{U}")));
    let f = perm(&mut g, P1, "Disruptor Flute");
    let c = card(&g, TRISK);
    g.flutes = vec![(f, c)];
    g.active = Some(P1);
    g.step = Step::End;
    let opts = hook_opts(&mut g, None);
    let draw = opts.iter().find(|o| o.label.contains("{3}{U}"));
    if let Some(o) = draw {
        let before = g.player(P0).hand.len();
        let performed = act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap();
        assert!(!performed && g.player(P0).hand.len() == before, "Flute-named ability was offered and drew a card");
    }
}

#[test]
#[ignore = "finding 3: Greaves moves away from Doom while it still needs haste"]
fn greaves_stays_on_doom_that_needs_its_haste() {
    // Test only U3's reservation decision, never the U1 Doom outlet stub.
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    let doom = perm(&mut g, P0, "Doctor Doom, Unrivaled");
    g.perm_mut(doom).sick = true;
    let gv = perm(&mut g, P0, GREAVES);
    g.perm_mut(gv).attached = Some(doom);
    islands(&mut g, 9);
    g.step = Step::Main2;
    assert!(!combat::tap_sick(&g, doom), "Greaves currently grants haste");
    let opts = hook_opts(&mut g, Some(true));
    assert!(opts.iter().all(|o| !o.label.contains("move Lightning Greaves")), "{opts:?}");
}

#[test]
fn trisk_necro_tiny_library_preserves_one_and_never_decks() {
    for size in 0..=2 {
        for h in [0, 12, 13, 14] {
            let mut g = tbl();
            perm(&mut g, P0, TRISK);
            perm(&mut g, P0, NECRO);
            islands(&mut g, h);
            g.player_mut(P0).library.truncate(size);
            let expected = if size == 2 && h < 13 { 1 } else { 0 };
            assert_eq!(trisk::necro_target(&g, P0, 10), Some(expected));
            decks::necro_pay(&mut g, P0, Some(10)).unwrap();
            assert_eq!(g.player(P0).library.len(), size - expected as usize);
            assert_eq!(values::hand_proper(&g, P0).len(), h + expected as usize);
            assert!(!g.player(P0).decked);
        }
    }
}

#[test]
fn trisk_draw_needs_four_mana_including_blue() {
    for (white, blue, expected) in [(4, 0, false), (0, 3, false), (3, 1, true)] {
        let mut g = tbl();
        perm(&mut g, P0, TRISK);
        g.active = Some(P1);
        g.step = Step::End;
        lands(&mut g, P0, "Plains", white, false);
        lands(&mut g, P0, "Island", blue, false);
        let opts = hook_opts(&mut g, None);
        let draws: Vec<_> = opts.iter().filter(|o| o.label.contains("{3}{U}")).collect();
        assert_eq!(draws.len(), usize::from(expected), "white={white}, blue={blue}");
    }
}

#[test]
fn trisk_counts_real_hand_and_not_waiting_cards() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 12);
    let c = card(&g, "Island");
    g.player_mut(P0).necro_wait.push((c, 2));
    upkeep(&mut g);
    assert!(!g.over);
    // A phased permanent does not exile the controller's actual hand.
    islands(&mut g, 1);
    let n = perm(&mut g, P0, NECRO);
    g.perm_mut(n).phased = true;
    upkeep(&mut g);
    assert_eq!(g.winner, Some(P0));
    assert_eq!(g.wintype, Some(TRISK));
}

#[test]
fn no_max_hand_survives_one_copy_leaving_but_not_both() {
    let mut g = tbl();
    let a = perm(&mut g, P0, TRISK);
    let b = perm(&mut g, P0, TRISK);
    islands(&mut g, 15);
    zones::leave(&mut g, a).unwrap();
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(values::hand_proper(&g, P0).len(), 15);
    g.perm_mut(b).phased = true;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(values::hand_proper(&g, P0).len(), 7);
}

#[test]
fn nde_dry_run_has_no_effect_on_real_players_permanents_rng_log_or_people() {
    let mut g = line();
    perm(&mut g, P1, "Mana Crypt"); // consumes random numbers on the copy, if applicable
    let h = passing(&mut g, P1);
    let (players, perms, rng, log) = (g.players.clone(), g.perms.clone(), g.rng.clone(), g.log.clone());
    for _ in 0..3 {
        assert!(nde::nde_line_possible(&g, P0, false));
    }
    assert_eq!(g.players, players);
    assert_eq!(g.perms, perms);
    assert_eq!(g.rng, rng);
    assert_eq!(g.log, log);
    assert!(h.asked().is_empty());
    assert!(sim_core::human::is_human(&g, P1));
}

#[test]
fn nde_line_handles_empty_library_dead_player_no_opponents_and_skip_turns() {
    let mut g = line();
    g.player_mut(P0).library.clear();
    assert!(nde::nde_line_possible(&g, P0, false));
    g.player_mut(P1).alive = false;
    let _ = nde::nde_line_possible(&g, P0, false); // no panic with no live opponents
    for (dead, locked, skipped) in [(true, false, 0), (false, true, 0), (false, false, 1)] {
        let mut g = line();
        g.player_mut(P0).alive = !dead;
        g.player_mut(P0).life_locked = locked;
        g.player_mut(P0).skip_turns = skipped;
        assert!(!nde::nde_line_possible(&g, P0, false));
    }
}

#[test]
fn two_nde_copies_only_pay_once_and_phase_back_for_upkeep() {
    let mut g = line();
    perm(&mut g, P0, NDE);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 1);
    assert_eq!(g.player(P0).stats.get("nde_line"), Some(&1));
    assert!(g.player(P0).life_locked);
    turn::step_start(&mut g, P0).unwrap();
    assert_eq!(g.winner, Some(P0));
}

#[test]
fn first_win_triggers_beat_own_lethal_ring_on_both_batch_paths() {
    for card_name in [NDE, TRISK] {
        for can_answer in [false, true] {
            let mut g = tbl();
            let ring = perm(&mut g, P0, "The One Ring");
            g.perm_mut(ring).data.set(DataKey::Burden, Val::Int(3));
            perm(&mut g, P0, card_name);
            g.player_mut(P0).life = 1;
            if card_name == TRISK {
                islands(&mut g, 13);
            }
            if can_answer {
                passing(&mut g, P1);
            }
            assert_eq!(stack::abilities_answered(&g, None), can_answer);
            upkeep(&mut g);
            assert_eq!(g.winner, Some(P0), "{card_name}, can_answer={can_answer}: {:?}", g.log);
            assert_eq!(g.player(P0).life, 1);
        }
    }
}

#[test]
fn other_deck_necro_pay_matches_base_formula_and_card_order() {
    // Exact 116bacf9 formula, compared without building another checkout.
    for key in ["karn_gilded", "gix", "sheoldred"] {
        for (life, h, size, floor) in [(40, 0, 20, 10), (11, 6, 10, 10), (8, 0, 10, 10), (40, 9, 5, 10)] {
            let mut g = table(&[key, "sheoldred"]);
            g.player_mut(P0).life = life;
            islands(&mut g, h);
            g.player_mut(P0).library.truncate(size);
            let before = g.player(P0).clone();
            let n = 0.max((life - floor).min(8 - h as i32).min(size as i32));
            decks::necro_pay(&mut g, P0, Some(floor)).unwrap();
            let mut expected_hand = before.hand;
            let mut expected_library = before.library;
            for _ in 0..n {
                expected_hand.push(expected_library.pop().unwrap());
            }
            assert_eq!(g.player(P0).life, life - n, "deck={key}");
            assert_eq!(g.player(P0).hand, expected_hand, "deck={key}");
            assert_eq!(g.player(P0).library, expected_library, "deck={key}");
        }
    }
}

#[test]
fn protection_noop_wrapper_is_identical_on_other_decks() {
    for key in ["karn_gilded", "gix", "sheoldred"] {
        let mut a = table(&[key, "sheoldred"]);
        a.log = Some(vec![]);
        perm(&mut a, P0, "Sol Ring");
        hand(&mut a, P0, &[TP]);
        lands(&mut a, P0, "Plains", 3, false);
        let mut b = a.clone();
        assert_eq!(
            zones::cast_teferis_protection(&mut a, P0, 9.0),
            zones::cast_teferis_protection_then(&mut b, P0, 9.0, &mut |_| Ok(()))
        );
        assert_eq!(a.players, b.players);
        assert_eq!(a.perms, b.perms);
        assert_eq!(a.rng, b.rng);
        assert_eq!(a.log, b.log);
    }
}

#[test]
fn trisk_hold_trials_leave_real_hand_mana_rng_log_and_people_untouched() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    hand(&mut g, P0, &["Brainstorm", "Dark Ritual"]);
    islands(&mut g, 11);
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Swamp", 1, false);
    g.active = Some(P1);
    g.step = Step::End;
    let human = passing(&mut g, P1);
    let mut opts: Vec<_> = ["Brainstorm", "Dark Ritual"]
        .into_iter()
        .map(|n| Opt { label: n.into(), utility: 1.0, act: Some(Action::Cast { card: card(&g, n), zone: None }) })
        .collect();
    opts.push(Opt { label: "pass".into(), utility: 0.0, act: None });
    let (hand, pool, library, rng, log) = (
        g.player(P0).hand.clone(),
        g.player(P0).pool.clone(),
        g.player(P0).library.clone(),
        g.rng.clone(),
        g.log.clone(),
    );
    trisk::filter_opts(&mut g, P0, &mut opts).unwrap();
    assert_eq!(opts.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["Brainstorm", "pass"]);
    assert_eq!(g.player(P0).hand, hand);
    assert_eq!(g.player(P0).pool, pool);
    assert_eq!(g.player(P0).library, library);
    assert_eq!(g.rng, rng);
    assert_eq!(g.log, log);
    assert!(human.asked().is_empty());
    assert_eq!(g.player(P0).stats.get("trisk_hold_dropped"), Some(&1));
}

#[test]
#[ignore = "finding 4: a person's own Protection gets no Necropotence priority against AI opponents"]
fn person_own_protection_gets_necro_priority_with_only_ai_opponents() {
    let mut g = line();
    let h = passing(&mut g, P0);
    let c = card(&g, TP);
    assert!(sim_core::engine::cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
    assert!(g.player(P0).life_locked, "spell resolved");
    assert!(
        h.asked().iter().any(|r| r.kind == "priority" && r.prompt.contains("You cast Teferi's Protection")),
        "prompts: {:?}",
        h.asked()
    );
}

#[test]
fn person_stop_is_gated_by_own_deck_life_lock_and_line_pieces() {
    let mut g = line();
    assert!(nde::person_end_stop(&g, P0));
    assert!(!nde::person_end_stop(&g, P1));
    g.player_mut(P0).life_locked = true;
    assert!(!nde::person_end_stop(&g, P0));
    g.player_mut(P0).life_locked = false;
    g.player_mut(P0).life = 1;
    assert!(!nde::person_end_stop(&g, P0));
    g.player_mut(P0).life = 15;
    g.player_mut(P0).novel_outlets = false;
    assert!(!nde::person_end_stop(&g, P0));
}

#[test]
fn first_flag_absent_preserves_hook_iteration_order() {
    // Directly compare to the old late_last path: ordinary upkeep hooks execute in battlefield order.
    for key in ["karn_gilded", "gix", "sheoldred"] {
        let mut g = table(&[key, "sheoldred"]);
        g.log = Some(vec![]);
        let a = perm(&mut g, P0, "The One Ring");
        let b = perm(&mut g, P0, "Mana Crypt");
        g.perm_mut(a).data.set(DataKey::Burden, Val::Int(2));
        let mut old = g.clone();
        for src in [a, b] {
            let imp = old.registry.get(old.perm(src).cd.unwrap()).unwrap();
            (imp.upkeep.unwrap())(&mut old, src, P0).unwrap();
        }
        sim_core::engine::hooks::fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
        stack::flush_triggers(&mut g).unwrap();
        assert_eq!(g.players, old.players);
        assert_eq!(g.log, old.log);
        assert_eq!(g.rng, old.rng);
    }
}

#[test]
#[ignore = "finding 1: Protection is absent from the stack during the Necropotence response"]
fn protection_is_on_the_stack_below_the_necro_activation() {
    struct Observe(Mutex<Vec<Vec<String>>>);
    impl Human for Observe {
        fn ask(&self, g: &Game, _: PlayerId, req: Request) -> Answer {
            if req.kind == "priority" {
                if req.prompt.contains("Necropotence") {
                    self.0.lock().unwrap().push(g.stack.iter().map(|it| it.name.clone()).collect());
                }
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Pick(0)
            }
        }
        fn tell(&self, _: PlayerId, _: sim_core::sym::Sym, _: &str) {}
        fn autopass(&self) -> Option<&'static str> {
            Some("all")
        }
    }
    let mut g = line();
    let h = Arc::new(Observe(Mutex::new(vec![])));
    g.humans.add(P1, h.clone());
    turn::end_step(&mut g, P0).unwrap();
    let stacks = h.0.lock().unwrap();
    assert!(!stacks.is_empty(), "the opponent must get priority on the Necropotence activation");
    assert!(
        stacks.iter().all(|s| s.len() >= 2 && s[0].contains(TP)),
        "the cast spell must be below its responding ability: {stacks:?}"
    );
}

#[test]
fn rings_copies_each_necro_activation_for_a_person_and_ai_declines() {
    for human in [false, true] {
        let mut g = tbl();
        perm(&mut g, P0, NECRO);
        perm(&mut g, P0, "Rings of Brighthearth");
        pool(&mut g, P0, &[('C', 6)]);
        if human {
            let h = Arc::new(ScriptHuman::from_fn(|r| {
                if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Yes }
            }));
            g.humans.add(P0, h);
        }
        nde::necro_activate(&mut g, P0, 3, true).unwrap();
        assert_eq!(g.player(P0).life, 37, "copies do not pay life again");
        assert_eq!(g.player(P0).necro_wait.len(), if human { 6 } else { 3 });
        assert_eq!(pool_total(&g, P0), if human { 0 } else { 6 });
    }
}

#[test]
fn gix_person_payment_menu_uses_life_total_and_refuses_zero_or_locked_life() {
    for (life, locked, payment) in [(40, false, Some(39)), (0, false, None), (40, true, None)] {
        let mut g = table(&["gix", "sheoldred"]);
        perm(&mut g, P0, NECRO);
        g.player_mut(P0).library.clear();
        g.player_mut(P0).life = life;
        g.player_mut(P0).life_locked = locked;
        let mut used = false;
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                if !used {
                    used = true;
                    Answer::Action(json!({"do": "use", "perm": 0}))
                } else {
                    Answer::Action(json!({"do": "pass"}))
                }
            } else if r.prompt.contains("pay how much life") {
                Answer::Pick(38) // pay 39; leave 1
            } else {
                Answer::Pick(0)
            }
        }));
        g.humans.add(P0, h.clone());
        sim_core::human::human::human_main(&mut g, P0, false).unwrap();
        let prompts: Vec<_> = h.asked().into_iter().filter(|r| r.prompt.contains("pay how much life")).collect();
        if let Some(n) = payment {
            assert_eq!(prompts.len(), 1);
            assert_eq!(prompts[0].choices.iter().filter(|s| s.starts_with("pay ")).count(), 40);
            assert!(prompts[0].choices.contains(&"pay 40 life".to_owned()));
            assert!(!prompts[0].choices.contains(&"pay 41 life".to_owned()));
            assert_eq!(g.player(P0).life, life - n);
        } else {
            assert!(prompts.is_empty(), "no payment prompt at zero life or under a life lock");
            assert_eq!(g.player(P0).life, life);
        }
    }
}

#[test]
fn trisk_intervening_if_rechecks_after_a_person_draws_in_response() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 13);
    pool(&mut g, P0, &[('U', 4)]);
    let mut used = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !used && r.prompt.contains("thirteen") {
                used = true;
                Answer::Action(json!({"do": "use", "perm": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else {
            Answer::Pick(0)
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h);
    upkeep(&mut g);
    assert_eq!(values::hand_proper(&g, P0).len(), 14);
    assert!(!g.over, "the intervening if fails after drawing a fourteenth card");
}

#[test]
fn nde_pending_trigger_survives_its_source_phasing_out() {
    let mut g = tbl();
    let n = perm(&mut g, P0, NDE);
    g.player_mut(P0).life = 1;
    hand(&mut g, P0, &[TP]);
    pool(&mut g, P0, &[('W', 3)]);
    let mut used = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !used && r.prompt.contains("exactly 1 life") {
                used = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else {
            Answer::Pick(0)
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h);
    upkeep(&mut g);
    assert!(g.perm(n).phased, "the source phased out in response");
    assert_eq!(g.winner, Some(P0));
    assert_eq!(g.wintype, Some(NDE));
}

#[test]
fn trisk_hold_allows_commander_cast_but_bars_thrasios_draw() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 13);
    lands(&mut g, P0, "Forest", 1, false);
    lands(&mut g, P0, "Island", 1, false);
    let c = card(&g, "Thrasios, Triton Hero");
    let mut opts = vec![Opt {
        label: "cast commander".into(),
        utility: 1.0,
        act: Some(Action::Cast { card: c, zone: Some("cmd") }),
    }];
    trisk::filter_opts(&mut g, P0, &mut opts).unwrap();
    assert_eq!(opts.len(), 1, "casting from the command zone preserves thirteen in hand");
    assert!(trisk::thrasios_barred(&g, P0));
    assert!(act::perform(&mut g, P0, opts[0].act.as_ref().unwrap()).unwrap());
    assert_eq!(values::hand_proper(&g, P0).len(), 13);
    assert!(has_perm(&g, P0, "Thrasios, Triton Hero"));
}

#[test]
#[ignore = "finding 2: the Triskaidekaphile equip action ignores Disruptor Flute"]
fn flute_blocks_trisk_greaves_equip() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    let gv = perm(&mut g, P0, GREAVES);
    let f = perm(&mut g, P1, "Disruptor Flute");
    let c = card(&g, GREAVES);
    g.flutes = vec![(f, c)];
    islands(&mut g, 9);
    g.step = Step::Main2;
    let opts = hook_opts(&mut g, Some(true));
    if let Some(o) = opts.iter().find(|o| o.label.contains("move Lightning Greaves")) {
        let performed = act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap();
        assert!(!performed && g.perm(gv).attached != Some(t), "Flute-named equip was offered and attached Greaves");
    }
}

#[test]
fn countered_protection_then_necro_pay_never_spends_the_last_life() {
    let mut g = line();
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    let mut used = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !used && r.prompt.contains("casts Teferi's Protection") {
                used = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else {
            Answer::Pick(0)
        }
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 1);
    assert!(!g.player(P0).life_locked);
    assert!(g.player(P0).alive);
    let before = g.players.clone();
    decks::necro_pay(&mut g, P0, None).unwrap();
    assert!(!nde::necro_activate(&mut g, P0, 2, true).unwrap());
    assert_eq!(g.players, before);
}
