//! Independent Oracle/CR 603.2, 603.3 and 121 checks for the T6b draw-event fix.
use sim_core::control::Answer;
use sim_core::engine::hooks::{fire_trigger, run_hook};
use sim_core::engine::repl::resolving_with;
use sim_core::engine::{stack, turn, zones};
use sim_core::flow::{Res, Stop};
use sim_core::hooks::{Call, Event, PlayerFn, TrigAct};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const SPLENDOR: &str = "Gleaming Splendor";

// 0: AI no-response path; 1: forced stack; 2: actual person passing priority.
fn game(mode: u8, seats: usize) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired", "karn_gilded"][..seats]);
    g.force_stack_path = mode == 1;
    g.active = Some(P1);
    g.probe_audit = Some(Default::default());
    let c = card(&g, "Island");
    for p in &mut g.players {
        p.hand.clear();
        p.library = vec![c; 80];
    }
    if mode == 2 {
        g.humans.add(
            P0,
            Arc::new(ScriptHuman::from_fn(|r| {
                if r.kind == "priority" {
                    Answer::Action(serde_json::json!({"do":"pass"}))
                } else if r.choices.is_empty() {
                    Answer::Yes
                } else {
                    Answer::Pick(0)
                }
            })),
        );
    }
    g
}

fn install(g: &mut Game, f: PlayerFn) -> PermId {
    g.registry = Arc::new(sim_core::impls::registry(&g.db).unwrap());
    Arc::get_mut(&mut g.registry).unwrap().card(&g.db, "Sol Ring").unwrap().draw = Some(f);
    perm(g, P0, "Sol Ring")
}

#[test]
fn batched_draws_cross_second_exactly_once_on_ai_and_person_paths() {
    for mode in 0..3 {
        for prior in 0..5 {
            for count in 0..9 {
                let mut g = game(mode, 3);
                zones::draw(&mut g, P1, prior, true).unwrap();
                perm(&mut g, P0, SPLENDOR);
                resolving_with(&mut g, |g| zones::draw(g, P1, count, false)).unwrap();
                let want = i32::from(prior < 2 && prior + count >= 2);
                assert_eq!(
                    g.player(P0).tokens_there().treasures as i32,
                    want,
                    "mode={mode}, prior={prior}, count={count}"
                );
                assert_eq!(g.draw_ord, 0);
                assert!(g.trig_queue.is_empty() && g.stack.is_empty());
            }
        }
    }
}

#[test]
fn each_opponent_has_an_independent_second_draw_in_three_and_four_seats() {
    for mode in 0..3 {
        for seats in [3, 4] {
            let mut g = game(mode, seats);
            perm(&mut g, P0, SPLENDOR);
            resolving_with(&mut g, |g| {
                for p in 0..seats {
                    zones::draw(g, PlayerId(p as u8), 1, false)?;
                }
                for p in (0..seats).rev() {
                    zones::draw(g, PlayerId(p as u8), 3, false)?;
                }
                Ok(())
            })
            .unwrap();
            assert_eq!(g.player(P0).tokens_there().treasures as usize, seats - 1, "mode={mode}, seats={seats}");
        }
    }
}

#[test]
fn two_sources_each_trigger_and_exclude_their_own_controller() {
    for mode in 0..3 {
        let mut g = game(mode, 4);
        perm(&mut g, P0, SPLENDOR);
        perm(&mut g, P1, SPLENDOR);
        resolving_with(&mut g, |g| {
            zones::draw(g, P0, 3, false)?;
            zones::draw(g, P1, 3, false)?;
            zones::draw(g, P2, 3, false)
        })
        .unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 2);
        assert_eq!(g.player(P1).tokens_there().treasures, 2);
    }
}

#[test]
fn two_splendors_with_one_controller_create_two_treasures() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        perm(&mut g, P0, SPLENDOR);
        resolving_with(&mut g, |g| zones::draw(g, P1, 7, false)).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 2);
    }
}

#[test]
fn entry_between_first_and_second_draw_counts_the_earlier_draw() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        resolving_with(&mut g, |g| {
            zones::draw(g, P1, 1, true)?;
            perm(g, P0, SPLENDOR);
            zones::draw(g, P1, 2, false)
        })
        .unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
    }
}

#[test]
fn entry_after_second_draw_does_not_trigger_retroactively() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        resolving_with(&mut g, |g| {
            zones::draw(g, P1, 2, false)?;
            perm(g, P0, SPLENDOR);
            zones::draw(g, P1, 1, false)
        })
        .unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 0);
    }
}

#[test]
fn first_replaced_draw_of_draw_two_consumes_no_ordinal() {
    for mode in 0..3 {
        for prior in [0, 1] {
            let mut g = game(mode, 3);
            perm(&mut g, P0, SPLENDOR);
            zones::draw(&mut g, P1, prior, true).unwrap();
            // Urabrask's one-shot replacement is installed by its upkeep hook.
            g.player_mut(P1).urabrask = Some(g.turn_stamp());
            resolving_with(&mut g, |g| zones::draw(g, P1, 2, false)).unwrap();
            assert_eq!(g.player(P1).draw_n, prior + 1);
            assert_eq!(g.player(P0).tokens_there().treasures as u32, prior);
            zones::draw(&mut g, P1, 1, false).unwrap();
            assert_eq!(g.player(P0).tokens_there().treasures, 1);
        }
    }
}

#[test]
fn persistent_replacements_consume_no_draw_ordinals() {
    for mode in 0..3 {
        for name in ["Abundance", "Uba Mask"] {
            let mut g = game(mode, 3);
            perm(&mut g, P0, SPLENDOR);
            zones::draw(&mut g, P1, 1, true).unwrap();
            let replacement = perm(&mut g, P1, name);
            resolving_with(&mut g, |g| zones::draw(g, P1, 2, false)).unwrap();
            assert_eq!(g.player(P1).draw_n, 1, "{name}");
            assert_eq!(g.player(P0).tokens_there().treasures, 0, "{name}");
            zones::leave(&mut g, replacement).unwrap();
            zones::draw(&mut g, P1, 1, false).unwrap();
            assert_eq!(g.player(P0).tokens_there().treasures, 1, "{name}");
        }
    }
}

#[test]
fn stolen_draws_count_for_the_player_who_actually_draws() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        perm(&mut g, P2, "Notion Thief");
        zones::draw(&mut g, P1, 1, true).unwrap();
        resolving_with(&mut g, |g| zones::draw(g, P1, 3, false)).unwrap();
        assert_eq!(g.player(P1).draw_n, 1);
        assert_eq!(g.player(P2).draw_n, 3);
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
    }
}

#[test]
fn prohibited_second_draw_is_not_a_draw_event() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        let narset = perm(&mut g, P2, "Narset, Parter of Veils");
        resolving_with(&mut g, |g| zones::draw(g, P1, 3, false)).unwrap();
        assert_eq!(g.player(P1).draw_n, 1);
        assert_eq!(g.player(P0).tokens_there().treasures, 0);
        zones::leave(&mut g, narset).unwrap();
        zones::draw(&mut g, P1, 1, false).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
    }
}

#[test]
fn empty_library_never_increments_or_fires_a_draw() {
    for mode in 0..3 {
        for cards in [0, 1, 2] {
            let mut g = game(mode, 3);
            perm(&mut g, P0, SPLENDOR);
            g.player_mut(P1).library.truncate(cards);
            resolving_with(&mut g, |g| zones::draw(g, P1, 3, false)).unwrap();
            assert_eq!(g.player(P1).draw_n as usize, cards);
            assert!(g.player(P1).decked);
            assert_eq!(g.player(P0).tokens_there().treasures as i32, i32::from(cards == 2));
        }
    }
}

#[test]
fn ordinals_reset_for_every_player_on_the_next_turn_and_round() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        for (round, active) in [(1, P1), (1, P2), (2, P1)] {
            g.round = round;
            g.active = Some(active);
            let before = g.player(P0).tokens_there().treasures;
            for p in [P1, P2] {
                zones::draw(&mut g, p, 1, p == active).unwrap();
                assert_eq!(g.player(p).draw_n, 1);
            }
            assert_eq!(g.player(P0).tokens_there().treasures, before);
            resolving_with(&mut g, |g| {
                zones::draw(g, P1, 2, false)?;
                zones::draw(g, P2, 2, false)
            })
            .unwrap();
            assert_eq!(g.player(P0).tokens_there().treasures, before + 2);
        }
    }
}

fn nested_context(g: &mut Game, src: PermId, _: PlayerId) -> Res {
    if g.draw_ord == 2 {
        run_hook(g, src, Event::Draw, &Call::Draw { p: P2, ord: 9 })?;
        assert_eq!(g.draw_ord, 2, "inner draw must restore outer ordinal");
    } else {
        assert_eq!(g.draw_ord, 9);
    }
    Ok(())
}

#[test]
fn nested_draw_dispatch_restores_outer_ordinal() {
    let mut g = game(0, 3);
    let src = install(&mut g, nested_context);
    g.draw_ord = 17;
    run_hook(&mut g, src, Event::Draw, &Call::Draw { p: P1, ord: 2 }).unwrap();
    assert_eq!(g.draw_ord, 17);
}

fn nested_error(g: &mut Game, src: PermId, _: PlayerId) -> Res {
    if g.draw_ord == 2 {
        assert_eq!(run_hook(g, src, Event::Draw, &Call::Draw { p: P2, ord: 9 }), Err(Stop::Cancelled));
        assert_eq!(g.draw_ord, 2);
    }
    Err(Stop::Cancelled)
}

#[test]
fn nested_error_restores_context_and_does_not_contaminate_next_trigger() {
    let mut g = game(0, 3);
    let src = install(&mut g, nested_error);
    assert_eq!(run_hook(&mut g, src, Event::Draw, &Call::Draw { p: P1, ord: 2 }), Err(Stop::Cancelled));
    assert_eq!(g.draw_ord, 0);
    zones::leave(&mut g, src).unwrap();
    perm(&mut g, P0, SPLENDOR);
    zones::draw(&mut g, P1, 1, false).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 0);
    zones::draw(&mut g, P1, 1, false).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 1);
}

#[test]
fn probe_error_also_restores_draw_context() {
    let mut g = game(1, 3);
    install(&mut g, nested_error);
    g.draw_ord = 17;
    assert_eq!(fire_trigger(&mut g, Event::Draw, Call::Draw { p: P1, ord: 2 }), Err(Stop::Cancelled));
    assert_eq!(g.draw_ord, 17);
    assert!(!g.trig_probe);
    assert_eq!(g.resolving, 0);
}

#[test]
fn legacy_player_call_reads_current_count_and_restores_context() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        g.player_mut(P1).draw_n = 2;
        g.draw_ord = 17;
        fire_trigger(&mut g, Event::Draw, Call::Player { p: P1 }).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
        assert_eq!(g.draw_ord, 17);
    }
}

#[test]
fn other_draw_hooks_preserve_their_existing_live_count_behavior() {
    for name in ["Faerie Mastermind", "Black Widow, Agile Avenger", "Trouble in Pairs", "Consecrated Sphinx"] {
        for count in [1, 2, 3] {
            let mut a = game(0, 3);
            let src = perm(&mut a, P0, name);
            a.player_mut(P1).draw_st = Some(a.turn_stamp());
            a.player_mut(P1).draw_n = count;
            let mut b = a.clone();
            run_hook(&mut a, src, Event::Draw, &Call::Player { p: P1 }).unwrap();
            // Deliberately different ordinal: these unchanged hooks must still read draw_n.
            run_hook(&mut b, src, Event::Draw, &Call::Draw { p: P1, ord: 7 }).unwrap();
            assert_eq!(a.players, b.players, "{name}, count={count}");
            assert_eq!(a.perms, b.perms, "{name}, count={count}");
            assert_eq!(a.rng, b.rng);
            assert_eq!((a.draw_ord, b.draw_ord), (0, 0));
        }
    }
}

#[test]
fn ai_activation_options_still_depend_on_live_opponent_count() {
    use sim_core::impls::t6_redirects::splendor_options;
    let mut g = game(0, 3);
    let src = perm(&mut g, P0, SPLENDOR);
    lands(&mut g, P0, "Plains", 3, false);
    g.draw_ord = 99;
    assert!(splendor_options(&mut g, src, P0, None).unwrap().is_empty());
    zones::draw(&mut g, P1, 1, true).unwrap();
    let opts = splendor_options(&mut g, src, P0, None).unwrap();
    assert_eq!(opts.len(), 1);
    assert!(sim_core::ai::act::perform(&mut g, P0, opts[0].act.as_ref().unwrap()).unwrap());
    assert_eq!(g.player(P0).tokens_there().treasures, 1);
    assert_eq!(g.player(P1).draw_n, 2);
    assert!(splendor_options(&mut g, src, P0, None).unwrap().is_empty());
    assert_eq!(g.draw_ord, 99);
}

#[test]
fn person_activation_can_give_two_opponents_their_second_card() {
    let mut g = game(2, 3);
    let src = perm(&mut g, P0, SPLENDOR);
    zones::draw(&mut g, P1, 1, true).unwrap();
    zones::draw(&mut g, P2, 1, false).unwrap();
    g.player_mut(P0).pool.add('W', 1);
    g.player_mut(P0).pool.add('C', 2);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.prompt.contains("target player") {
            Answer::Pick(1) // first: P1; remaining [P0,P2]: P2
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    let ability = sim_core::human::abilities::permanent_abilities(&g, P0, src);
    let ability = ability.into_iter().find(|a| a.label.contains("two target players")).unwrap();
    assert_eq!((ability.act)(&mut g, P0, src).unwrap(), None);
    assert_eq!(g.player(P0).tokens_there().treasures, 2);
    assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("target player")).count(), 2);
}

#[test]
fn real_draw_step_then_response_draw_has_one_second_card_trigger() {
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        turn::step_start(&mut g, P1).unwrap();
        assert_eq!(g.player(P1).draw_n, 1);
        resolving_with(&mut g, |g| zones::draw(g, P1, 2, false)).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
    }
}

#[test]
#[ignore = "BUG: consecutive extra turns reuse turn_stamp and retain the previous turn's draw_n"]
fn consecutive_extra_turns_start_a_new_draw_count() {
    let mut counts = vec![];
    for mode in 0..3 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        turn::step_start(&mut g, P1).unwrap();
        zones::draw(&mut g, P1, 1, false).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
        turn::end_step(&mut g, P1).unwrap();
        turn::step_start(&mut g, P1).unwrap();
        counts.push(g.player(P1).draw_n);
    }
    assert_eq!(counts, [1, 1, 1], "new extra turn on AI, forced-stack, person paths");
}

#[test]
fn compiled_draw_trigger_cannot_change_the_original_draw_ordinal() {
    let mut treasures = vec![];
    for mode in 0..3 {
        for prior in [0, 1] {
            let mut g = game(mode, 3);
            perm(&mut g, P0, SPLENDOR);
            zones::draw(&mut g, P1, prior, true).unwrap();
            perm(&mut g, P1, "Niv-Mizzet, Parun");
            perm(&mut g, P1, "Vilis, Broker of Blood");
            let first = Mutex::new(true);
            let h = Arc::new(ScriptHuman::from_fn(move |r| {
                if r.kind == "priority" {
                    return Answer::Action(serde_json::json!({"do":"pass"}));
                }
                if r.kind == "target" && r.prompt.contains("Niv-Mizzet") {
                    let mut first = first.lock().unwrap();
                    let want_self = *first;
                    *first = false;
                    return Answer::Pick(
                        r.choices
                            .iter()
                            .position(|s| s.contains("(player,") && s.contains("(you)") == want_self)
                            .unwrap(),
                    );
                }
                if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
            }));
            g.humans.add(P1, h);
            zones::draw(&mut g, P1, 1, true).unwrap();
            assert_eq!(g.player(P1).draw_n, prior + 2, "one draw plus Vilis after the self-ping");
            treasures.push(g.player(P0).tokens_there().treasures);
        }
    }
    assert_eq!(treasures, [1; 6], "prior=0,1 on human stack paths: only one card was the second");
}

#[test]
fn ai_compiled_draw_cascade_cannot_change_the_original_draw_ordinal() {
    let mut treasures = vec![];
    for mode in 0..2 {
        for prior in [0, 1] {
            let mut g = game(mode, 3);
            perm(&mut g, P0, SPLENDOR);
            zones::draw(&mut g, P1, prior, true).unwrap();
            for p in [P1, P2] {
                hand(&mut g, p, &["Island"]); // keep the hand-size creature alive before the first draw
                perm(&mut g, p, "Psychosis Crawler");
                perm(&mut g, p, "Vilis, Broker of Blood");
            }
            // P1's draw drains P2; P2's Vilis draw drains P1; P1's Vilis draws their next card.
            // The empty libraries then end the cascade without any fabricated event or hook.
            g.player_mut(P1).library.truncate(2);
            g.player_mut(P2).library.truncate(1);
            assert!(!g.humans.any());
            zones::draw(&mut g, P1, 1, true).unwrap();
            assert_eq!(g.player(P1).draw_n, prior + 2);
            assert_eq!(g.player(P2).draw_n, 1);
            treasures.push(g.player(P0).tokens_there().treasures);
        }
    }
    assert_eq!(treasures, [1; 4], "prior=0,1 on AI no-response and forced-stack paths");
}

#[test]
fn resonator_copy_retains_the_second_draw_ordinal_after_further_draws() {
    let mut g = game(0, 3);
    perm(&mut g, P0, SPLENDOR);
    let resonator = perm(&mut g, P0, "Strionic Resonator");
    lands(&mut g, P0, "Island", 2, false);
    g.resolving = 1;
    zones::draw(&mut g, P1, 4, false).unwrap();
    let mut ts = std::mem::take(&mut g.trig_queue);
    // Bypass only the AI value threshold: the real second-card event, source and hook remain intact.
    // `known` is the queue's already-qualified-trigger path; the real Resonator still pays and copies it.
    let second =
        ts.iter_mut().find(|t| matches!(t.act, TrigAct::Hook { call: Call::Draw { ord: 2, .. }, .. })).unwrap();
    second.known = true;
    second.imp = Some(4.0);
    second.name = Some("create a Treasure");
    g.resolving = 0;
    stack::queue_triggers(&mut g, ts).unwrap();
    assert!(g.perm(resonator).tapped, "real Resonator paid its tap cost");
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "real Resonator paid two mana");
    assert_eq!(g.player(P0).tokens_there().treasures, 2, "copy plus original, both for draw #2");
    assert_eq!(g.player(P1).draw_n, 4);
    assert_eq!(g.draw_ord, 0);
    assert!(g.trig_copies.is_empty() && g.stack.is_empty());
}

#[test]
fn drawing_in_response_restores_the_pending_second_draw_context() {
    let mut g = game(0, 3);
    perm(&mut g, P0, SPLENDOR);
    zones::draw(&mut g, P1, 1, true).unwrap();
    let first = Mutex::new(true);
    let responder = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut first = first.lock().unwrap();
            let action =
                if *first { serde_json::json!({"do":"cast","card":0}) } else { serde_json::json!({"do":"pass"}) };
            *first = false;
            Answer::Action(action)
        } else {
            Answer::Pick(0)
        }
    }));
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Brainstorm"]);
    g.player_mut(P1).pool.add('U', 1);
    g.humans.add(P1, responder.clone());
    zones::draw(&mut g, P1, 1, false).unwrap();
    assert_eq!(g.player(P1).draw_n, 5, "the response actually drew three more cards");
    assert_eq!(g.player(P0).tokens_there().treasures, 1);
    assert_eq!(g.draw_ord, 0);
    assert!(responder.told_kind("invalid").is_empty());
}

#[test]
fn copter_loot_still_discards_after_an_actual_second_draw() {
    for mode in 0..2 {
        let mut g = game(mode, 3);
        perm(&mut g, P0, SPLENDOR);
        zones::draw(&mut g, P1, 1, true).unwrap();
        let copter = perm(&mut g, P1, "Smuggler's Copter");
        let before = g.player(P1).hand.len();
        fire_trigger(&mut g, Event::Attack, Call::Attack { p: P1, atk: vec![copter], d: P2 }).unwrap();
        assert_eq!(g.player(P1).draw_n, 2);
        assert_eq!(g.player(P1).hand.len(), before);
        assert_eq!(g.player(P1).gy.len(), 1);
        assert_eq!(g.player(P0).tokens_there().treasures, 1);
    }
}
