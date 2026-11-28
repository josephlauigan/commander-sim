//! Independent Oracle/CR probes, not assertions copied from the implementation.
//! CR (2026-11-06): 115.1d/603.3d (trigger targets), 400.7 (new objects),
//! 514.2 (duration), 601.2/118.9 (costs), 702.34a (flashback), 702.61 (split second).
//! https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.pdf

mod play_common;
use play_common::*;
use sim_core::ai::{brain, search};
use sim_core::engine::control::Duration;
use sim_core::engine::{cast, control, turn, zones};
use sim_core::hooks::Action;
use sim_core::human::{human::human_main, legal};
use sim_core::ids::CardId;
use sim_core::impls::snapcaster::marked;
use sim_core::settings::{AiMode, Profile};
use sim_core::state::{Ctx, Step};
use std::sync::Arc;

const SNAP: &str = "Snapcaster Mage";

fn game() -> Game {
    let mut g = table(&["arzakon", "yshtola", "karn"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn grave(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    zones::put_in_gy(g, p, c);
    c
}

fn person(
    g: &mut Game,
    p: PlayerId,
    mut f: impl FnMut(&Request) -> Option<Answer> + Send + 'static,
) -> Arc<ScriptHuman> {
    let h =
        Arc::new(ScriptHuman::from_fn(move |r| {
            f(r).unwrap_or_else(|| {
                if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
            })
        }));
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    h
}

fn cast_gy(
    g: &mut Game,
    c: CardId,
    mut f: impl FnMut(&Request) -> Option<Answer> + Send + 'static,
) -> Arc<ScriptHuman> {
    let idx = g.player(P0).gy.iter().position(|&x| x == c).unwrap();
    let mut sent = false;
    let h = person(g, P0, move |r| {
        if r.kind == "priority" && !sent {
            sent = true;
            Some(Answer::Action(json!({"do": "cast", "zone": "gy", "card": idx})))
        } else {
            f(r)
        }
    });
    human_main(g, P0, false).unwrap();
    h
}

fn offered(g: &mut Game, c: CardId, sorcery: bool) -> bool {
    let s = brain::Situation::new(g, P0);
    brain::extra_options(g, P0, &s, false, sorcery)
        .iter()
        .any(|o| matches!(o.act, Some(Action::Cast { card, zone: Some("gy") }) if card == c))
}

#[test]
#[ignore = "BUG: AI option generation hides granted flashback behind the unaffordable printed cost"]
fn printed_flashback_does_not_hide_the_cheaper_granted_cost_for_ai() {
    let mut g = game();
    let c = grave(&mut g, P0, "Think Twice");
    perm(&mut g, P0, SNAP);
    lands(&mut g, P0, "Island", 2, false);
    assert!(offered(&mut g, c, true), "granted {{1}}{{U}} is payable; printed {{2}}{{U}} is not");
    assert!(brain::do_cast(&mut g, P0, c, Some("gy")).unwrap());
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
#[ignore = "BUG: do_cast_with pays only the printed flashback cost and rejects the cheaper grant"]
fn ai_payment_can_use_the_grant_instead_of_printed_flashback() {
    let mut g = game();
    let c = grave(&mut g, P0, "Think Twice");
    perm(&mut g, P0, SNAP);
    lands(&mut g, P0, "Island", 2, false);
    assert!(brain::do_cast_with(&mut g, P0, c, Some("gy"), Ctx::default()).unwrap(), "pay granted {{1}}{{U}}");
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
#[ignore = "BUG: practice casting cannot select the granted cost when printed flashback exists"]
fn printed_flashback_does_not_hide_the_granted_cost_for_a_person() {
    let mut g = game();
    let c = grave(&mut g, P0, "Think Twice");
    perm(&mut g, P0, SNAP);
    pool(&mut g, P0, &[('U', 1), ('C', 1)]);
    let before = g.player(P0).hand.len();
    cast_gy(&mut g, c, |_| None);
    assert!(g.player(P0).exile.contains(&c), "a person can pay the granted {{1}}{{U}}");
    assert_eq!(g.player(P0).hand.len(), before + 1);
}

#[test]
#[ignore = "BUG: printed flashback life cost blocks the granted mana-only flashback ability"]
fn granted_cost_does_not_inherit_printed_flashback_life_payment() {
    let mut g = game();
    let c = grave(&mut g, P0, "Deep Analysis");
    perm(&mut g, P0, SNAP);
    g.player_mut(P0).life = 2;
    pool(&mut g, P0, &[('U', 1), ('C', 3)]);
    assert_eq!(legal::check_cast_gy(&g, P0, c), None, "granted {{3}}{{U}} has no life payment");
    cast_gy(&mut g, c, |_| None);
    assert_eq!(g.player(P0).life, 2);
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
#[ignore = "BUG: fb_grant survives consecutive turns with the same round/active TurnStamp"]
fn consecutive_extra_turn_expires_the_grant_even_when_the_stamp_repeats() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    let st = g.turn_stamp();
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    // run_extra_turns calls take_turn -> step_start without incrementing round.
    g.step = Step::Start;
    turn::step_start(&mut g, P0).unwrap();
    assert_eq!(g.turn_stamp(), st, "exercise the actual consecutive-turn stamp collision");
    assert!(g.player(P0).gy.contains(&c));
    assert!(marked(&g, P0).is_empty(), "until end of turn cannot extend into an extra turn");
    assert_eq!(legal::gy_mode(&g, P0, c), None);
}

#[test]
#[ignore = "BUG: Snapcaster chooses its trigger target after players have responded"]
fn trigger_target_is_chosen_before_the_response_window() {
    let mut g = game();
    grave(&mut g, P0, "Dark Ritual");
    hand(&mut g, P0, &["Brainstorm"]); // give the person an instant to hold priority with
    pool(&mut g, P0, &[('U', 1)]);
    let h = person(&mut g, P0, |_| None);
    perm(&mut g, P0, SNAP);
    let asked = h.asked();
    let target = asked.iter().position(|r| r.prompt.starts_with("Snapcaster Mage:")).expect("target request");
    let response = asked
        .iter()
        .position(|r| r.kind == "priority" && r.prompt.contains("Snapcaster Mage"))
        .expect("priority on the trigger");
    assert!(target < response, "CR 115.1d: choose the target before opponents can respond; {asked:?}");
}

#[test]
#[ignore = "BUG: the fresh-target filter forbids a person choosing the same legal target twice"]
fn doubled_trigger_allows_a_person_to_choose_the_same_target_twice() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    let other = grave(&mut g, P0, "Swords to Plowshares");
    perm(&mut g, P0, "Panharmonicon");
    let h = person(&mut g, P0, |r| {
        if r.prompt.starts_with("Snapcaster Mage:") {
            let i = r.choices.iter().position(|x| x.contains("Dark Ritual"));
            assert!(i.is_some(), "each independent trigger can target Dark Ritual; choices: {:?}", r.choices);
            return i.map(Answer::Pick);
        }
        None
    });
    perm(&mut g, P0, SNAP);
    assert_eq!(marked(&g, P0), vec![c]);
    assert!(!marked(&g, P0).contains(&other));
    assert_eq!(h.asked().iter().filter(|r| r.prompt.starts_with("Snapcaster Mage:")).count(), 2);
}

#[test]
#[ignore = "BUG: after the original target leaves, Snapcaster retargets the newly resolved response spell"]
fn removing_the_only_target_in_response_does_not_retarget_the_response_spell() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    let revival = hand(&mut g, P0, &["Noxious Revival"])[0];
    pool(&mut g, P0, &[('G', 1)]);
    let mut sent = false;
    let h = person(&mut g, P0, move |r| {
        if r.kind == "priority" && r.prompt.contains("Snapcaster Mage") && !sent {
            sent = true;
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        None
    });
    perm(&mut g, P0, SNAP);
    assert_eq!(g.player(P0).library.last(), Some(&c), "the response actually removed the original target");
    assert!(g.player(P0).gy.contains(&revival), "the response resolved; {:?}", h.asked());
    assert!(marked(&g, P0).is_empty(), "CR 608.2b: illegal target, no substitute target on resolution");
}

#[test]
fn two_sources_with_a_doubler_make_four_independent_grants() {
    let mut g = game();
    let a = grave(&mut g, P0, "Dark Ritual");
    let b = grave(&mut g, P0, "Swords to Plowshares");
    let c = grave(&mut g, P0, "Torment of Hailfire");
    let d = grave(&mut g, P0, "Brainstorm");
    perm(&mut g, P0, "Panharmonicon");
    perm(&mut g, P0, SNAP);
    assert_eq!(marked(&g, P0).len(), 2);
    perm(&mut g, P0, SNAP);
    let mut actual = marked(&g, P0);
    actual.sort();
    let mut expected = vec![a, b, c, d];
    expected.sort();
    assert_eq!(actual, expected);
}

#[test]
fn opponent_cannot_use_a_grant_even_with_the_same_named_card_in_their_graveyard() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    grave(&mut g, P1, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    pool(&mut g, P1, &[('B', 1)]);
    assert_eq!(marked(&g, P0), vec![c]);
    assert!(marked(&g, P1).is_empty());
    assert_eq!(legal::gy_mode(&g, P1, c), None);
    assert!(legal::check_cast_gy(&g, P1, c).is_some());
}

#[test]
fn another_players_discard_of_the_same_name_does_not_erase_your_grant() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    let theirs = hand(&mut g, P1, &["Dark Ritual"])[0];
    zones::discard_cards(&mut g, P1, &[theirs]).unwrap();
    assert!(g.player(P0).gy.contains(&c) && g.player(P1).gy.contains(&theirs));
    assert_eq!(marked(&g, P0), vec![c], "another physical card's zone change cannot remove this ability");
}

#[test]
fn another_players_mill_of_the_same_name_does_not_erase_your_grant() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    let theirs = take(&mut g, P1, "Dark Ritual");
    g.player_mut(P1).library.push(theirs);
    zones::mill(&mut g, P1, 1).unwrap();
    assert!(g.player(P0).gy.contains(&c) && g.player(P1).gy.contains(&theirs));
    assert_eq!(marked(&g, P0), vec![c], "CR 400.7 applies to the object that moved, not all cards with that name");
}

#[test]
fn another_players_hand_cast_of_the_same_name_does_not_erase_your_grant() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    let theirs = hand(&mut g, P1, &["Dark Ritual"])[0];
    lands(&mut g, P1, "Swamp", 1, false);
    assert!(brain::do_cast(&mut g, P1, theirs, Some("hand")).unwrap());
    assert!(g.player(P0).gy.contains(&c) && g.player(P1).gy.contains(&theirs));
    assert_eq!(marked(&g, P0), vec![c], "an opponent's spell does not remove flashback from this object");
}

#[test]
fn blanking_beats_doubling_and_asks_no_target_question() {
    for blocker in ["Hushbringer", "Elesh Norn, Mother of Machines"] {
        let mut g = game();
        grave(&mut g, P0, "Dark Ritual");
        perm(&mut g, P0, "Panharmonicon");
        perm(&mut g, P1, blocker);
        let h = person(&mut g, P0, |_| None);
        perm(&mut g, P0, SNAP);
        assert!(marked(&g, P0).is_empty());
        assert!(!h.asked().iter().any(|r| r.prompt.starts_with("Snapcaster Mage:")));
    }
}

#[test]
fn removing_the_source_in_response_does_not_counter_its_trigger() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    hand(&mut g, P1, &["Infernal Grasp"]);
    pool(&mut g, P1, &[('B', 2)]);
    let mut sent = false;
    let h = person(&mut g, P1, move |r| {
        if r.kind == "priority" && r.prompt.contains("Snapcaster Mage") && !sent {
            sent = true;
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        if r.kind == "target" {
            return Some(Answer::Pick(r.choices.iter().position(|x| x.contains(SNAP)).unwrap()));
        }
        None
    });
    let m = perm(&mut g, P0, SNAP);
    assert!(!g.perm(m).on_bf, "the response actually removed the source; {:?}", h.asked());
    assert!(g.player(P0).gy.contains(&card(&g, SNAP)), "the source died in response");
    assert_eq!(marked(&g, P0), vec![c], "CR 113.7a: ability exists independently of its source");
}

#[test]
fn countering_the_trigger_with_tidebinder_grants_nothing() {
    let mut g = game();
    grave(&mut g, P0, "Dark Ritual");
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    pool(&mut g, P1, &[('U', 3)]);
    let mut sent = false;
    let h = person(&mut g, P1, move |r| {
        if r.kind == "priority" && r.prompt.contains("Snapcaster Mage") && !sent {
            sent = true;
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        if r.prompt.starts_with("Tishana's Tidebinder: counter") {
            return Some(Answer::Pick(r.choices.iter().position(|x| x.contains(SNAP)).unwrap()));
        }
        None
    });
    perm(&mut g, P0, SNAP);
    assert!(has_perm(&g, P1, "Tishana's Tidebinder"), "response was cast; {:?}", h.asked());
    assert!(h.asked().iter().any(|r| r.prompt.starts_with("Tishana's Tidebinder: counter")));
    assert!(marked(&g, P0).is_empty());
}

#[test]
fn a_milled_new_object_loses_the_old_grant() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    let revival = hand(&mut g, P0, &["Noxious Revival"])[0];
    cast::cast_card(&mut g, P0, revival, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).library.last(), Some(&c));
    assert!(marked(&g, P0).is_empty());
    zones::mill(&mut g, P0, 1).unwrap();
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(legal::gy_mode(&g, P0, c), None, "CR 400.7: milled card is a new object");
}

#[test]
fn cloning_for_lookahead_keeps_grants_but_does_not_share_them() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    lands(&mut g, P0, "Swamp", 1, false);
    set_ai(&mut g, AiMode::Lookahead);
    let mut copy = search::clone(&mut g);
    assert_eq!(marked(&copy, P0), vec![c]);
    assert!(brain::do_cast(&mut copy, P0, c, Some("gy")).unwrap());
    assert!(copy.player(P0).exile.contains(&c));
    assert_eq!(marked(&g, P0), vec![c]);
    assert!(g.player(P0).exile.is_empty());
    assert!(brain::do_cast(&mut g, P0, c, Some("gy")).unwrap());
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
fn human_flashback_can_choose_and_pay_nonzero_x() {
    let mut g = game();
    let c = grave(&mut g, P0, "Torment of Hailfire");
    perm(&mut g, P0, SNAP);
    pool(&mut g, P0, &[('B', 2), ('C', 2)]);
    let h = cast_gy(&mut g, c, |r| {
        if r.prompt.contains("choose X") {
            return Some(Answer::Pick(r.choices.iter().position(|x| x == "X = 2").unwrap()));
        }
        None
    });
    assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("choose X")).count(), 1);
    assert_eq!(g.player(P1).life, 34, "two iterations, no permanents or hand to sacrifice/discard");
    assert_eq!(g.player(P2).life, 34);
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
fn ai_default_x_zero_is_paid_as_zero_without_a_free_nonzero_effect() {
    let mut g = game();
    let c = grave(&mut g, P0, "Torment of Hailfire");
    perm(&mut g, P0, SNAP);
    lands(&mut g, P0, "Swamp", 5, false);
    assert!(brain::do_cast_with(&mut g, P0, c, Some("gy"), Ctx::default()).unwrap());
    assert_eq!(g.player(P1).life, 40, "the documented AI X=0 limitation cannot produce a nonzero effect");
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 3, "only {{B}}{{B}} paid");
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
fn choosing_escape_instead_of_flashback_creates_a_new_unmarked_graveyard_object() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    for n in ["Sol Ring", "Island", "Swamp"] {
        grave(&mut g, P0, n);
    }
    perm(&mut g, P0, "Underworld Breach");
    perm(&mut g, P0, SNAP);
    lands(&mut g, P0, "Swamp", 1, false);
    let opts = sim_core::impls::mine::breach_gc_options(&mut g, P0).unwrap();
    let action =
        opts.iter().find(|o| o.label == "escape Dark Ritual").and_then(|o| o.act.as_ref()).expect("escape option");
    assert!(sim_core::ai::act::perform(&mut g, P0, action).unwrap());
    assert_eq!(g.player(P0).gy, vec![c], "escape returns the spell; three fuel cards exiled");
    assert_eq!(g.player(P0).exile.len(), 3);
    assert!(marked(&g, P0).is_empty(), "the card returned as a new object after escaping");
    assert_eq!(legal::gy_mode(&g, P0, c), None, "no old flashback and not enough new escape fuel");
}

#[test]
fn a_person_cannot_cast_targeted_flashback_with_no_legal_target() {
    let mut g = game();
    let c = grave(&mut g, P0, "Swords to Plowshares");
    let m = perm(&mut g, P0, SNAP);
    zones::die(&mut g, m, "dies").unwrap();
    pool(&mut g, P0, &[('W', 1)]);
    cast_gy(&mut g, c, |_| None);
    assert!(g.player(P0).gy.contains(&c), "no legal target means no cast, not a spell that fizzles");
    assert!(!g.player(P0).exile.contains(&c));
}

#[test]
fn a_target_removed_in_response_still_sends_the_flashback_spell_to_exile() {
    let mut g = game();
    let c = grave(&mut g, P0, "Swords to Plowshares");
    perm(&mut g, P0, SNAP);
    let t = token(&mut g, P1, 3);
    let name = g.perm(t).name.to_string();
    let removal = hand(&mut g, P1, &["Infernal Grasp"])[0];
    pool(&mut g, P1, &[('B', 2)]);
    let mut sent = false;
    person(&mut g, P1, move |r| {
        if r.kind == "priority" && !sent {
            sent = true;
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        if r.kind == "target" {
            return Some(Answer::Pick(r.choices.iter().position(|x| x.contains(&name)).unwrap()));
        }
        None
    });
    cast::cast_card(&mut g, P0, c, "gy", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
    assert!(!g.perm(t).on_bf);
    assert!(g.player(P1).gy.contains(&removal), "target was removed by the real response");
    assert_eq!(g.player(P1).life, 38, "only Grasp's life loss; no life gain from the fizzled Swords");
    assert!(g.player(P0).exile.contains(&c));
    assert!(!g.player(P0).gy.contains(&c));
}

#[test]
fn additional_sacrifice_cost_cannot_be_skipped_when_source_is_gone() {
    let mut g = game();
    let c = grave(&mut g, P0, "Diabolic Intent");
    let m = perm(&mut g, P0, SNAP);
    zones::die(&mut g, m, "dies").unwrap();
    lands(&mut g, P0, "Swamp", 2, false);
    assert!(!brain::do_cast(&mut g, P0, c, Some("gy")).unwrap());
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 2);
}

#[test]
fn a_stack_copy_of_a_marked_card_does_not_consume_the_original() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    cast::copy_spell(&mut g, P0, c, None, false).unwrap();
    assert_eq!(marked(&g, P0), vec![c]);
    assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1);
    assert!(!g.player(P0).exile.contains(&c));
}

#[test]
fn changing_control_of_the_source_does_not_transfer_the_grant() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    let m = perm(&mut g, P0, SNAP);
    assert!(control::steal(&mut g, P1, m, Duration::Permanent).unwrap());
    assert_eq!(marked(&g, P0), vec![c]);
    assert!(marked(&g, P1).is_empty());
    assert_eq!(legal::gy_mode(&g, P1, c), None);
}

#[test]
fn grant_on_opponents_turn_keeps_sorcery_timing_and_ai_window_filter() {
    let mut g = game();
    g.active = Some(P1);
    g.step = Step::Main1;
    let c = grave(&mut g, P0, "Torment of Hailfire");
    perm(&mut g, P0, SNAP);
    pool(&mut g, P0, &[('B', 4)]);
    assert!(legal::gy_mode(&g, P0, c).is_some(), "grant exists on the opponent's turn");
    assert!(legal::check_cast_gy(&g, P0, c).is_some(), "grant does not give a sorcery flash");
    assert!(!offered(&mut g, c, false));
}

#[test]
fn real_blink_can_grant_a_second_cast_but_not_reuse_an_exiled_card() {
    let mut g = game();
    let ritual = hand(&mut g, P0, &["Dark Ritual"])[0];
    assert!(cast::cast_card(&mut g, P0, ritual, "hand", Ctx::default()).unwrap());
    let m = perm(&mut g, P0, SNAP);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(brain::do_cast(&mut g, P0, ritual, Some("gy")).unwrap());
    assert!(g.player(P0).exile.contains(&ritual));
    hand(&mut g, P0, &["Momentary Blink"]);
    lands(&mut g, P0, "Plains", 2, false);
    assert!(sim_core::impls::mine::momentary_blink_cast(&mut g, P0, m, "value").unwrap());
    assert!(!g.perm(m).on_bf, "real blink made a new permanent");
    assert!(has_perm(&g, P0, SNAP));
    assert!(!marked(&g, P0).contains(&ritual), "the second trigger cannot target exile");
}

#[test]
fn marked_tainted_pact_oracle_line_wins_only_with_distinct_library_names() {
    for duplicate in [false, true] {
        let mut g = game();
        let c = grave(&mut g, P0, "Tainted Pact");
        hand(&mut g, P0, &["Thassa's Oracle"]);
        lands(&mut g, P0, "Island", 3, false);
        lands(&mut g, P0, "Swamp", 1, false);
        let island = card(&g, "Island");
        let swamp = card(&g, "Swamp");
        let ring = card(&g, "Sol Ring");
        let other = card(&g, "Brainstorm");
        g.player_mut(P0).library = vec![island, swamp, ring, if duplicate { island } else { other }];
        perm(&mut g, P0, SNAP);
        let i = sim_core::impls::combos::combo_index("Oracle + Demonic Consultation").unwrap();
        assert_eq!(sim_core::impls::combos::ready(&g, P0, i), !duplicate);
        if !duplicate {
            sim_core::impls::combos::attempt(&mut g, P0, i as i64).unwrap();
            assert!(g.over && g.winner == Some(P0));
            assert!(g.player(P0).exile.contains(&c));
        }
    }
}

#[test]
fn human_marked_pact_taking_nothing_exiles_distinct_cards_and_itself() {
    let mut g = game();
    let c = grave(&mut g, P0, "Tainted Pact");
    let library = ["Island", "Swamp", "Sol Ring"].map(|n| card(&g, n));
    g.player_mut(P0).library = library.to_vec();
    perm(&mut g, P0, SNAP);
    pool(&mut g, P0, &[('B', 1), ('C', 1)]);
    cast_gy(&mut g, c, |r| r.prompt.starts_with("Tainted Pact:").then_some(Answer::Pick(1)));
    assert!(g.player(P0).library.is_empty());
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).exile.len(), library.len() + 1);
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
fn human_marked_consultation_can_name_and_find_a_card() {
    let mut g = game();
    let c = grave(&mut g, P0, "Demonic Consultation");
    let island = card(&g, "Island");
    let ring = card(&g, "Sol Ring");
    g.player_mut(P0).library = vec![island, ring, island, island, island, island, island, island, island];
    perm(&mut g, P0, SNAP);
    pool(&mut g, P0, &[('B', 1)]);
    let h = cast_gy(&mut g, c, |r| {
        if r.prompt.contains("name a card") {
            return Some(Answer::Pick(r.choices.iter().position(|x| x == "Sol Ring").unwrap()));
        }
        None
    });
    assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("name a card")).count(), 1);
    assert_eq!(g.player(P0).library, vec![island]);
    assert_eq!(g.player(P0).hand, vec![ring]);
    assert_eq!(g.player(P0).exile.len(), 8, "six plus the revealed Island plus Consultation");
    assert!(g.player(P0).exile.contains(&c));
}

#[test]
fn split_second_stops_responses_to_a_granted_flashback_spell() {
    let mut g = game();
    let c = grave(&mut g, P0, "Krosan Grip");
    perm(&mut g, P0, SNAP);
    let target = perm(&mut g, P1, "Sol Ring");
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    let h = person(&mut g, P1, |r| {
        assert!(r.kind != "priority", "split second gives no spell/ability response: {r:?}");
        None
    });
    cast::cast_card(&mut g, P0, c, "gy", Ctx { target: Some(target), ..Ctx::default() }).unwrap();
    assert!(!g.perm(target).on_bf);
    assert!(g.player(P0).exile.contains(&c));
    assert!(h.asked().is_empty());
}

#[test]
fn exiling_a_flashback_spell_on_the_stack_works_through_uncounterability() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    perm(&mut g, P0, "Hexing Squelcher");
    let trap = hand(&mut g, P1, &["Mindbreak Trap"])[0];
    pool(&mut g, P1, &[('U', 4)]);
    let mut sent = false;
    let h = person(&mut g, P1, move |r| {
        if r.kind == "priority" && !sent {
            sent = true;
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        None
    });
    assert!(!cast::cast_card(&mut g, P0, c, "gy", Ctx::default()).unwrap(), "exiled before resolution");
    assert!(g.player(P1).gy.contains(&trap), "the response resolved; {:?}", h.asked());
    assert_eq!(g.player(P0).exile.iter().filter(|&&x| x == c).count(), 1);
    assert!(!g.player(P0).gy.contains(&c));
}

#[test]
fn hexing_squelcher_protects_flashback_against_a_held_counterspell() {
    let mut g = game();
    let c = grave(&mut g, P0, "Dark Ritual");
    perm(&mut g, P0, SNAP);
    perm(&mut g, P0, "Hexing Squelcher");
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    let mut sent = false;
    let h = person(&mut g, P1, move |r| {
        if r.kind == "priority" && !sent {
            sent = true;
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        None
    });
    assert!(cast::cast_card(&mut g, P0, c, "gy", Ctx::default()).unwrap());
    assert!(g.player(P0).exile.contains(&c));
    assert!(g.player(P1).hand.contains(&card(&g, "Counterspell")));
    // Uncounterable spells may still be targeted; the ordinary pass path must also terminate.
    assert!(h.asked().len() < 20);
}
