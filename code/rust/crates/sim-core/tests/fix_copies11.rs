//! Regression coverage for the eleventh copy-effect repair round.
mod play_common;
use play_common::*;
use sim_core::cardcode::transform_away;
use sim_core::cards::Types;
use sim_core::engine::remade::{self, Gift, Kind};
use sim_core::engine::{chars, life, stack, values, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::sym::intern;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

#[test]
fn removal_answers_lethal_before_comparing_a_lands_mana() {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    g.player_mut(P0).life = 1;
    let attacker = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(attacker).sick = false;
    lands(&mut g, P1, "Swamp", 30, false);
    let coffers = lands(&mut g, P1, "Cabal Coffers", 1, false)[0];
    lands(&mut g, P0, "Mountain", 3, false);
    let spell = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[coffers, attacker], 0, None).unwrap());
    assert!(!g.perm(attacker).on_bf);
}

#[test]
fn removal_recognizes_the_basic_under_an_animated_land() {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    let forest = lands(&mut g, P1, "Forest", 1, false)[0];
    let animated = sim_core::impls::lands::animate(&mut g, P1, forest, 30, 30, &[], false);
    let target = perm(&mut g, P1, "Grave Pact");
    lands(&mut g, P0, "Mountain", 3, false);
    let spell = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[animated, target], 0, None).unwrap());
    assert!(g.perm(animated).on_bf);
    assert!(!g.perm(target).on_bf);
}

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    g.active = Some(P0);
    g
}

fn settle(g: &mut Game) {
    life::check_state(g).unwrap();
    stack::settle_stack(g).unwrap();
}

fn destroy(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
    settle(g);
}

fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) -> PermId {
    let a = perm(g, P0, name);
    g.attach(a, m);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
    a
}

fn pt(g: &Game, m: PermId) -> (i32, i32) {
    (values::epow(g, m), values::etgh(g, m))
}

#[test]
fn a_temporary_keyword_returns_after_only_the_newer_loss_ends() {
    // CR 613.1f, 613.7: first strike was granted between the two losses, and survives the older one.
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let older = perm(&mut g, P0, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(older));
    sim_core::impls::yoshimaru_p7::emp_plus(&mut g, P1, m).unwrap();
    assert!(chars::has_keyword(&g, m, "first strike"));
    let newer = perm(&mut g, P0, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(newer));
    assert!(!chars::has_keyword(&g, m, "first strike"));
    destroy(&mut g, newer);
    assert!(g.perm(m).neutered, "the older Tidebinder still removes printed abilities");
    assert!(chars::has_keyword(&g, m, "first strike"), "the newer grant must be restored");
}

#[test]
fn a_later_reanimation_of_an_elk_sets_base_pt_before_counters_and_pumps() {
    // A later land-animation effect sets base 2/2 in layer 7b, rather than correcting its current size.
    let mut g = game();
    let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 2, 2, &[], false);
    transform_away(&mut g, m, intern("elk")).unwrap();
    g.perm_mut(m).plus = 2;
    g.perm_mut(m).eot_pt = (1, 1);
    assert_eq!(pt(&g, m), (6, 6));
    sim_core::impls::lands::animate(&mut g, P1, m, 2, 2, &[], false);
    assert_eq!(pt(&g, m), (5, 5), "base 2/2 plus two counters and a +1/+1 pump");
    remade::apply(&mut g, m, Kind::Kasmina, None);
    assert_eq!(pt(&g, m), (4, 4), "the later base 1/1 leaves both counters and the earlier pump");
}

#[test]
fn an_animated_vraska_treasure_loses_its_mana_ability_to_showdown() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    remade::make_treasure(&mut g, m);
    remade::apply(&mut g, m, Kind::Tezzeret, None);
    assert!(g.is_creature(m));
    let showdown = card(&g, "Final Showdown");
    sim_core::engine::cast::resolve(
        &mut g,
        P1,
        showdown,
        &sim_core::state::Ctx { mode: Some("l"), ..Default::default() },
        "copy",
    )
    .unwrap();
    assert!(!sim_core::engine::mana::can_pay(&g, P0, 0, "B", false), "a later loss removes the Treasure mana ability");
}

#[test]
fn coerced_to_kill_adds_assassin_without_erasing_angel() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let c = card(&g, "Coerced to Kill");
    sim_core::engine::cast::resolve(
        &mut g,
        P0,
        c,
        &sim_core::state::Ctx { target: Some(m), ..Default::default() },
        "hand",
    )
    .unwrap();
    settle(&mut g);
    let types = chars::subtypes(&g, m);
    assert!(types.contains(&"angel") && types.contains(&"assassin"), "the Aura adds Assassin: {types:?}");
}

#[test]
fn okos_elk_replaces_the_previous_card_types() {
    // CR 205.1a: "becomes a ... creature" replaces card types; Oko does not say "in addition" or "still".
    let mut g = game();
    let m = perm(&mut g, P1, "Sol Ring");
    transform_away(&mut g, m, intern("elk")).unwrap();
    assert_eq!(values::ptypes(&g, m), Types::CREATURE);
}

#[test]
fn a_pump_before_song_applies_when_the_same_permanent_is_animated() {
    // CR 613.1g, 613.4c: setting a card's types and base size does not end an existing +2/+2 effect.
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(m).eot_pt = (2, 2);
    aura(&mut g, m, "Song of the Dryads", "forest");
    let animated = sim_core::impls::lands::animate(&mut g, P1, m, 2, 2, &[], false);
    assert_eq!(pt(&g, animated), (4, 4), "the old pump applies above the animation's base 2/2");
}

#[test]
fn a_grant_after_song_applies_to_the_land_face_now() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    aura(&mut g, m, "Song of the Dryads", "forest");
    // For example, the indestructible mode of Boros Charm applies to all permanents, including this land.
    remade::give(&mut g, m, Gift::INDESTRUCTIBLE, true, "protection");
    assert!(values::indestructible(&g, m), "a newer layer-6 grant applies even while Song remains attached");
}

#[test]
fn vraskas_treasure_ability_rechecks_that_its_target_is_a_creature() {
    let mut g = game();
    let v = perm(&mut g, P0, "Vraska, Betrayal's Sting");
    let target = perm(&mut g, P1, "Serra Angel");
    let flash = card(&g, "Borne Upon a Wind");
    sim_core::engine::cast::resolve(&mut g, P1, flash, &Default::default(), "copy").unwrap();
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Song of the Dryads"]);
    pool(&mut g, P1, &[('G', 1), ('C', 2)]);
    let mut responded = false;
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !responded {
                responded = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else {
            Answer::Pick(r.choices.iter().position(|s| s.contains("Serra Angel")).unwrap_or(0))
        }
    }));
    g.humans.add(P1, h.clone());
    let f = g.registry.get(card(&g, "Vraska, Betrayal's Sting")).unwrap().options.unwrap();
    let opts = f(&mut g, v, P0, Some(false)).unwrap();
    let action = opts.iter().find(|o| o.label.starts_with("Vraska -2")).unwrap().act.as_ref().unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P0, action).unwrap());
    settle(&mut g);
    assert!(g.perm(target).land_was.is_some(), "Song resolved in response: {:?}", h.asked());
    assert!(g.perm(target).on_bf, "an illegal creature target cannot be removed");
    assert_eq!(values::ptypes(&g, target), Types::LAND, "the now-illegal creature target must remain a land");
    let song = *g.player(P1).perms.iter().find(|&&m| g.perm(m).name == "Song of the Dryads").unwrap();
    destroy(&mut g, song);
    assert_eq!(values::ptypes(&g, target), Types::CREATURE, "no Treasure effect may be stored under Song");
}

#[test]
fn tear_alone_can_be_cast_for_one_white_mana() {
    let mut g = game();
    let target = perm(&mut g, P1, "Rhystic Study");
    hand(&mut g, P0, &["Wear // Tear"]);
    pool(&mut g, P0, &[('W', 1)]);
    seat(&mut g, P0, vec![by_text("Rhystic Study")]);
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap();
    assert!(why.is_none(), "Tear costs W: {why:?}");
    settle(&mut g);
    assert!(!g.perm(target).on_bf);
}

#[test]
fn a_wear_copy_does_not_invent_a_fused_tear_half() {
    // CR 707.10: modes/halves copy; a copy may change targets, not add a fused half during resolution.
    let mut g = game();
    let artifact = perm(&mut g, P1, "Mana Vault");
    let enchantment = perm(&mut g, P1, "Rhystic Study");
    lands(&mut g, P0, "Plains", 1, false);
    let wear = card(&g, "Wear // Tear");
    let ctx = sim_core::state::Ctx { target: Some(artifact), ..Default::default() };
    sim_core::engine::cast::copy_spell(&mut g, P0, wear, Some(&ctx), false).unwrap();
    assert_ne!(g.perm(artifact).on_bf, g.perm(enchantment).on_bf, "a Wear-only copy destroys exactly one permanent");
}

#[test]
fn a_person_chooses_rip_aparts_mode_before_the_spell_goes_on_the_stack() {
    use play_common::{by_text, pool, seat};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let mut g = game();
    perm(&mut g, P1, "Birds of Paradise");
    hand(&mut g, P0, &["Rip Apart"]);
    pool(&mut g, P0, &[('R', 1), ('W', 1)]);
    let asked = Arc::new(AtomicBool::new(false));
    let mark = asked.clone();
    let choose_mode = Box::new(move |r: &play_common::Request| {
        assert!(r.prompt.contains("mode"), "mode must precede target, got {}", r.prompt);
        mark.store(true, Ordering::SeqCst);
        play_common::Answer::Pick(0)
    });
    seat(&mut g, P0, vec![choose_mode, by_text("Birds of Paradise")]);
    sim_core::human::human::apply(&mut g, P0, &play_common::json!({"do": "cast", "card": 0})).unwrap();
    assert!(asked.load(Ordering::SeqCst));
}

#[test]
fn a_copied_rip_apart_keeps_its_mode_without_asking_again() {
    let mut g = game();
    let t = perm(&mut g, P1, "Birds of Paradise");
    let c = card(&g, "Rip Apart");
    let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    let ctx = sim_core::state::Ctx { target: Some(t), mode: Some("damage"), ..Default::default() };
    sim_core::engine::cast::copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    assert!(
        !h.asked().iter().any(|r| r.prompt.contains("choose a mode")),
        "a copy keeps the original mode: {:?}",
        h.asked()
    );
}

#[test]
fn expansion_cannot_be_cast_without_a_spell_to_copy_at_its_two_mana_cost() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Expansion // Explosion"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let why = sim_core::human::legal::check_cast(&mut g, P0, c, "hand");
    assert!(why.is_some(), "Expansion has no target spell; Explosion needs UURR before X");
}

#[test]
fn the_ai_offers_petty_theft_when_its_only_half_with_a_target_is_payable() {
    let mut g = game();
    hand(&mut g, P0, &["Brazen Borrower // Petty Theft"]);
    perm(&mut g, P1, "Rhystic Study");
    lands(&mut g, P0, "Island", 2, false);
    let opts = sim_core::impls::common::adventure_options(&mut g, P0, Some(false)).unwrap();
    assert!(!opts.is_empty(), "Petty Theft has a legal target and costs 1U; the creature half is unaffordable");
}

#[test]
fn the_ai_can_use_showdowns_indestructible_mode_to_protect_a_creature() {
    let mut g = game();
    let m = perm(&mut g, P0, "Atraxa, Praetors' Voice");
    g.perm_mut(m).is_cmd = true;
    hand(&mut g, P0, &["Final Showdown"]);
    lands(&mut g, P0, "Plains", 2, false);
    let doom = card(&g, "Go for the Throat");
    assert!(
        sim_core::ai::protect_response(&mut g, P0, m, "destroy", Some(P1), Some(doom)).unwrap(),
        "the i mode costs 1W and saves the commander"
    );
    assert!(values::indestructible(&g, m));
}

#[test]
fn a_reprieve_copy_returns_its_target_spell_and_draws() {
    let mut g = game();
    let spell = card(&g, "Sol Ring");
    g.stack.push(sim_core::state::StackItem {
        id: 1,
        controller: P1,
        card: Some(spell),
        ctx: Default::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Sol Ring".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    let c = card(&g, "Reprieve");
    let before = g.player(P0).hand.len();
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { counter: Some(1), ..Default::default() }),
        false,
    )
    .unwrap();
    assert!(g.player(P1).hand.contains(&spell), "the copy must return its targeted spell");
    assert_eq!(g.player(P0).hand.len(), before + 1);
}

#[test]
fn a_persons_march_copy_offers_only_targets_within_its_copied_x() {
    let mut g = game();
    let cheap = perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P1, "Talisman of Progress");
    let c = card(&g, "March of Otherworldly Light");
    let h = seat(
        &mut g,
        P0,
        vec![Box::new(|r| {
            assert!(r.choices.iter().all(|s| !s.contains("Talisman")), "X=1: {:?}", r.choices);
            Answer::Pick(0)
        })],
    );
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { x: 1, target: Some(cheap), ..Default::default() }),
        false,
    )
    .unwrap();
    assert!(!h.asked().is_empty(), "a legal target is offered without paying for X again");
    assert!(!g.perm(cheap).on_bf);
}

#[test]
fn an_opponent_gets_priority_to_counter_a_spell_copy() {
    let mut g = game();
    let target = perm(&mut g, P1, "Sol Ring");
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P1, &[('U', 2)]);
    let mut answered = false;
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" && !answered {
            answered = true;
            Answer::Action(json!({"do": "cast", "card": 0}))
        } else if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P1, h.clone());
    let c = card(&g, "Wear // Tear");
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { mode: Some("wear"), target: Some(target), ..Default::default() }),
        false,
    )
    .unwrap();
    assert!(h.asked().iter().any(|r| r.kind == "priority"), "a copy has its own priority window");
    assert!(g.perm(target).on_bf, "the opponent countered the copy");
    assert!(!g.player(P0).gy.contains(&c), "a copy creates no physical card");
}

#[test]
fn reprieve_returns_an_uncounterable_spell_for_ai_and_a_person() {
    for human in [false, true] {
        let mut g = game();
        let spell = card(&g, "Dovin's Veto");
        g.stack.push(sim_core::state::StackItem {
            id: 1,
            controller: P1,
            card: Some(spell),
            ctx: Default::default(),
            zone: "hand",
            imp: 6.0,
            aff: vec![],
            generic: true,
            kind: sim_core::state::StackKind::Spell,
            name: "Dovin's Veto".into(),
            passed: vec![],
            countered: false,
            countered_by: None,
        });
        g.stack_pushes = 1;
        let c = hand(&mut g, P0, &["Reprieve"])[0];
        pool(&mut g, P0, &[('W', 1), ('C', 1)]);
        lands(&mut g, P0, "Plains", 2, false);
        if human {
            seat(&mut g, P0, vec![]);
            assert!(sim_core::human::human::counter_cands(&g, P0, c).iter().any(|it| it.id == 1));
        }
        assert!(stack::cast_counter_spell(&mut g, P0, c, 1).unwrap());
        assert!(g.player(P1).hand.contains(&spell), "human={human}");
        assert!(!g.player(P1).gy.contains(&spell));
    }
}

#[test]
fn a_copy_waits_until_the_current_resolution_finishes() {
    let mut g = game();
    let target = perm(&mut g, P1, "Sol Ring");
    let c = card(&g, "Wear // Tear");
    g.resolving = 1;
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { mode: Some("wear"), target: Some(target), ..Default::default() }),
        false,
    )
    .unwrap();
    assert!(g.perm(target).on_bf);
    assert_eq!(g.stack.len(), 1);
    assert_eq!(g.stack[0].ctx.target, Some(target));
    g.resolving = 0;
    stack::resolve_copies(&mut g).unwrap();
    assert!(!g.perm(target).on_bf);
    assert!(g.stack.is_empty());
}

#[test]
fn march_can_use_a_white_card_to_make_its_x_payable() {
    let mut g = game();
    let target = perm(&mut g, P1, "Sol Ring");
    let white = hand(&mut g, P0, &["March of Otherworldly Light", "Serra Angel"])[1];
    pool(&mut g, P0, &[('W', 1)]);
    seat(&mut g, P0, vec![by_text("Sol Ring"), by_text("X = 1"), by_text("Exile Serra Angel")]);
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap();
    assert!(why.is_none(), "exiling the white card permits X=1 for W: {why:?}");
    settle(&mut g);
    assert!(g.player(P0).exile.contains(&white), "the optional white-card payment must be offered");
    assert!(!g.perm(target).on_bf);
}

#[test]
fn infinite_courseworks_enter_trigger_can_be_answered() {
    let mut g = game();
    let target = perm(&mut g, P1, "Serra Angel");
    let c = card(&g, "Infinite Coursework");
    g.trig_probe = true;
    let result = sim_core::engine::cast::resolve(
        &mut g,
        P0,
        c,
        &sim_core::state::Ctx { target: Some(target), ..Default::default() },
        "hand",
    );
    assert!(
        matches!(result, Err(sim_core::flow::Stop::Probe(_))),
        "the 'when this Aura enters' trigger needs its own window: {result:?}"
    );
}

#[test]
fn vraska_paid_with_life_enters_with_four_loyalty() {
    let mut g = game();
    hand(&mut g, P0, &["Vraska, Betrayal's Sting"]);
    pool(&mut g, P0, &[('B', 1), ('C', 4)]);
    seat(&mut g, P0, vec![]);
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap();
    assert!(why.is_none(), "{why:?}");
    settle(&mut g);
    assert_eq!(g.player(P0).life, 38, "the Phyrexian symbol was paid with life");
    let v =
        *g.player(P0).perms.iter().find(|&&m| g.perm(m).name == "Vraska, Betrayal's Sting").expect("Vraska entered");
    assert_eq!(g.perm(v).loyalty, Some(4), "compleated: two fewer starting loyalty counters");
}

#[test]
fn the_ai_can_exile_a_white_card_to_pay_for_march() {
    let mut g = game();
    let target = perm(&mut g, P1, "Sol Ring");
    let cs = hand(&mut g, P0, &["March of Otherworldly Light", "Serra Angel"]);
    lands(&mut g, P0, "Plains", 1, false);
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, cs[0], &[target], 0, None).unwrap());
    assert!(g.player(P0).exile.contains(&cs[1]));
    assert!(!g.perm(target).on_bf);
}

#[test]
fn compleated_reduces_loyalty_before_counter_replacements_for_both_controllers() {
    for human in [false, true] {
        let mut g = game();
        perm(&mut g, P0, "Doubling Season");
        let c = hand(&mut g, P0, &["Vraska, Betrayal's Sting"])[0];
        if human {
            pool(&mut g, P0, &[('B', 1), ('C', 4)]);
            seat(&mut g, P0, vec![]);
            assert!(sim_core::human::human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap().is_none());
        } else {
            lands(&mut g, P0, "Swamp", 1, false);
            lands(&mut g, P0, "Wastes", 4, false);
            assert!(sim_core::ai::brain::do_cast(&mut g, P0, c, None).unwrap());
        }
        let m = *g.player(P0).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).expect("Vraska entered");
        assert_eq!(g.perm(m).loyalty, Some(8), "human={human}");
    }
}

#[test]
fn nonland_enter_pickers_leave_an_animated_land_alone() {
    // Known author open question 2: keep a separate assertion for each actual caller, without hiding later rows.
    let mut bad = vec![];
    for name in ["Plan for All Outcomes", "Detention Sphere", "Riptide Gearhulk"] {
        let mut g = game();
        let l = lands(&mut g, P1, "Mishra's Factory", 1, false)[0];
        let m = sim_core::impls::lands::animate(&mut g, P1, l, 20, 20, &[], false);
        let _ = perm(&mut g, P0, name);
        settle(&mut g);
        if !g.perm(m).on_bf {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "nonland-only triggers illegally moved a land: {bad:?}");
}

#[test]
fn a_nonland_creature_picker_includes_dryad_arbor() {
    // Loki's Scepter says creature, so a global nonland filter would be an incorrect repair of open question 2.
    let mut g = game();
    let land = lands(&mut g, P1, "Dryad Arbor", 1, false)[0];
    assert!(g.is_creature(land));
    let got = sim_core::impls::common::best_opp_nonland(&g, P0, |m| g.is_creature(m));
    assert_eq!(got, Some(land), "creature and artifact callers must scan legal lands too");
}

#[test]
fn permanent_target_pickers_include_artifact_lands_and_cardless_tokens() {
    let mut g = game();
    let land = lands(&mut g, P1, "Seat of the Synod", 1, false)[0];
    assert_eq!(
        sim_core::impls::common::best_opp_nonland(&g, P0, |m| values::ptypes(&g, m).has(Types::ARTIFACT)),
        Some(land)
    );
    let token = g.new_perm(P1, None, "Token", 4, 4);
    g.perm_mut(token).on_bf = true;
    g.player_mut(P1).perms.push(token);
    assert_eq!(sim_core::impls::common::best_opp_nonland(&g, P0, |m| m == token), Some(token));
}

fn cast_other_mode(name: &str, preferred: &str, mana: &[(char, u32)]) -> Game {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    hand(&mut g, P0, &[name]);
    pool(&mut g, P0, mana);
    let preferred = preferred.to_owned();
    g.humans.add(
        P0,
        std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(json!({"do":"pass"}));
            }
            Answer::Pick(r.choices.iter().position(|s| s.contains(&preferred)).unwrap_or(0))
        })),
    );
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do":"cast", "card":0})).unwrap();
    assert!(why.is_none(), "{name}: {why:?}");
    g
}

#[test]
fn a_person_can_cast_icy_receptions_shrink_mode_without_a_counter_window() {
    let g = cast_other_mode("Icy Reception", "-5/-0", &[('U', 1), ('C', 1)]);
    let m = g.player(P1).perms[0];
    assert_eq!(g.perm(m).eot_pt.0, -5);
    assert_eq!(values::epow(&g, m), 0);
}

#[test]
fn a_person_can_cast_amazing_acrobatics_to_tap_without_a_counter_window() {
    let g = cast_other_mode("Amazing Acrobatics", "Tap", &[('U', 2), ('C', 1)]);
    assert!(g.perm(g.player(P1).perms[0]).tapped);
}

#[test]
fn a_person_can_cast_cryptic_command_to_tap_and_draw_without_a_counter_window() {
    let g = cast_other_mode("Cryptic Command", "Tap all creatures; draw", &[('U', 3), ('C', 1)]);
    assert!(g.perm(g.player(P1).perms[0]).tapped);
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn a_person_can_cast_phantom_interference_for_its_spirit_price() {
    let g = cast_other_mode("Phantom Interference", "Spirit", &[('U', 1), ('C', 3)]);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).fly));
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_person_can_cast_warping_wail_for_a_scion_without_a_counter_window() {
    let g = cast_other_mode("Warping Wail", "Scion", &[('C', 2)]);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).token));
}

#[test]
fn cryptics_counter_mode_also_chooses_and_keeps_a_second_mode() {
    let mut g = game();
    let spell = card(&g, "Sol Ring");
    g.stack.push(sim_core::state::StackItem {
        id: 1,
        controller: P1,
        card: Some(spell),
        ctx: Default::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Sol Ring".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    g.stack_pushes = 1;
    let c = hand(&mut g, P0, &["Cryptic Command"])[0];
    pool(&mut g, P0, &[('U', 3), ('C', 1)]);
    let h = seat(&mut g, P0, vec![by_text("draw")]);
    assert!(sim_core::human::human::cast_counterspell(&mut g, P0, c).unwrap().is_none());
    assert!(h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("draw"))));
    assert_eq!(g.player(P0).hand.len(), 1);
    assert!(g.stack[0].countered);
}

#[test]
fn a_cryptic_copy_keeps_its_two_modes_without_a_new_choice_or_payment() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let c = card(&g, "Cryptic Command");
    let h = seat(&mut g, P0, vec![]);
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { mode: Some("cryptic_td"), ..Default::default() }),
        false,
    )
    .unwrap();
    assert!(g.perm(m).tapped);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert!(!h.asked().iter().any(|r| r.kind == "choose"));
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn ending_a_land_animation_removes_its_temporary_type_before_carrying_the_record() {
    let mut g = game();
    let land = lands(&mut g, P0, "Forest", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P0, land, 2, 2, &[], false);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    assert!(g.perm(land).on_bf && !g.perm(m).on_bf);
    assert!(!g.is_creature(land));
}

#[test]
fn song_gives_the_land_its_forest_mana_after_removing_earlier_abilities() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    aura(&mut g, m, "Song of the Dryads", "forest");
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 1);
    assert!(sim_core::human::mana::sources(&g, P0).iter().any(|s| s.colours.contains('G')));
}

#[test]
fn march_does_not_spend_cards_on_a_chalice_for_its_chosen_x() {
    let mut g = game();
    let ch = perm(&mut g, P1, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(3));
    let target = perm(&mut g, P1, "Stoneforge Mystic");
    lands(&mut g, P0, "Plains", 3, false);
    let c = hand(&mut g, P0, &["March of Otherworldly Light"])[0];
    assert!(!sim_core::ai::brain::cast_removal(&mut g, P0, c, &[target], 0, None).unwrap());
    assert!(g.player(P0).hand.contains(&c));
}

#[test]
fn reprieve_returning_a_counterspell_does_not_also_put_it_in_the_graveyard() {
    let mut g = game();
    let spell = card(&g, "Sol Ring");
    g.stack.push(sim_core::state::StackItem {
        id: 1,
        controller: P1,
        card: Some(spell),
        ctx: Default::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Sol Ring".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    g.stack_pushes = 1;
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    lands(&mut g, P0, "Island", 2, false);
    hand(&mut g, P1, &["Reprieve"]);
    pool(&mut g, P1, &[('W', 1), ('C', 1)]);
    let mut answered = false;
    g.humans.add(
        P1,
        std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                if !answered && r.prompt.contains("Counterspell") {
                    answered = true;
                    return Answer::Action(json!({"do":"cast","card":0}));
                }
                return Answer::Action(json!({"do":"pass"}));
            }
            Answer::Pick(r.choices.iter().position(|s| s.contains("Counterspell")).unwrap_or(0))
        })),
    );
    assert!(stack::cast_counter_spell(&mut g, P0, c, 1).unwrap());
    assert!(g.player(P0).hand.contains(&c));
    assert!(!g.player(P0).gy.contains(&c));
}

#[test]
fn shelob_makes_a_copiable_food_with_its_own_activated_ability() {
    for human in [false, true] {
        let mut g = game();
        let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
        let victim = perm(&mut g, P1, "Serra Angel");
        if human {
            seat(&mut g, P0, vec![]);
        }
        sim_core::human::choices::apply_damage_by(
            &mut g,
            P0,
            sim_core::human::Target::Perm(victim),
            4,
            "Spider",
            "ability",
            Some((spider, false)),
        )
        .unwrap();
        settle(&mut g);
        let food = *g
            .player(P0)
            .perms
            .iter()
            .find(|&&m| g.perm(m).token && g.perm(m).name == "Serra Angel")
            .expect("Shelob made the Food copy");
        assert_eq!(values::ptypes(&g, food), Types::ARTIFACT);
        assert_eq!(chars::subtypes(&g, food), ["food"]);
        assert!(!g.is_creature(food));
        let other = zones::token_copy_with(&mut g, P0, food, &[], Default::default()).unwrap()[0];
        assert_eq!(values::ptypes(&g, other), Types::ARTIFACT);
        let abs = sim_core::human::abilities::permanent_abilities(&g, P0, other);
        let k = abs.iter().position(|a| a.label.contains("gain 3 life")).expect("the added Food ability is copiable");
        if !human {
            seat(&mut g, P0, vec![]);
        }
        pool(&mut g, P0, &[('C', 2)]);
        let before = g.player(P0).life;
        assert!((abs[k].act)(&mut g, P0, other).unwrap().is_none());
        assert_eq!(g.player(P0).life, before + 3);
        assert!(!g.perm(other).on_bf);
    }
}

#[test]
fn shelob_remembers_a_spiders_damage_before_it_changed_types_or_controller() {
    let mut g = game();
    let spider = token(&mut g, P0, 1);
    g.perm_mut(spider).ttypes = vec!["spider"];
    let victim = perm(&mut g, P1, "Serra Angel");
    sim_core::human::choices::apply_damage_by(
        &mut g,
        P0,
        sim_core::human::Target::Perm(victim),
        1,
        "Spider",
        "ability",
        Some((spider, false)),
    )
    .unwrap();
    sim_core::engine::control::gain_control(&mut g, P1, spider, sim_core::engine::control::Duration::Permanent);
    transform_away(&mut g, spider, "elk").unwrap();
    perm(&mut g, P0, "Shelob, Child of Ungoliant");
    destroy(&mut g, victim);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).name == "Serra Angel"));
}

#[test]
fn zero_damage_does_not_qualify_a_creature_for_shelob() {
    let mut g = game();
    let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
    let victim = perm(&mut g, P1, "Serra Angel");
    sim_core::human::choices::apply_damage_by(
        &mut g,
        P0,
        sim_core::human::Target::Perm(victim),
        0,
        "Spider",
        "ability",
        Some((spider, false)),
    )
    .unwrap();
    destroy(&mut g, victim);
    assert!(!g.player(P0).perms.iter().any(|&m| g.perm(m).token));
}

#[test]
fn unpaid_ward_is_not_recorded_as_spider_damage_for_shelob() {
    let mut g = game();
    let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
    let victim = perm(&mut g, P1, "Bronze Guardian");
    sim_core::engine::life::removal_damage(&mut g, P0, Some(spider), victim, 20, None).unwrap();
    assert!(g.perm(victim).on_bf, "no mana for its ward");
    destroy(&mut g, victim);
    assert!(!g.player(P0).perms.iter().any(|&m| g.perm(m).token));
}

#[test]
fn a_cardless_food_copy_enters_as_an_artifact_and_ignores_creature_token_replacements() {
    let mut g = game();
    perm(&mut g, P0, "Ajani's Welcome");
    perm(&mut g, P0, "Divine Visitation");
    perm(&mut g, P0, "Jinnie Fay, Jetmir's Second");
    let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
    let victim = token(&mut g, P1, 1);
    let life = g.player(P0).life;
    sim_core::human::choices::apply_damage_by(
        &mut g,
        P0,
        sim_core::human::Target::Perm(victim),
        2,
        "Spider",
        "ability",
        Some((spider, false)),
    )
    .unwrap();
    settle(&mut g);
    let ts = g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token).collect::<Vec<_>>();
    assert_eq!(ts.len(), 1);
    assert_eq!(values::ptypes(&g, ts[0]), Types::ARTIFACT);
    assert_eq!(chars::subtypes(&g, ts[0]), ["food"]);
    assert!(!g.is_creature(ts[0]));
    assert_eq!(g.player(P0).life, life, "a Food entering is no creature entry");
}

#[test]
fn explosion_pays_for_its_own_half_and_a_copy_keeps_x_and_both_targets() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Expansion // Explosion"])[0];
    pool(&mut g, P0, &[('U', 2), ('R', 2), ('C', 2)]);
    seat(&mut g, P0, vec![by_text("X = 2"), by_text("Sephiroth"), by_text("Sheoldred")]);
    assert!(sim_core::human::human::apply(&mut g, P0, &json!({"do":"cast","card":0})).unwrap().is_none());
    assert_eq!(g.player(P1).life, 38);
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(pool_total(&g, P0), 0);
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx {
            mode: Some("explosion"),
            x: 2,
            face: Some(P1),
            faces: vec![P0],
            ..Default::default()
        }),
        false,
    )
    .unwrap();
    assert_eq!(g.player(P1).life, 36);
    assert_eq!(g.player(P0).hand.len(), 4);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn settling_a_cloned_stack_releases_the_copy_resolution_frame() {
    let mut g = game();
    let a = perm(&mut g, P1, "Sol Ring");
    let b = perm(&mut g, P1, "Mana Vault");
    let c = card(&g, "Wear // Tear");
    g.resolving = 1;
    sim_core::engine::cast::copy_spell(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { mode: Some("wear"), target: Some(a), ..Default::default() }),
        false,
    )
    .unwrap();
    g.resolving = 0;
    g.draining_copy = Some(g.stack[0].id);
    let mut clone = g.clone();
    stack::settle_stack(&mut clone).unwrap();
    assert!(!clone.perm(a).on_bf);
    sim_core::engine::cast::copy_spell(
        &mut clone,
        P0,
        c,
        Some(&sim_core::state::Ctx { mode: Some("wear"), target: Some(b), ..Default::default() }),
        false,
    )
    .unwrap();
    assert!(!clone.perm(b).on_bf, "the clone's next copy must not inherit a finished Rust frame");
}

#[test]
fn spider_damage_history_stays_with_a_victim_through_a_land_face_and_animation() {
    let mut g = game();
    let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
    let victim = perm(&mut g, P1, "Serra Angel");
    sim_core::human::choices::apply_damage_by(
        &mut g,
        P0,
        sim_core::human::Target::Perm(victim),
        1,
        "Spider",
        "ability",
        Some((spider, false)),
    )
    .unwrap();
    aura(&mut g, victim, "Song of the Dryads", "forest");
    let m = sim_core::impls::lands::animate(&mut g, P1, victim, 2, 2, &[], false);
    destroy(&mut g, m);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).name == "Serra Angel"));
}

#[test]
fn every_exile_until_it_leaves_returns_though_the_abilities_went_before_it_resolved() {
    let cards = [
        "All-Fates Stalker",
        "Cast Out",
        "Citizen's Arrest",
        "Grasp of Fate",
        "Hostage Taker",
        "Ossification",
        "Portable Hole",
        "Prayer of Binding",
        "Static Net",
        "Static Prison",
        "Touch the Spirit Realm",
        "Werefox Bodyguard",
        "White Auracite",
        "Lagrella, the Magpie",
    ];
    for name in cards {
        let mut g = game();
        let theirs = perm(&mut g, P1, if name == "Portable Hole" { "Sol Ring" } else { "Serra Angel" });
        lands(&mut g, P0, "Plains", 3, false);
        g.resolving = 1;
        let c = card(&g, name);
        sim_core::engine::cast::resolve(&mut g, P0, c, &sim_core::state::Ctx::default(), "hand").unwrap();
        let src = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).expect(name);
        transform_away(&mut g, src, "elk").unwrap();
        g.resolving = 0;
        stack::flush_if_idle(&mut g).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(theirs).on_bf, "{name}: the trigger still exiles");
        destroy(&mut g, src);
        assert_eq!(g.player(P1).perms.len(), 1, "{name}: and it comes back");
    }
}

// ---- 5. the targets a spell has to have

#[test]
fn a_cast_copy_owns_exactly_one_stack_window() {
    let mut g = game();
    let c = card(&g, "Lightning Bolt");
    let mut item = stack::spell_item(&mut g, P0, c, sim_core::state::Ctx { face: Some(P1), ..Default::default() }, 6.0);
    item.zone = "copy";
    let out = stack::stack_window_item(&mut g, P0, item).unwrap();
    sim_core::engine::cast::resolve(&mut g, P0, c, &out.ctx, "copy").unwrap();
    assert_eq!(g.player(P1).life, 37);
    assert!(g.stack.is_empty());
    assert!(!g.player(P0).gy.contains(&c));
}

#[test]
fn a_forest_type_does_not_make_a_nonbasic_permanent_basic_for_removal() {
    let mut g = game();
    g.player_mut(P0).life = 1;
    let victim = perm(&mut g, P1, "Serra Angel");
    aura(&mut g, victim, "Song of the Dryads", "forest");
    let animated = sim_core::impls::lands::animate(&mut g, P1, victim, 30, 30, &[], false);
    g.perm_mut(animated).sick = false;
    remade::give(&mut g, animated, Gift::FLYING, true, "test");
    let other = perm(&mut g, P1, "Grave Pact");
    lands(&mut g, P0, "Mountain", 3, false);
    let spell = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[animated, other], 0, None).unwrap());
    assert!(!g.perm(animated).on_bf, "a Forest type does not grant the basic supertype");
}

#[test]
fn unpaid_ward_on_an_indestructible_creature_is_not_spider_damage() {
    let mut g = game();
    let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
    let victim = perm(&mut g, P1, "Bronze Guardian");
    remade::give(&mut g, victim, Gift::INDESTRUCTIBLE, true, "test");
    g.rem_src = Some(spider);
    sim_core::engine::removal::apply_removal(&mut g, Some(P0), victim, "dmg20", None).unwrap();
    assert!(g.perm(victim).data.get(sim_core::state::DataKey::SpiderDamage).is_none());
}

#[test]
fn the_ai_can_strip_flying_to_answer_a_lethal_attack_with_showdown() {
    let mut g = game();
    g.player_mut(P0).life = 1;
    let attacker = perm(&mut g, P1, "Serra Angel");
    let blocker = token(&mut g, P0, 10);
    assert!(!sim_core::engine::combat::blockable(&g, P0, attacker));
    g.perm_mut(attacker).sick = false;
    g.in_combat.push(attacker);
    lands(&mut g, P0, "Plains", 2, false);
    let spell = hand(&mut g, P0, &["Final Showdown"])[0];
    assert!(sim_core::ai::brain::attack_response(&mut g, P0, P1, &[attacker]).unwrap());
    assert!(!g.perm(attacker).fly);
    assert!(g.perm(blocker).on_bf);
    assert!(g.player(P0).gy.contains(&spell));
}

#[test]
fn removal_keeps_each_member_of_a_lethal_team_before_the_value_cutoff() {
    let mut initial = game();
    initial.player_mut(P0).life = 5;
    let large = perm(&mut initial, P1, "Serra Angel");
    initial.perm_mut(large).sick = false;
    let small = token(&mut initial, P1, 1);
    initial.perm_mut(small).sick = false;
    remade::give(&mut initial, small, Gift::FLYING, true, "test");
    lands(&mut initial, P0, "Mountain", 3, false);
    let spell = hand(&mut initial, P0, &["Chaos Warp"])[0];
    let mut kept_small = false;
    for seed in 1..=128 {
        let mut g = initial.clone();
        g.rng = sim_core::rng::Rng::from_u64(seed);
        assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[large, small], 0, None).unwrap());
        kept_small |= !g.perm(small).on_bf;
    }
    assert!(kept_small, "the small attacker is also an answer to this lethal team");
}

fn spell_item(g: &Game, name: &str, mode: &'static str, x: i32, id: u32) -> sim_core::state::StackItem {
    sim_core::state::StackItem {
        id,
        controller: P1,
        card: Some(card(g, name)),
        ctx: sim_core::state::Ctx { mode: Some(mode), x, ..Default::default() },
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    }
}

#[test]
fn spell_mana_value_is_the_chosen_half_including_x_and_fuse() {
    let mut g = game();
    for (name, mode, x, expected) in [
        ("Wear // Tear", "wear", 0, 2),
        ("Wear // Tear", "tear", 0, 1),
        ("Wear // Tear", "fuse", 0, 3),
        ("Expansion // Explosion", "expansion", 0, 2),
        ("Expansion // Explosion", "explosion", 3, 7),
        ("Brazen Borrower // Petty Theft", "adventure", 0, 2),
        ("Brazen Borrower // Petty Theft", "front", 0, 3),
    ] {
        g.stack.clear();
        let it = spell_item(&g, name, mode, x, 1);
        let c = it.card.unwrap();
        g.stack.push(it);
        assert_eq!(stack::stack_mv(&g, c), expected, "{name} / {mode}");
    }
}

#[test]
fn a_counter_sees_petty_theft_as_an_instant_and_the_borrower_as_a_creature() {
    let mut g = game();
    let theft = spell_item(&g, "Brazen Borrower // Petty Theft", "adventure", 0, 1);
    let borrower = spell_item(&g, "Brazen Borrower // Petty Theft", "front", 0, 2);
    g.stack.extend([theft.clone(), borrower.clone()]);
    let negate = card(&g, "Negate");
    let scatter = card(&g, "Essence Scatter");
    assert!(stack::counter_ok_item(&g, negate, &theft));
    assert!(!stack::counter_ok_item(&g, scatter, &theft));
    assert!(!stack::counter_ok_item(&g, negate, &borrower));
    assert!(stack::counter_ok_item(&g, scatter, &borrower));
}

#[test]
fn a_prepared_cast_copy_waits_for_the_current_resolution_and_keeps_its_context() {
    let mut g = game();
    let target = perm(&mut g, P1, "Sol Ring");
    let c = card(&g, "Rip Apart");
    g.resolving = 1;
    sim_core::engine::cast::cast_spell_copy(
        &mut g,
        P0,
        c,
        Some(&sim_core::state::Ctx { target: Some(target), modes: vec![1], ..Default::default() }),
    )
    .unwrap();
    assert!(g.perm(target).on_bf, "the enclosing resolution must finish before the copy resolves");
    assert_eq!(g.stack.len(), 1);
    assert_eq!(g.stack[0].ctx.target, Some(target));
    assert_eq!(g.stack[0].ctx.modes, vec![1]);
    assert_eq!(g.stack[0].zone, "copy");
    g.resolving = 0;
    stack::resolve_copies(&mut g).unwrap();
    assert!(!g.perm(target).on_bf);
    assert!(!g.player(P0).gy.contains(&c));
}

#[test]
fn petty_theft_triggers_spell_draw_but_does_not_trigger_creature_draw() {
    for (listener, expect_draw) in [("Beast Whisperer", false), ("Archmage Emeritus", true)] {
        let mut g = game();
        perm(&mut g, P0, listener);
        let target = perm(&mut g, P1, "Grave Pact");
        lands(&mut g, P0, "Island", 2, false);
        let c = hand(&mut g, P0, &["Brazen Borrower // Petty Theft"])[0];
        let before = g.player(P0).library.len();
        assert!(
            sim_core::engine::spell_modes::cast_half(&mut g, P0, c, "hand", Some("adventure"), Some(target)).unwrap()
        );
        assert_eq!(g.player(P0).library.len(), before - usize::from(expect_draw), "{listener}");
    }
}

#[test]
fn a_cast_trigger_copy_inherits_the_originals_half_x_and_targets_for_the_ai() {
    let mut g = game();
    let c = card(&g, "Expansion // Explosion");
    let original =
        sim_core::state::Ctx { mode: Some("explosion"), x: 2, face: Some(P1), faces: vec![P0], ..Default::default() };
    g.cur_cast = Some((c, original.clone(), "hand"));
    g.resolving = 1;
    sim_core::engine::cast::copy_spell(&mut g, P0, c, None, false).unwrap();
    assert_eq!(g.stack.len(), 1);
    let copied = &g.stack[0].ctx;
    assert_eq!(copied.mode, original.mode);
    assert_eq!(copied.x, original.x);
    assert_eq!(copied.face, original.face);
    assert_eq!(copied.faces, original.faces);
}

#[test]
fn settling_a_copied_counterspell_executes_its_second_mode_too() {
    let mut g = game();
    let mut target = spell_item(&g, "Sol Ring", "front", 0, 1);
    target.controller = P1;
    let mut copy = spell_item(&g, "Cryptic Command", "cryptic_cd", 0, 2);
    copy.controller = P0;
    copy.zone = "copy";
    copy.ctx.counter = Some(target.id);
    g.stack = vec![target, copy];
    let before = g.player(P0).library.len();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).library.len(), before - 1);
    assert!(!g.player(P0).gy.contains(&card(&g, "Cryptic Command")));
}

#[test]
fn march_from_a_graveyard_still_offers_its_optional_white_card_payment() {
    for human in [false, true] {
        let mut g = game();
        let target = perm(&mut g, P1, "Grave Pact");
        let c = card(&g, "March of Otherworldly Light");
        g.player_mut(P0).gy.push(c);
        let st = g.turn_stamp();
        g.player_mut(P0).fb_grant = Some((st, vec![c]));
        let whites = hand(&mut g, P0, &["Swords to Plowshares", "Path to Exile"]);
        if human {
            pool(&mut g, P0, &[('W', 1)]);
            let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
                if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
            }));
            g.humans.add(P0, h);
            assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "gy").unwrap(), None);
        } else {
            lands(&mut g, P0, "Plains", 1, false);
            assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[target], 0, None).unwrap());
        }
        assert!(!g.perm(target).on_bf, "human={human}");
        assert!(g.player(P0).exile.contains(&c));
        for w in whites {
            assert!(g.player(P0).exile.contains(&w), "human={human}");
        }
    }
}

#[test]
fn shelob_tracks_spider_damage_redirected_by_pariah() {
    for combat in [false, true] {
        let mut g = game();
        let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
        g.perm_mut(spider).sick = false;
        g.perm_mut(spider).pow = 20;
        let victim = perm(&mut g, P1, "Serra Angel");
        g.perm_mut(victim).tgh = 10; // Pariah's AI host picker needs a durable creature.
        let a = perm(&mut g, P1, "Pariah");
        g.attach(a, victim);
        if combat {
            let mut total = 0;
            sim_core::engine::combat::resolve_blocks(&mut g, P0, vec![spider], P1, vec![], &mut total).unwrap();
        } else {
            sim_core::human::choices::apply_damage_by(
                &mut g,
                P0,
                sim_core::human::Target::Player(P1),
                20,
                "Spider",
                "burn",
                Some((spider, false)),
            )
            .unwrap();
        }
        settle(&mut g);
        assert!(!g.perm(victim).on_bf);
        assert!(
            g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).name == "Serra Angel"),
            "combat={combat}"
        );
    }
}

#[test]
fn shelob_tracks_heroic_sacrifices_recipient_instead_of_the_original_blocker() {
    for blocked in [false, true] {
        let mut g = game();
        let spider = perm(&mut g, P0, "Shelob, Child of Ungoliant");
        g.perm_mut(spider).pow = 20;
        let victim = perm(&mut g, P1, "Serra Angel");
        let blocker = token(&mut g, P1, 1);
        g.t0c.sac = Some((P1, victim, g.turn_stamp()));
        let mut total = 0;
        let blocks = if blocked { vec![(spider, blocker)] } else { vec![] };
        sim_core::engine::combat::resolve_blocks(&mut g, P0, vec![spider], P1, blocks, &mut total).unwrap();
        settle(&mut g);
        assert!(!g.perm(victim).on_bf);
        assert!(
            g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).name == "Serra Angel"),
            "blocked={blocked}"
        );
        assert!(
            g.perm(blocker).data.get(sim_core::state::DataKey::SpiderDamage).is_none(),
            "redirected damage never reached the blocker"
        );
    }
}

#[test]
fn removal_answers_a_lethal_team_that_outnumbers_the_available_blockers() {
    let mut g = game();
    g.player_mut(P0).life = 1;
    let first = perm(&mut g, P1, "Serra Angel");
    let second = perm(&mut g, P1, "Serra Angel");
    let blocker = token(&mut g, P0, 10);
    remade::give(&mut g, blocker, Gift::FLYING, true, "test");
    assert!(sim_core::engine::combat::blockable(&g, P0, first));
    assert!(sim_core::engine::combat::blockable(&g, P0, second));
    lands(&mut g, P1, "Swamp", 30, false);
    let coffers = lands(&mut g, P1, "Cabal Coffers", 1, false)[0];
    lands(&mut g, P0, "Mountain", 3, false);
    let spell = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, spell, &[coffers, first, second], 0, None).unwrap());
    assert!(!g.perm(first).on_bf || !g.perm(second).on_bf, "one blocker cannot stop two lethal attackers");
    assert!(g.perm(coffers).on_bf);
}

#[test]
fn a_cast_copy_is_reported_as_a_cast_in_the_trace() {
    let mut g = game();
    g.log = Some(vec![]);
    let c = card(&g, "Sol Ring");
    sim_core::engine::cast::cast_spell_copy(&mut g, P0, c, None).unwrap();
    assert!(g.log.as_ref().unwrap().iter().any(|line| line.contains("casts a copy of Sol Ring")));
}

#[test]
fn cipher_copies_resolve_after_combat_damage_before_the_next_phase() {
    for human in [false, true] {
        let mut g = game();
        let attacker = token(&mut g, P0, 1);
        let strings = card(&g, "Hidden Strings");
        g.player_mut(P0).exile.push(strings);
        g.perm_mut(attacker).data.set(
            sim_core::state::DataKey::Cipher,
            sim_core::state::Val::List(vec![sim_core::state::Val::Card(strings)]),
        );
        let land = lands(&mut g, P0, "Forest", 1, true)[0];
        if human {
            let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
                if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
            }));
            g.humans.add(P0, h);
        }
        let mut total = 0;
        sim_core::engine::combat::resolve_blocks(&mut g, P0, vec![attacker], P1, vec![], &mut total).unwrap();
        assert!(
            !g.perm(land).tapped,
            "the cast cipher copy must untap its source before combat finishes; human={human}"
        );
        assert!(g.stack.is_empty(), "no copy remains stranded on the stack");
        assert!(g.player(P0).exile.contains(&strings));
    }
}
