//! Independent Oracle/CR probes. Ignored tests retain the correct expectation and reproduce reported bugs.
//! CR references: 113.7a, 603.3d, 603.6a, 608.2b, 611.3b, 704.5j, 707.2.
//! AI target-policy and priority expectations are from section 5 of the supplied build spec.
mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::mana::{can_pay_spell, cost_of, pay_spell};
use sim_core::engine::pool::Kind;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{life, stack, zones};
use sim_core::hooks::{Call, Event, Opt};
use sim_core::impls::karn_gilded_cards as rk;
use sim_core::state::{CopyExc, Ctx, DataKey, Step, Val};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const KING: &str = "Reaper King";
const TILLER: &str = "Dread Tiller";
const REAPER: &str = "The Reaper, King No More";
const KARN: &str = "Karn, Gilded Guardian";
const ORACLE: &str = "Thassa's Oracle";

fn game(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "thraximundar"]);
    // These are position tests, not deck simulations; keep the requested loose interaction profile.
    g.settings = Arc::new(sim_core::settings::Settings::new(
        sim_core::settings::Profile::Loose,
        sim_core::settings::AiMode::Adaptive,
        1.0,
    ));
    for p in &mut g.players {
        p.hand.clear();
    }
    g.step = Step::Main1;
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn scarecrow(g: &mut Game, p: PlayerId) -> PermId {
    // A card-backed 2/2 token with its creature type replaced, exercising the copy-entry path separately
    // from vanilla token creation. No artifact or legendary type, and no triggered ability of its own.
    let c = card(g, "Glory Seeker");
    zones::enter_token_copy_with(g, p, c, Some(CopyExc { only_subtype: Some("scarecrow"), ..Default::default() }))
        .unwrap()
        .unwrap()
}

fn float(g: &mut Game, c: char, n: u32) {
    g.player_mut(P0).mana.add(Kind::of_letter(c), n);
}

fn options(g: &mut Game, pod: PermId) -> Vec<Opt> {
    let f = g.registry.get(g.perm(pod).card()).unwrap().options.unwrap();
    f(g, pod, P0, Some(true)).unwrap()
}

fn activate(g: &mut Game, pod: PermId) {
    let opts = options(g, pod);
    assert_eq!(opts.len(), 1, "expected a Pod activation");
    assert!(sim_core::ai::act::perform(g, P0, opts[0].act.as_ref().unwrap()).unwrap());
}

fn oracle_position(fodder: &str, rest: &[&str]) -> (Game, PermId) {
    let mut g = game("tymna_thrasios"); // exercise the changed Pod in another deck
    let pod = perm(&mut g, P0, "Birthing Pod");
    perm(&mut g, P0, fodder);
    lands(&mut g, P0, "Forest", 2, false);
    let lib = std::iter::once(ORACLE).chain(rest.iter().copied()).map(|n| card(&g, n)).collect();
    g.player_mut(P0).library = lib;
    (g, pod)
}

#[test]
fn every_colour_subset_can_pay_exactly_with_floating_mana() {
    // All 32 subsets, including the previously untested two-colour case; CR 107.4e.
    for mask in 0u32..32 {
        let mut g = game("karn_gilded");
        for (i, c) in "WUBRG".chars().enumerate() {
            if mask >> i & 1 != 0 {
                float(&mut g, c, 1);
            }
        }
        float(&mut g, 'C', 2 * (5 - mask.count_ones()));
        let c = hand(&mut g, P0, &[KING])[0];
        let (generic, pips) = cost_of(&g, P0, c);
        assert_eq!(generic + pips.len() as u32, 10 - mask.count_ones(), "mask {mask}");
        assert!(can_pay_spell(&g, P0, c, generic, &pips, false), "mask {mask}");
        assert!(pay_spell(&mut g, P0, c, generic, &pips, false).unwrap());
        assert!(cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap(), "mask {mask}");
        assert_eq!(g.player(P0).mana.total(), 0, "mask {mask}: payment must consume the pool");
    }
}

#[test]
fn generic_tax_is_reduced_without_removing_a_coloured_symbol() {
    let mut g = game("karn_gilded");
    perm(&mut g, P1, "Grand Arbiter Augustin IV");
    perm(&mut g, P0, "The Fire Crystal");
    for c in "WUBRG".chars() {
        float(&mut g, c, 1);
    }
    let c = hand(&mut g, P0, &[KING])[0];
    let (generic, pips) = cost_of(&g, P0, c);
    assert_eq!((generic, pips.len()), (0, 5));
    assert!(pay_spell(&mut g, P0, c, generic, &pips, false).unwrap());
    assert!(cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
    assert_eq!(g.player(P0).mana.total(), 0);
}

#[test]
fn noncommander_cannot_be_cast_from_command_zone() {
    let mut g = game("karn_gilded");
    let c = card(&g, KING);
    pool(&mut g, P0, &[('C', 20)]);
    assert!(sim_core::human::legal::check_cast(&mut g, P0, c, "cmd").is_some());
    assert!(!has_perm(&g, P0, KING));
}

#[test]
fn creature_in_graveyard_needs_permission_to_be_cast() {
    let mut g = game("karn_gilded");
    let c = card(&g, KING);
    g.player_mut(P0).gy.push(c);
    pool(&mut g, P0, &[('C', 20)]);
    assert!(sim_core::human::legal::check_cast_gy(&g, P0, c).is_some());
    assert!(g.player(P0).gy.contains(&c));
}

#[test]
fn token_scarecrow_triggers_and_gets_anthem_but_opponents_token_does_neither() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    let theirs = scarecrow(&mut g, P1);
    assert!(on(&g, target));
    assert_eq!((epow(&g, theirs), etgh(&g, theirs)), (2, 2));
    let mine = scarecrow(&mut g, P0);
    assert_eq!([target, theirs].iter().filter(|&&m| !on(&g, m)).count(), 1, "one opposing permanent was destroyed");
    assert_eq!((epow(&g, mine), etgh(&g, mine)), (3, 3));
    life::check_state(&mut g).unwrap();
    zones::die(&mut g, king, "destroy").unwrap();
    assert_eq!((epow(&g, mine), etgh(&g, mine)), (2, 2));
}

#[test]
fn panharmonicon_doubles_token_entries_and_the_bonus() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    let a = perm(&mut g, P1, "Sol Ring");
    let b = perm(&mut g, P1, "Mind Stone");
    let before = rk::reaper_king_bonus(&g, P0, card(&g, TILLER));
    perm(&mut g, P0, "Panharmonicon");
    assert_eq!(rk::reaper_king_bonus(&g, P0, card(&g, TILLER)), 2.0 * before);
    scarecrow(&mut g, P0);
    assert!(!on(&g, a) && !on(&g, b), "artifact or creature entries trigger an additional time");
}

#[test]
fn norn_doubles_a_nonartifact_scarecrow_token() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    perm(&mut g, P0, "Elesh Norn, Mother of Machines");
    let a = perm(&mut g, P1, "Sol Ring");
    let b = perm(&mut g, P1, "Mind Stone");
    scarecrow(&mut g, P0);
    assert!(!on(&g, a) && !on(&g, b));
}

#[test]
fn gandalf_does_not_double_a_nonartifact_nonlegendary_scarecrow_token() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    perm(&mut g, P0, "Gandalf the White");
    let a = perm(&mut g, P1, "Sol Ring");
    let b = perm(&mut g, P1, "Mind Stone");
    scarecrow(&mut g, P0);
    assert_eq!([a, b].iter().filter(|&&m| !on(&g, m)).count(), 1);
}

#[test]
fn ability_queued_before_legend_rule_survives_its_real_sources_death() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(king).tapped = true;
    let copy = zones::token_copy_of(&mut g, P0, king, &[]).unwrap()[0];
    assert!(!on(&g, king) && on(&g, copy), "the untapped persistent copy is kept");
    assert!(!on(&g, target), "CR 113.7a: the dead real King's trigger still resolves");
}

#[test]
fn queued_trigger_clones_independently_and_survives_source_removal() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    g.resolving = 1;
    scarecrow(&mut g, P0);
    assert!(!g.trig_queue.is_empty());
    g.resolving = 0;
    let mut branch = g.clone();
    zones::die(&mut branch, king, "destroy").unwrap();
    stack::flush_triggers(&mut branch).unwrap();
    assert!(!on(&branch, target));
    assert!(on(&g, target) && on(&g, king), "look-ahead must not mutate the original");
    stack::flush_triggers(&mut g).unwrap();
    assert!(!on(&g, target));
    assert!(g.trig_queue.is_empty() && branch.trig_queue.is_empty());
}

#[test]
fn spark_double_copy_is_nonlegendary_and_both_anthems_apply() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    let double = perm(&mut g, P0, "Spark Double");
    assert!(on(&g, king) && on(&g, double));
    assert_eq!(&*g.perm(double).name, KING);
    assert!(!on(&g, target));
    assert_eq!((epow(&g, king), etgh(&g, king)), (7, 7));
    assert_eq!((epow(&g, double), etgh(&g, double)), (8, 8)); // the additional counter and the other lord
    let next = perm(&mut g, P1, "Mind Stone");
    let next2 = perm(&mut g, P1, "Sol Ring");
    let tok = scarecrow(&mut g, P0);
    assert!(!on(&g, next) && !on(&g, next2));
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (4, 4));
    zones::die(&mut g, double, "destroy").unwrap();
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (3, 3));
}

#[test]
fn real_legends_without_a_mirror_keep_the_same_untapped_choice() {
    for name in [KARN, "Gandalf the White"] {
        let mut g = game("karn_gilded");
        let first = perm(&mut g, P0, name);
        g.perm_mut(first).tapped = true;
        let second = perm(&mut g, P0, name);
        life::check_state(&mut g).unwrap();
        assert!(!on(&g, first) && on(&g, second), "{name}");
    }
}

#[test]
fn mirror_of_an_unrelated_legend_also_keeps_the_persistent_card() {
    let mut g = game("karn_gilded");
    perm(&mut g, P1, "Gandalf the White");
    let mirror = perm(&mut g, P0, "Cursed Mirror");
    assert_eq!(&*g.perm(mirror).name, "Gandalf the White");
    assert!(g.perm(mirror).exc.revert_to.is_some());
    let real = perm(&mut g, P0, "Gandalf the White");
    life::check_state(&mut g).unwrap();
    assert!(on(&g, real) && !on(&g, mirror));
    assert!(g.player(P0).gy.contains(&card(&g, "Cursed Mirror")));
    assert!(!g.player(P0).gy.contains(&card(&g, "Gandalf the White")));
}

#[test]
fn fire_crystal_copy_leaving_does_not_remove_the_real_kings_anthem() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    let tok = scarecrow(&mut g, P0);
    assert!(!on(&g, target));
    perm(&mut g, P1, "Sol Ring");
    let copy = zones::token_copy_of(&mut g, P0, king, &[(DataKey::CopySac, Val::Player(P0))]).unwrap()[0];
    assert!(on(&g, king) && !on(&g, copy));
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (3, 3));
}

#[test]
fn destruction_can_target_a_planeswalker() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    let walker = perm(&mut g, P1, "Karn Liberated");
    scarecrow(&mut g, P0);
    assert!(!on(&g, walker));
    assert!(g.player(P1).gy.contains(&card(&g, "Karn Liberated")));
}

#[test]
fn ai_does_not_destroy_its_own_card_when_a_different_opponents_land_is_legal() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    // The leading opponent has no legal target; another opponent still has a land.
    let protected = perm(&mut g, P1, "Blightsteel Colossus");
    g.perm_mut(protected).eot_kw.push("shroud");
    let land = lands(&mut g, P2, "Forest", 1, false)[0];
    let ours = scarecrow(&mut g, P0);
    assert!(!on(&g, land), "search every opponent before own-side fallback");
    assert!(on(&g, ours) && on(&g, king));
}

#[test]
fn ai_uses_a_harmless_indestructible_opponent_before_destroying_its_own_card() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    let theirs = perm(&mut g, P1, "Blightsteel Colossus");
    let ours = scarecrow(&mut g, P0);
    assert!(on(&g, ours), "mandatory target: an indestructible opponent is legal and harmless");
    assert!(on(&g, theirs));
}

#[test]
fn human_can_choose_the_entering_scarecrow_and_is_asked_once() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.prompt.contains("destroy which permanent") {
            Answer::Pick(r.choices.iter().position(|c| c.contains("Glory Seeker")).unwrap())
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(P0, h.clone());
    let tok = scarecrow(&mut g, P0);
    assert!(!on(&g, tok) && on(&g, king));
    assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("destroy which permanent")).count(), 1);
}

#[test]
fn no_legal_target_does_not_prompt_or_panic() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    g.perm_mut(king).eot_kw.push("shroud");
    let h = Arc::new(ScriptHuman::from_fn(|_| panic!("no legal target: no prompt")));
    g.humans.add(P0, h);
    // Make the entrant and its shroud before flushing its trigger.
    g.resolving = 1;
    let tok = scarecrow(&mut g, P0);
    g.perm_mut(tok).eot_kw.push("shroud");
    g.resolving = 0;
    stack::flush_triggers(&mut g).unwrap();
    assert!(on(&g, king) && on(&g, tok));
}

#[test]
fn blink_without_a_king_is_unchanged_by_an_opponents_king() {
    let mut g = game("karn_gilded");
    let tiller = perm(&mut g, P0, TILLER);
    let before = sim_core::impls::t2::blink_value(&g, P0, tiller);
    let copy_before = rk::copy_value(&g, P0, tiller, tiller, true);
    perm(&mut g, P1, KING);
    assert_eq!(sim_core::impls::t2::blink_value(&g, P0, tiller), before);
    assert_eq!(rk::copy_value(&g, P0, tiller, tiller, true), copy_before);
}

#[test]
fn pod_finds_a_winning_oracle_at_the_exact_post_search_boundary() {
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island", "Swamp"]);
    // Oracle is removed from the library: two cards remain, and devotion is two.
    assert!(rk::pod_target_ok(&g, P0, card(&g, ORACLE)), "the search removes Oracle before its trigger");
    activate(&mut g, pod);
    assert!(g.over && g.winner == Some(P0));
}

#[test]
fn pod_guard_subtracts_devotion_of_the_sacrificed_creature() {
    let (mut g, pod) = oracle_position("Faerie Seer", &["Island", "Swamp", "Mountain"]);
    // Seer's U disappears; the Oracle leaves three cards and has devotion only two.
    assert!(options(&mut g, pod).is_empty(), "do not spend the Oracle on a nonwinning trigger");
}

#[test]
fn pod_does_not_fetch_oracle_to_win_with_a_response_cast_consultation() {
    // named limit: the AI does not cast Demonic Consultation in response to a Pod fetch, so the line is not offered
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island", "Swamp", "Mountain", "Plains"]);
    lands(&mut g, P0, "Swamp", 1, false);
    hand(&mut g, P0, &["Demonic Consultation"]);
    assert!(options(&mut g, pod).is_empty(), "no Oracle fetch that needs a response-cast exile spell");
}

#[test]
fn pod_does_not_fetch_oracle_to_win_with_a_response_cast_tainted_pact() {
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island", "Swamp", "Mountain", "Plains"]);
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Tainted Pact"]);
    assert!(options(&mut g, pod).is_empty(), "no Oracle fetch that needs a response-cast exile spell");
}

#[test]
fn pod_guard_does_not_assume_pact_can_exile_duplicate_names() {
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island", "Island", "Island", "Island", "Island"]);
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Tainted Pact"]);
    assert!(options(&mut g, pod).is_empty(), "Pact stops at the second Island, leaving three cards > devotion two");
}

#[test]
fn pod_with_no_fetch_leaves_every_resource_untouched() {
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island", "Swamp", "Mountain"]);
    g.player_mut(P0).library = vec![card(&g, "Forest")];
    let fodder = perms_named(&g, P0, "Esper Sentinel")[0];
    assert!(options(&mut g, pod).is_empty());
    assert!(on(&g, fodder) && !g.perm(pod).tapped);
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn pod_cannot_activate_twice_without_untapping() {
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island"]);
    activate(&mut g, pod);
    assert!(g.perm(pod).tapped);
    assert!(options(&mut g, pod).is_empty());
}

#[test]
fn vanilla_scarecrow_token_creation_fires_the_destroy_trigger() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    let tok = zones::make_tokens(&mut g, P0, zones::Tokens { types: vec!["scarecrow"], ..zones::Tokens::new(1, 2) })
        .unwrap()[0];
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (3, 3), "the token is a Scarecrow");
    assert!(!on(&g, target), "CR 603.6a: a created token enters the battlefield too");
}

#[test]
fn anthem_layers_with_counters_on_a_vanilla_scarecrow_token() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let tok = zones::make_tokens(&mut g, P0, zones::Tokens { types: vec!["scarecrow"], ..zones::Tokens::new(1, 2) })
        .unwrap()[0];
    g.perm_mut(tok).plus = 2;
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (5, 5));
    zones::die(&mut g, king, "destroy").unwrap();
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (4, 4));
}

#[test]
fn blink_a_scarecrow_through_restoration_angel_and_closet() {
    for blinker in ["Restoration Angel", "Conjurer's Closet"] {
        let mut g = game("karn_gilded");
        let tiller = perm(&mut g, P0, TILLER);
        perm(&mut g, P0, KING);
        let target = perm(&mut g, P1, "Sol Ring");
        let blinker_id = perm(&mut g, P0, blinker);
        if blinker == "Conjurer's Closet" {
            g.step = Step::End;
            sim_core::engine::hooks::run_hook(&mut g, blinker_id, Event::EndStep, &Call::Player { p: P0 }).unwrap();
        }
        assert!(!on(&g, tiller), "{blinker} should exile the original object");
        assert_eq!(perms_named(&g, P0, TILLER).len(), 1);
        assert!(!on(&g, target), "{blinker} returns a Scarecrow, triggering King");
    }
}

#[test]
fn reaper_copy_legend_rule_runs_and_only_one_entry_destroy_occurs() {
    let mut g = game("karn_gilded");
    let reaper = perm(&mut g, P0, REAPER);
    perm(&mut g, P0, KING);
    let a = perm(&mut g, P1, "Sol Ring");
    let b = perm(&mut g, P1, "Mind Stone");
    g.perm_mut(reaper).tapped = true;
    let copy = zones::token_copy_of(&mut g, P0, reaper, &[(DataKey::CopySac, Val::Player(P0))]).unwrap()[0];
    assert!(on(&g, reaper) && !on(&g, copy));
    assert_eq!([a, b].iter().filter(|&&m| !on(&g, m)).count(), 1);
}

#[test]
fn priority_row_is_81_before_karn_and_64_after_he_enters() {
    let mut g = game("karn_gilded");
    let c = card(&g, KING);
    assert_eq!(sim_core::ai::plan_data::rule_prio(&g, P0, c), Some(81));
    let karn = perm(&mut g, P0, KARN);
    assert_eq!(sim_core::ai::plan_data::rule_prio(&g, P0, c), Some(64));
    zones::die(&mut g, karn, "destroy").unwrap();
    assert_eq!(sim_core::ai::plan_data::rule_prio(&g, P0, c), Some(81));
}

#[test]
fn gandalf_allows_a_person_to_cast_king_on_an_opponents_turn() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, "Gandalf the White");
    let c = hand(&mut g, P0, &[KING])[0];
    seat(&mut g, P0, vec![]);
    pool(&mut g, P0, &[('W', 1), ('U', 1), ('B', 1), ('R', 1), ('G', 1)]);
    g.active = Some(P1);
    g.step = Step::End;
    assert!(sim_core::human::legal::check_cast(&mut g, P0, c, "hand").is_none());
    assert!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap().is_none());
    assert!(has_perm(&g, P0, KING));
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn human_may_choose_an_indestructible_or_warded_land() {
    for land_name in ["Darksteel Citadel", "Gaea's Cradle"] {
        let mut g = game("karn_gilded");
        perm(&mut g, P0, KING);
        let land = lands(&mut g, P1, land_name, 1, false)[0];
        if land_name == "Gaea's Cradle" {
            perm(&mut g, P1, "Gold-Forged Thopteryx");
        }
        pool(&mut g, P0, &[('C', 2)]);
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if r.prompt.contains("destroy which permanent") {
                Answer::Pick(r.choices.iter().position(|s| s.contains(land_name)).unwrap())
            } else if r.prompt.contains("ward") {
                Answer::Yes
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        }));
        g.humans.add(P0, h);
        scarecrow(&mut g, P0);
        assert_eq!(on(&g, land), land_name == "Darksteel Citadel", "{land_name}");
        if land_name == "Gaea's Cradle" {
            assert_eq!(pool_total(&g, P0), 0, "ward payment also applies to a land");
        }
    }
}

#[test]
fn own_side_fallback_can_destroy_king_itself_while_keeping_karn() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let karn = perm(&mut g, P0, KARN);
    // The entrant has shroud by the time its queued trigger is put on the stack.
    g.resolving = 1;
    let tok = scarecrow(&mut g, P0);
    g.perm_mut(tok).eot_kw.push("shroud");
    g.resolving = 0;
    stack::flush_triggers(&mut g).unwrap();
    assert!(!on(&g, king) && on(&g, karn) && on(&g, tok));
    assert_eq!((epow(&g, tok), etgh(&g, tok)), (2, 2));
}

#[test]
fn source_exiled_in_response_still_destroys_the_chosen_target() {
    let mut g = game("karn_gilded");
    let king = perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    hand(&mut g, P1, &["Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 1)]);
    let mut cast = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" && !cast {
            cast = true;
            Answer::Action(json!({"do": "cast", "card": 0}))
        } else if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|s| s.contains(KING)).expect("King is a target"))
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(P1, h);
    scarecrow(&mut g, P0);
    assert!(!on(&g, king), "the response actually exiled the source");
    assert!(!on(&g, target), "CR 113.7a: its already triggered ability survives");
}

struct InspectTarget(Arc<AtomicUsize>);
impl Human for InspectTarget {
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}

    fn live(&self) -> bool {
        true
    }

    fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            let trigger = g.stack.iter().find(|s| s.zone == "trigger" && s.card == Some(card(g, KING)));
            if let Some(trigger) = trigger {
                self.0.fetch_add(1, Ordering::Relaxed);
                assert!(trigger.ctx.target.is_some(), "CR 603.3d: opponents must see the chosen destroy target");
            }
        }
        Answer::Action(json!({"do": "pass"}))
    }
}

#[test]
#[ignore = "BUG: Reaper King's selected target is absent from its stack context, hiding it from responses and redirects"]
fn destroy_trigger_exposes_its_target_before_opponents_respond() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    perm(&mut g, P1, "Sol Ring");
    hand(&mut g, P1, &["Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 1)]);
    let observed = Arc::new(AtomicUsize::new(0));
    g.humans.add(P1, Arc::new(InspectTarget(observed.clone())));
    scarecrow(&mut g, P0);
    assert!(observed.load(Ordering::Relaxed) > 0, "actually inspected a King response window");
}

#[test]
#[ignore = "BUG: named limit 2; Living Death returns creatures sequentially, so King misses the simultaneous Scarecrow"]
fn simultaneous_living_death_return_sees_a_scarecrow_entering_with_king() {
    let mut g = game("karn_gilded");
    g.player_mut(P0).gy = vec![card(&g, TILLER), card(&g, KING)];
    let target = lands(&mut g, P1, "Forest", 1, false)[0];
    let c = hand(&mut g, P0, &["Living Death"])[0];
    float(&mut g, 'B', 5);
    let (generic, pips) = cost_of(&g, P0, c);
    assert!(pay_spell(&mut g, P0, c, generic, &pips, false).unwrap());
    assert!(cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
    assert!(has_perm(&g, P0, KING) && has_perm(&g, P0, TILLER));
    assert!(!on(&g, target), "CR 603.6a: newcomers see the other simultaneous entrants");
}

#[test]
fn pod_sacrificing_a_scarecrow_for_another_triggers_only_for_the_entry() {
    let mut g = game("karn_gilded");
    let pod = perm(&mut g, P0, "Birthing Pod");
    let fodder = perm(&mut g, P0, "Gold-Forged Thopteryx");
    perm(&mut g, P0, "Maskwood Nexus"); // all creatures are Scarecrows, including the fetched ones
    perm(&mut g, P0, KING);
    let targets: Vec<_> = ["Sol Ring", "Mind Stone", "Sol Ring"].map(|n| perm(&mut g, P1, n)).to_vec();
    lands(&mut g, P0, "Forest", 4, false);
    g.player_mut(P0).library = vec![card(&g, TILLER)];
    activate(&mut g, pod);
    assert!(!on(&g, fodder));
    assert_eq!(targets.iter().filter(|&&m| !on(&g, m)).count(), 1);
    assert!(options(&mut g, pod).is_empty(), "the tap cost prevents another activation");
    assert!(has_perm(&g, P0, TILLER));
}

#[test]
#[ignore = "BUG: known Pod limit; activation only pays G and never offers the legal two-life Phyrexian payment"]
fn pod_can_pay_phyrexian_activation_with_life_and_one_colourless_mana() {
    let (mut g, pod) = oracle_position("Esper Sentinel", &["Island"]);
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = true;
    }
    float(&mut g, 'C', 1);
    let life = g.player(P0).life;
    activate(&mut g, pod);
    assert_eq!(g.player(P0).life, life - 2, "Pod's {{G/P}} allows paying two life");
    assert!(g.over && g.winner == Some(P0));
}

#[test]
#[ignore = "BUG: queued King hook rechecks the entrant's current controller instead of its controller at entry"]
fn queued_trigger_remembers_who_controlled_the_scarecrow_when_it_entered() {
    let mut g = game("karn_gilded");
    perm(&mut g, P0, KING);
    let target = perm(&mut g, P1, "Sol Ring");
    g.resolving = 1;
    let entrant = scarecrow(&mut g, P0);
    assert!(!g.trig_queue.is_empty(), "entry really queued a trigger");
    assert!(sim_core::engine::control::gain_control(
        &mut g,
        P1,
        entrant,
        sim_core::engine::control::Duration::Permanent,
    ));
    g.resolving = 0;
    stack::flush_triggers(&mut g).unwrap();
    assert!(!on(&g, target), "no intervening if: changing the entrant's controller cannot erase the trigger");
}
