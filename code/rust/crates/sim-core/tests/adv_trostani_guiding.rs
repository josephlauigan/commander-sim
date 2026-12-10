//! Independent adversarial tests of 431c6d8d. Numbers follow the local Oracle
//! text: a 1/0 enters with X counters, then may remove one to put one on each
//! other creature its controller controls. Spell copies retain X (CR 707.10);
//! copies of battlefield permanents do not copy counters (CR 707.2).
mod play_common;
use play_common::*;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::stack::{abilities_answered, flush_triggers};
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::zones::{self, Enter};
use sim_core::engine::{cast, life, repl};
use sim_core::flow::Stop;
use sim_core::hooks::{Action, Call, Event, SlotClass};
use sim_core::ids::CardId;
use sim_core::state::{Ctx, DataKey, Val};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const HYDRA: &str = "Guiding Hydra";

fn tbl(responses: bool) -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    if responses {
        perm(&mut g, P1, "Azorius Guildmage");
        assert!(abilities_answered(&g, None));
    }
    g
}

fn hydra(g: &mut Game, x: i32) -> PermId {
    let c = take(g, P0, HYDRA);
    zones::enter(g, P0, c, Enter { x, was_cast: true, sick: false, ..Default::default() }).unwrap()
}

fn combat(g: &mut Game, p: PlayerId) {
    fire_trigger(g, Event::EachCombat, Call::Player { p }).unwrap();
    flush_triggers(g).unwrap();
    life::check_state(g).unwrap();
}

// Call only the Hydra's hook when another card has its own beginning-of-combat
// trigger: this isolates its placement from that separate ability.
fn only_hydra(g: &mut Game, src: PermId) {
    let f = g.registry.get(g.perm(src).cd.unwrap()).unwrap().each_combat.unwrap();
    f(g, src, P0).unwrap();
    flush_triggers(g).unwrap();
    life::check_state(g).unwrap();
}

fn person(g: &mut Game, yes: bool) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(if yes { 0 } else { 1 }) }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    h
}

fn questions(h: &ScriptHuman) -> Vec<Request> {
    h.asked().into_iter().filter(|r| r.kind != "priority" && r.prompt.starts_with(HYDRA)).collect()
}

// A real response through practice priority, never a direct removal pretending
// to be a response. The source is created before seating this controller.
fn respond(g: &mut Game, p: PlayerId, spell: &str, target: &'static str) -> Arc<ScriptHuman> {
    hand(g, p, &[spell]);
    pool(g, p, &[('W', 3), ('B', 2), ('C', 2)]);
    let mut used = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !used {
                used = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else if r.prompt.starts_with(HYDRA) {
            Answer::Pick(0)
        } else if r.prompt.contains("choose X") {
            Answer::Pick(r.choices.iter().position(|s| s == "X = 2").expect("X=2 offered"))
        } else if r.prompt.contains("with mana or life") {
            Answer::Pick(0) // black mana was supplied for the Phyrexian payment
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(
                r.choices
                    .iter()
                    .position(|s| s.contains(target))
                    .unwrap_or_else(|| panic!("response target {target:?}: {} {:?} ({})", r.prompt, r.choices, r.kind)),
            )
        }
    }));
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    h
}

fn inventory(g: &Game) -> BTreeMap<CardId, usize> {
    let mut counts = BTreeMap::new();
    for p in &g.players {
        for &c in p.library.iter().chain(&p.hand).chain(&p.gy).chain(&p.exile) {
            *counts.entry(c).or_default() += 1;
        }
        for &m in p.perms.iter().chain(&p.lands) {
            let x = g.perm(m);
            if x.on_bf && !x.token {
                *counts.entry(x.phys.or(x.cd).unwrap()).or_default() += 1;
            }
        }
    }
    counts
}

fn game_hash(g: &Game) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{:?}", (&g.players, &g.perms, &g.stack, &g.trig_queue, &g.rng, g.bf_ver)).hash(&mut h);
    h.finish()
}

#[test]
fn entry_x_boundaries_and_inventory() {
    for x in [0, 1, 2, 5, 37, 999_999] {
        let mut g = tbl(false);
        let before = inventory(&g);
        let src = hydra(&mut g, x);
        life::check_state(&mut g).unwrap();
        assert_eq!(g.perm(src).plus, x, "X={x}");
        assert_eq!(g.perm(src).on_bf, x > 0, "1/0 with X={x}");
        if x > 0 {
            assert_eq!((epow(&g, src), etgh(&g, src)), (x + 1, x));
        }
        assert_eq!(inventory(&g), before, "X={x}");
    }
}

#[test]
fn put_onto_battlefield_does_not_reuse_last_spells_x() {
    let mut g = tbl(false);
    g.last_x = 17;
    let before = inventory(&g);
    let src = perm(&mut g, P0, HYDRA);
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(src).on_bf);
    assert_eq!(g.perm(src).plus, 0);
    assert_eq!(inventory(&g), before);
}

#[test]
fn copied_spell_keeps_x_and_is_one_token_even_under_doubling_season() {
    for doubled in [false, true] {
        let mut g = tbl(false);
        if doubled {
            perm(&mut g, P0, "Doubling Season");
        }
        let before = inventory(&g);
        let c = card(&g, HYDRA);
        cast::copy_spell(&mut g, P0, c, Some(&Ctx { x: 3, ..Default::default() }), false).unwrap();
        life::check_state(&mut g).unwrap();
        let copies = perms_named(&g, P0, HYDRA);
        assert_eq!(copies.len(), 1, "a spell-copy token is not created by an effect");
        assert!(g.perm(copies[0]).token);
        assert_eq!(g.perm(copies[0]).plus, if doubled { 6 } else { 3 });
        assert_eq!(inventory(&g), before);
    }
}

#[test]
fn permanent_copy_and_blink_do_not_retain_x_or_counters() {
    let mut g = tbl(false);
    let src = hydra(&mut g, 4);
    let before = inventory(&g);
    assert!(zones::token_copy_of(&mut g, P0, src, &[]).unwrap().is_empty());
    assert_eq!(g.perm(src).plus, 4);
    assert_eq!(inventory(&g), before);
    sim_core::human::cards::blink(&mut g, P0, src).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!has_perm(&g, P0, HYDRA), "returned as a 1/0, not with the old X");
    assert_eq!(inventory(&g), before);
}

#[test]
fn clone_style_entry_copies_the_printed_one_zero() {
    let mut g = tbl(false);
    hydra(&mut g, 4);
    let clone = perm(&mut g, P0, "Phyrexian Metamorph");
    life::check_state(&mut g).unwrap();
    assert_eq!(g.perm(clone).name, HYDRA, "the only eligible copy is the Hydra");
    assert_eq!(g.perm(clone).plus, 0);
    assert!(!g.perm(clone).on_bf);
}

#[test]
fn entry_replacements_are_not_enter_triggers() {
    for responses in [false, true] {
        for (name, expected) in [
            ("Doubling Season", 6),
            ("Branching Evolution", 6),
            ("Hardened Scales", 4),
            ("Conclave Mentor", 4),
            ("Innkeeper's Talent", 6),
        ] {
            let mut g = tbl(responses);
            let effect = perm(&mut g, P0, name);
            if name == "Innkeeper's Talent" {
                g.perm_mut(effect).data.set(DataKey::Level, Val::Int(3));
            }
            perm(&mut g, P1, "Hushbringer");
            let src = hydra(&mut g, 3);
            assert_eq!(g.perm(src).plus, expected, "{name}, responses={responses}");
        }
    }
}

#[test]
fn solemnity_prevents_entry_counters_and_the_one_zero_dies() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        perm(&mut g, P1, "Solemnity");
        let src = hydra(&mut g, 20);
        life::check_state(&mut g).unwrap();
        assert_eq!(g.perm(src).plus, 0);
        assert!(!g.perm(src).on_bf);
    }
}

#[test]
fn opponents_vorinclex_halves_entry_and_each_recipient_separately() {
    let mut g = tbl(false);
    perm(&mut g, P1, "Vorinclex, Monstrous Raider");
    let src = hydra(&mut g, 5);
    assert_eq!(g.perm(src).plus, 2);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    person(&mut g, true);
    combat(&mut g, P0);
    assert_eq!((g.perm(src).plus, g.perm(a).plus, g.perm(b).plus), (1, 0, 0));
}

#[test]
fn trostani_reads_modified_entry_toughness_in_both_stack_paths() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        perm(&mut g, P0, "Trostani, Selesnya's Voice");
        perm(&mut g, P0, "Doubling Season");
        let before = g.player(P0).life;
        hydra(&mut g, 3);
        assert_eq!(g.player(P0).life, before + 6);
    }
}

#[test]
fn trigger_filters_phased_opponents_noncreatures_and_counts_animated_land() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        let src = hydra(&mut g, 4);
        let a = token(&mut g, P0, 2);
        let phased = token(&mut g, P0, 2);
        g.perm_mut(phased).phased = true;
        let theirs = token(&mut g, P1, 2);
        let rock = perm(&mut g, P0, "Sol Ring");
        let land = lands(&mut g, P0, "Forest", 1, false)[0];
        let animated = sim_core::impls::lands::animate(&mut g, P0, land, 2, 2, &[], false);
        assert!(g.is_creature(animated));
        combat(&mut g, P0);
        assert_eq!(g.perm(src).plus, 3);
        assert_eq!((g.perm(a).plus, g.perm(animated).plus), (1, 1));
        assert_eq!((g.perm(phased).plus, g.perm(theirs).plus, g.perm(rock).plus), (0, 0, 0));
    }
}

#[test]
fn each_extra_combat_is_separate_and_opponents_turn_never_triggers() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        let src = hydra(&mut g, 4);
        let a = token(&mut g, P0, 2);
        let b = token(&mut g, P0, 2);
        g.active = Some(P1);
        combat(&mut g, P1);
        combat(&mut g, P0); // even a mismatched event must not run on the wrong turn
        assert_eq!(g.perm(src).plus, 4);
        g.active = Some(P0);
        for _ in 0..4 {
            combat(&mut g, P0);
        }
        assert_eq!((g.perm(src).plus, g.perm(a).plus, g.perm(b).plus), (1, 3, 3));
    }
}

#[test]
fn each_recipient_gets_a_separate_replaced_placement() {
    for responses in [false, true] {
        for (name, expected) in [
            ("Doubling Season", 2),
            ("Branching Evolution", 2),
            ("Hardened Scales", 2),
            ("Conclave Mentor", 2),
            ("Innkeeper's Talent", 2),
        ] {
            let mut g = tbl(responses);
            let src = hydra(&mut g, 4);
            let a = token(&mut g, P0, 4);
            let b = token(&mut g, P0, 4);
            g.perm_mut(b).plus = -2; // one new +1 counter cancels one -1 counter
            let effect = perm(&mut g, P0, name);
            if name == "Innkeeper's Talent" {
                g.perm_mut(effect).data.set(DataKey::Level, Val::Int(3));
            }
            only_hydra(&mut g, src);
            assert_eq!(g.perm(src).plus, 3, "{name}: removal is never doubled");
            assert_eq!(g.perm(a).plus, expected, "{name}");
            assert_eq!(g.perm(b).plus, -2 + expected, "{name}: counter cancellation");
            if name == "Conclave Mentor" {
                assert_eq!(g.perm(effect).plus, 2, "its own replacement applies to it too");
            }
        }
    }
}

#[test]
fn combined_replacements_apply_to_every_creature_in_the_best_legal_order() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 4);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    for name in ["Doubling Season", "Branching Evolution", "Hardened Scales", "Conclave Mentor"] {
        perm(&mut g, P0, name);
    }
    combat(&mut g, P0);
    // (one counter + one from each additive replacement) * 2 * 2 = 12
    assert_eq!((g.perm(src).plus, g.perm(a).plus, g.perm(b).plus), (3, 12, 12));
}

#[test]
fn scourge_grows_once_per_non_hydra_placement_not_per_counter_or_hydra() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        let c = take(&mut g, P0, "Wildwood Scourge");
        let scourge = zones::enter(&mut g, P0, c, Enter { x: 2, ..Default::default() }).unwrap();
        let src = hydra(&mut g, 4);
        let other_hydra = hydra(&mut g, 1);
        g.perm_mut(other_hydra).neutered = true; // recipient, no second combat ability
        let a = token(&mut g, P0, 2);
        let b = token(&mut g, P0, 2);
        perm(&mut g, P0, "Doubling Season");
        let before = g.perm(scourge).plus;
        only_hydra(&mut g, src);
        assert_eq!(g.perm(src).plus, 3);
        assert_eq!(g.perm(other_hydra).plus, 3);
        assert_eq!((g.perm(a).plus, g.perm(b).plus), (2, 2));
        assert_eq!(g.perm(scourge).plus, before + 2 + 2 * 2);
    }
}

#[test]
fn source_with_only_other_kinds_of_counters_cannot_pay() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 2);
    g.perm_mut(src).plus = 0;
    g.perm_mut(src).eot_pt = (0, 2); // still a living creature
    g.perm_mut(src).loyalty = Some(5);
    g.perm_mut(src).data.set(DataKey::Counters, Val::Int(9));
    let a = token(&mut g, P0, 2);
    let h = person(&mut g, true);
    combat(&mut g, P0);
    assert!(questions(&h).is_empty());
    assert_eq!((g.perm(src).plus, g.perm(a).plus), (0, 0));
    assert_eq!(g.perm(src).loyalty, Some(5));
    assert_eq!(g.perm(src).data.int(DataKey::Counters), 9);
}

#[test]
fn toughness_boost_allows_ai_to_spend_its_last_counter_safely() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 1);
    g.perm_mut(src).eot_pt = (1, 1); // generic +1/+1 pump, not another counter
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    combat(&mut g, P0);
    assert_eq!((g.perm(src).plus, g.perm(a).plus, g.perm(b).plus), (0, 1, 1));
    assert!(g.perm(src).on_bf);
    assert_eq!(etgh(&g, src), 1);
}

#[test]
fn toughness_reduction_prevents_ai_from_killing_itself() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 4);
    g.perm_mut(src).eot_pt = (0, -3);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    combat(&mut g, P0);
    assert_eq!((g.perm(src).plus, g.perm(a).plus, g.perm(b).plus), (4, 0, 0));
}

#[test]
fn ai_one_for_one_policy_and_no_rng_draws() {
    for responses in [false, true] {
        for (effect, expected) in [(None, (3, 0)), (Some("Doubling Season"), (2, 2))] {
            let mut g = tbl(responses);
            let src = hydra(&mut g, 3);
            let a = token(&mut g, P0, 2);
            if let Some(name) = effect {
                perm(&mut g, P0, name);
            }
            let rng = g.rng.clone();
            combat(&mut g, P0);
            assert_eq!((g.perm(src).plus, g.perm(a).plus), expected);
            assert_eq!(g.rng, rng, "combat choice consumes no randomness");
        }
    }
}

#[test]
fn real_trigger_copy_rechecks_survival_before_original_resolves() {
    for (x, remaining, received) in [(2, 1, 1), (3, 1, 2), (4, 2, 2)] {
        let mut g = tbl(true);
        let src = hydra(&mut g, x);
        let a = token(&mut g, P0, 2);
        let b = token(&mut g, P0, 2);
        let copier = perm(&mut g, P0, "Strionic Resonator");
        let mana = lands(&mut g, P0, "Forest", 2, false);
        combat(&mut g, P0);
        assert!(g.perm(copier).tapped, "the trigger really was copied");
        assert!(mana.iter().all(|&m| g.perm(m).tapped));
        assert_eq!(g.perm(src).plus, remaining, "X={x}");
        assert_eq!((g.perm(a).plus, g.perm(b).plus), (received, received));
        assert!(g.perm(src).on_bf);
        assert!(g.stack.is_empty() && g.trig_queue.is_empty());
    }
}

#[test]
fn real_response_removing_source_cannot_pay_or_distribute() {
    let mut g = tbl(false);
    let src = hydra(&mut g, 3);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    let response = respond(&mut g, P1, "Swords to Plowshares", HYDRA);
    let before = inventory(&g);
    combat(&mut g, P0);
    assert!(!g.perm(src).on_bf);
    assert!(!response.asked_kind("priority").is_empty());
    assert_eq!((g.perm(a).plus, g.perm(b).plus), (0, 0));
    assert_eq!(inventory(&g), before);
}

#[test]
fn real_response_removing_one_of_two_recipients_changes_ai_decision() {
    let mut g = tbl(false);
    let src = hydra(&mut g, 3);
    let a = token(&mut g, P0, 2);
    g.perm_mut(a).name = "review recipient";
    let b = token(&mut g, P0, 2);
    respond(&mut g, P1, "Swords to Plowshares", "review recipient");
    combat(&mut g, P0);
    assert!(!g.perm(a).on_bf);
    assert_eq!((g.perm(src).plus, g.perm(b).plus), (3, 0));
}

#[test]
#[ignore = "Pre-existing engine defect: nonlethal Dismember ignores its -5/-5, so Hydra distributes anyway"]
fn real_response_shrinking_source_changes_ai_decision() {
    let mut g = tbl(false);
    let src = hydra(&mut g, 6);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    let response = respond(&mut g, P1, "Dismember", HYDRA);
    combat(&mut g, P0);
    assert!(response.asked().iter().any(|r| r.kind == "target"));
    assert_eq!(etgh(&g, src), 1, "-5/-5 must leave toughness 1, so the AI must decline");
    assert_eq!((g.perm(src).plus, g.perm(a).plus, g.perm(b).plus), (6, 0, 0));
    assert!(g.perm(src).on_bf);
}

#[test]
fn real_response_phasing_source_cannot_remove_a_counter() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 3);
    let a = token(&mut g, P0, 2);
    respond(&mut g, P0, "Teferi's Protection", "");
    combat(&mut g, P0);
    assert!(g.perm(src).phased && g.perm(a).phased);
    assert_eq!((g.perm(src).plus, g.perm(a).plus), (3, 0));
}

#[test]
fn person_is_asked_once_at_resolution_and_never_in_the_probe() {
    for responses in [false, true] {
        for yes in [false, true] {
            let mut g = tbl(responses);
            let src = hydra(&mut g, 3);
            let a = token(&mut g, P0, 2);
            let h = person(&mut g, yes);
            let f = g.registry.get(g.perm(src).cd.unwrap()).unwrap().each_combat.unwrap();
            g.trig_probe = true;
            assert!(matches!(f(&mut g, src, P0), Err(Stop::Probe(_))));
            g.trig_probe = false;
            assert!(h.asked().is_empty());
            assert_eq!((g.perm(src).plus, g.perm(a).plus), (3, 0));
            combat(&mut g, P0);
            assert_eq!(questions(&h).len(), 1);
            assert_eq!((g.perm(src).plus, g.perm(a).plus), if yes { (2, 1) } else { (3, 0) });
            if responses {
                let asked = h.asked();
                let priority = asked.iter().position(|r| r.kind == "priority").unwrap();
                let choice = asked.iter().position(|r| r.kind != "priority" && r.prompt.starts_with(HYDRA)).unwrap();
                assert!(priority < choice, "priority precedes the choice");
            }
        }
    }
}

#[test]
fn person_can_spend_the_last_counter_even_though_hydra_dies() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 1);
    let a = token(&mut g, P0, 2);
    let h = person(&mut g, true);
    combat(&mut g, P0);
    assert_eq!(questions(&h).len(), 1);
    assert!(!g.perm(src).on_bf);
    assert_eq!(g.perm(a).plus, 1, "the distribution finishes before state-based actions");
}

#[test]
fn person_gets_no_question_for_no_recipients_phased_or_suppressed_source() {
    for mode in ["alone", "phased", "neutered"] {
        let mut g = tbl(true);
        let src = hydra(&mut g, 3);
        if mode != "alone" {
            token(&mut g, P0, 2);
        }
        if mode == "phased" {
            g.perm_mut(src).phased = true;
        }
        if mode == "neutered" {
            g.perm_mut(src).neutered = true;
        }
        let h = person(&mut g, true);
        combat(&mut g, P0);
        assert!(questions(&h).is_empty(), "{mode}");
        assert_eq!(g.perm(src).plus, 3);
    }
}

#[test]
fn person_not_asked_after_response_removes_source() {
    let mut g = tbl(false);
    let src = hydra(&mut g, 3);
    let a = token(&mut g, P0, 2);
    let h = person(&mut g, true);
    respond(&mut g, P1, "Swords to Plowshares", HYDRA);
    combat(&mut g, P0);
    assert!(!g.perm(src).on_bf);
    assert_eq!(g.perm(a).plus, 0);
    assert!(questions(&h).is_empty(), "no counter can be removed from a source in exile");
}

#[test]
fn person_prompt_counts_recipients_at_resolution() {
    let mut g = tbl(false);
    hydra(&mut g, 3);
    let a = token(&mut g, P0, 2);
    g.perm_mut(a).name = "review recipient";
    let b = token(&mut g, P0, 2);
    let h = person(&mut g, true);
    respond(&mut g, P1, "Swords to Plowshares", "review recipient");
    combat(&mut g, P0);
    assert!(!g.perm(a).on_bf);
    assert_eq!(g.perm(b).plus, 1);
    let q = questions(&h);
    assert_eq!(q.len(), 1);
    assert!(q[0].prompt.contains("other 1 creatures"), "{}", q[0].prompt);
}

#[test]
fn hidden_cards_do_not_change_the_public_yes_no_prompt() {
    let mut prompts = vec![];
    for hidden in ["Forest", "Swords to Plowshares"] {
        let mut g = tbl(true);
        hydra(&mut g, 3);
        token(&mut g, P0, 2);
        hand(&mut g, P1, &[hidden]);
        let h = person(&mut g, true);
        combat(&mut g, P0);
        let q = questions(&h);
        assert_eq!(q.len(), 1);
        assert!(!q[0].prompt.contains(hidden));
        prompts.push((q[0].prompt.clone(), q[0].choices.clone()));
    }
    assert_eq!(prompts[0], prompts[1]);
}

#[test]
fn huge_entry_and_counter_multipliers_are_bounded_and_never_wrap() {
    let mut g = tbl(true);
    let src = hydra(&mut g, i32::MAX);
    assert_eq!(g.perm(src).plus, repl::COUNTER_CAP);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    for _ in 0..20 {
        perm(&mut g, P0, "Branching Evolution");
    }
    for _ in 0..4 {
        combat(&mut g, P0);
    }
    assert_eq!(g.perm(src).plus, repl::COUNTER_CAP - 4);
    assert_eq!((g.perm(a).plus, g.perm(b).plus), (4 * (1 << 16), 4 * (1 << 16)));
    assert!(epow(&g, src) > 0 && etgh(&g, src) > 0);
}

#[test]
fn cast_policy_spare_mana_cap_and_minimum_are_deterministic() {
    let g = tbl(false);
    let c = card(&g, HYDRA);
    let imp = *g.registry.get(c).unwrap();
    let rng = g.rng.clone();
    for spare in [0, 1, 2, 5, 6, 100, u32::MAX] {
        assert_eq!(imp.cast_x.unwrap()(&g, P0, c, spare), spare.min(5));
    }
    for mana in [0, 1, 2, 3, 8] {
        let mut position = tbl(false);
        lands(&mut position, P0, "Forest", mana, false);
        assert_eq!(imp.prio.unwrap()(&position, P0, c) > 0, mana >= 3);
    }
    assert_eq!(g.rng, rng);
}

#[test]
fn inventory_and_game_hash_match_across_identical_runs() {
    let run = || {
        let mut g = tbl(true);
        let before = inventory(&g);
        hydra(&mut g, 5);
        token(&mut g, P0, 2);
        token(&mut g, P0, 2);
        for _ in 0..5 {
            combat(&mut g, P0);
        }
        assert_eq!(inventory(&g), before);
        assert!(g.stack.is_empty() && g.trig_queue.is_empty());
        game_hash(&g)
    };
    assert_eq!(run(), run());
}

#[test]
fn hook_classes_and_enters_inventory_match_dispatcher() {
    let g = tbl(false);
    let c = card(&g, HYDRA);
    let imp = g.registry.get(c).unwrap();
    assert_eq!(imp.slots_of(SlotClass::Rule), ["each_combat", "as_enters"]);
    assert_eq!(imp.slots_of(SlotClass::Ai), ["prio", "cast_x"]);
    for e in [Event::Etb, Event::LandEnters, Event::LandEtb, Event::Landfall, Event::TokensEnter, Event::TokenCreated] {
        assert!(!imp.handles(e), "{e:?}: entry counters are a replacement, not an enters hook");
    }
    assert!(!include_str!("enters_inventory.txt").lines().any(|l| l.starts_with("Guiding Hydra |")));
}

#[test]
fn person_casts_with_chosen_x_including_zero_and_one() {
    for x in [0, 1, 2, 9] {
        let mut g = tbl(true);
        let c = hand(&mut g, P0, &[HYDRA])[0];
        pool(&mut g, P0, &[('W', 1), ('C', x)]);
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else if r.prompt.contains("choose X") {
                Answer::Pick(r.choices.iter().position(|s| s == &format!("X = {x}")).unwrap())
            } else {
                panic!("unexpected cast choice: {r:?}")
            }
        }));
        g.humans.add(P0, h.clone());
        let before = inventory(&g);
        assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
        life::check_state(&mut g).unwrap();
        let survivors = perms_named(&g, P0, HYDRA);
        assert_eq!(survivors.len(), usize::from(x > 0));
        if x > 0 {
            assert_eq!(g.perm(survivors[0]).plus, x as i32);
        }
        assert_eq!(g.player(P0).pool.total(), 0, "paid X plus one white");
        assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("choose X")).count(), usize::from(x > 0));
        assert_eq!(inventory(&g), before);
    }
}

#[test]
fn ai_cast_offer_requires_x_two_and_actual_cast_preserves_extra_mana() {
    for mana in [1, 2, 3, 4, 6, 7, 10] {
        let mut g = tbl(false);
        let c = hand(&mut g, P0, &[HYDRA])[0];
        let sources = lands(&mut g, P0, "Plains", mana, false);
        let offered = sim_core::ai::brain::main_options(&mut g, P0, false)
            .unwrap()
            .iter()
            .any(|o| matches!(&o.act, Some(Action::Cast { card: candidate, .. }) if *candidate == c));
        assert_eq!(offered, mana >= 3, "mana={mana}");
        if offered {
            let before = inventory(&g);
            assert!(sim_core::ai::brain::do_cast(&mut g, P0, c, Some("hand")).unwrap());
            let src = perms_named(&g, P0, HYDRA);
            assert_eq!(src.len(), 1);
            let x = (mana - 1).min(5) as i32;
            assert_eq!(g.perm(src[0]).plus, x);
            assert_eq!(sources.iter().filter(|&&m| g.perm(m).tapped).count(), x as usize + 1);
            assert_eq!(inventory(&g), before);
        }
    }
}

#[test]
fn creatures_arriving_in_a_real_response_receive_counters_too() {
    let mut g = tbl(true);
    let src = hydra(&mut g, 3);
    let original = token(&mut g, P0, 2);
    let h = respond(&mut g, P0, "Secure the Wastes", "");
    combat(&mut g, P0);
    let recipients: Vec<_> = g.player(P0).perms.iter().copied().filter(|&m| m != src && g.is_creature(m)).collect();
    assert_eq!(recipients.len(), 3, "the original creature and two Warriors");
    assert_eq!(g.perm(src).plus, 2);
    assert!(recipients.iter().all(|&m| g.perm(m).plus == 1));
    assert_eq!(g.perm(original).plus, 1);
    assert_eq!(questions(&h).len(), 1);
}
