//! Independent adversarial checks of a82e3f290..d497d8e9b. Ignored tests reproduce open defects.
mod play_common;

use play_common::*;
use sim_core::cardcode::transform_away;
use sim_core::cards::Types;
use sim_core::engine::remade::{self, Gift, Kind};
use sim_core::engine::{chars, life, stack, turn, values, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::sym::intern;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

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
#[ignore = "adv10: temporary keywords have no timestamp and are not restored over an older loss"]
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
#[ignore = "adv10: reanimating a land creature treats a base setting as a pump"]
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
fn temporary_grants_and_losses_end_in_every_order() {
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut g = game();
        let m = perm(&mut g, P1, "Serra Angel");
        let sources = [perm(&mut g, P0, "Tishana's Tidebinder"), perm(&mut g, P0, "Tishana's Tidebinder")];
        remade::apply(&mut g, m, Kind::Bound, Some(sources[0]));
        remade::give(&mut g, m, Gift::INDESTRUCTIBLE, true, "grant");
        remade::apply(&mut g, m, Kind::Bound, Some(sources[1]));
        let mut alive = [true; 3];
        for end in order {
            alive[end] = false;
            match end {
                0 => destroy(&mut g, sources[0]),
                1 => remade::take_back(&mut g, m, "grant"),
                2 => destroy(&mut g, sources[1]),
                _ => unreachable!(),
            }
            assert_eq!(values::indestructible(&g, m), alive[1] && !alive[2], "{order:?}: ended {end}");
            assert_eq!(g.perm(m).fly, !alive[0] && !alive[2], "{order:?}: ended {end}");
        }
    }
}

#[test]
fn an_extra_turn_ends_showdown_and_preserves_counters() {
    let mut g = game();
    turn::step_start(&mut g, P0).unwrap();
    let m = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(m).plus = 2;
    remade::apply(&mut g, m, Kind::Showdown, None);
    remade::give(&mut g, m, Gift::INDESTRUCTIBLE, true, "grant");
    assert!(!g.perm(m).fly && values::indestructible(&g, m));
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.perm(m).fly && !values::indestructible(&g, m));
    assert_eq!(pt(&g, m), (6, 6));
}

#[test]
fn a_later_animation_of_a_songed_permanent_applies_now() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    aura(&mut g, m, "Song of the Dryads", "forest");
    assert_eq!(values::ptypes(&g, m), Types::LAND);
    let animated = sim_core::impls::lands::animate(&mut g, P1, m, 2, 2, &[], false);
    assert!(g.is_creature(animated));
    assert_eq!(pt(&g, animated), (2, 2));
}

#[test]
#[ignore = "adv10: Vraska Treasure mana ability survives a later loss"]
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
#[ignore = "adv10: Tear alone is priced as Wear"]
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
#[ignore = "adv10: a Wear copy invents and pays for another fused half on resolution"]
fn a_wear_copy_does_not_invent_a_fused_tear_half() {
    // CR 707.10: modes/halves copy; a copy may change targets, not add a fused half during resolution.
    let mut g = game();
    let artifact = perm(&mut g, P1, "Mana Vault");
    let enchantment = perm(&mut g, P1, "Rhystic Study");
    lands(&mut g, P0, "Plains", 1, false);
    let wear = card(&g, "Wear // Tear");
    let ctx = sim_core::state::Ctx { target: Some(artifact), ..Default::default() };
    sim_core::engine::cast::copy_spell(&mut g, P0, wear, Some(&ctx), false).unwrap();
    assert!(g.perm(artifact).on_bf || g.perm(enchantment).on_bf, "a Wear-only copy destroys exactly one permanent");
}

#[test]
#[ignore = "adv10: modal DSL spells ask their modes after targets and payment"]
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
#[ignore = "adv10: Infinite Coursework taps and unprepares without a triggered-ability window"]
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
#[ignore = "adv10: mana production excludes the only answer to lethal combat"]
fn removal_preserves_the_only_answer_to_a_lethal_commander_over_coffers() {
    let mut g = game();
    g.player_mut(P0).life = 1;
    let lethal = perm(&mut g, P1, "Atraxa, Praetors' Voice");
    g.perm_mut(lethal).is_cmd = true;
    g.perm_mut(lethal).sick = false;
    lands(&mut g, P1, "Swamp", 25, false);
    let coffers = lands(&mut g, P1, "Cabal Coffers", 1, false)[0];
    lands(&mut g, P0, "Mountain", 3, false);
    let c = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[lethal, coffers], 0, None).unwrap());
    settle(&mut g);
    assert!(!g.perm(lethal).on_bf, "mana production must not exclude the only target that avoids lethal combat");
}

#[test]
#[ignore = "adv10: animated basics bypass the stated basic-land exclusion"]
fn a_basic_land_creature_is_excluded_when_a_nonland_target_is_legal() {
    let mut g = game();
    let l = lands(&mut g, P1, "Forest", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 20, 20, &[], false);
    let other = perm(&mut g, P1, "Grave Pact");
    lands(&mut g, P0, "Mountain", 3, false);
    let c = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[m, other], 0, None).unwrap());
    settle(&mut g);
    assert!(g.perm(m).on_bf, "the brief's basic-land exclusion also covers a land that is a creature");
}

#[test]
#[ignore = "adv10: known open question 2, nonland triggers target animated lands"]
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
#[ignore = "adv10: known open question 2, creature callers miss legal creature lands"]
fn a_nonland_creature_picker_includes_dryad_arbor() {
    // Loki's Scepter says creature, so a global nonland filter would be an incorrect repair of open question 2.
    let mut g = game();
    let land = lands(&mut g, P1, "Dryad Arbor", 1, false)[0];
    assert!(g.is_creature(land));
    let got = sim_core::impls::common::best_opp_nonland(&g, P0, |m| g.is_creature(m));
    assert_eq!(got, Some(land), "creature and artifact callers must scan legal lands too");
}

#[test]
fn a_copy_does_not_inherit_a_broodmoth_flying_counter() {
    let mut g = game();
    perm(&mut g, P0, "Luminous Broodmoth");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    destroy(&mut g, elf);
    let back =
        *g.player(P0).perms.iter().find(|&&m| g.perm(m).name == "Llanowar Elves").expect("Broodmoth returned it");
    assert!(g.perm(back).fly);
    let copied = zones::token_copy_of(&mut g, P0, back, &[]).unwrap()[0];
    assert!(!g.perm(copied).fly, "CR 707.2: a flying counter is not a copiable value");
}

#[test]
fn final_showdown_resolves_every_nonempty_mode_set_in_printed_order() {
    for modes in ["l", "i", "d", "li", "ld", "id", "lid"] {
        let mut g = game();
        let mine = perm(&mut g, P0, "Serra Angel");
        let theirs = perm(&mut g, P1, "Serra Angel");
        remade::give(&mut g, theirs, Gift::INDESTRUCTIBLE, false, "");
        let c = card(&g, "Final Showdown");
        sim_core::engine::cast::resolve(
            &mut g,
            P0,
            c,
            &sim_core::state::Ctx { mode: Some(modes), ..Default::default() },
            "copy",
        )
        .unwrap();
        assert_eq!(g.perm(mine).on_bf, !modes.contains('d') || modes.contains('i'), "{modes}: own creature");
        assert_eq!(g.perm(theirs).on_bf, !modes.contains('d') || !modes.contains('l'), "{modes}: their creature");
        if g.perm(mine).on_bf {
            assert_eq!(g.perm(mine).fly, !modes.contains('l'), "{modes}: ability loss");
        }
    }
}

#[test]
fn fateholds_draw_mode_empowers_an_existing_jace() {
    let mut g = game();
    sim_core::impls::alela::empower(&mut g, P0, 2);
    let jace = sim_core::impls::alela::jace_token(&g, P0).unwrap();
    let before = g.player(P0).hand.len();
    let c = card(&g, "Fatehold Charm");
    sim_core::engine::cast::resolve(
        &mut g,
        P0,
        c,
        &sim_core::state::Ctx { mode: Some("draw"), ..Default::default() },
        "copy",
    )
    .unwrap();
    assert_eq!(g.player(P0).hand.len(), before + 1);
    assert_eq!(g.perm(jace).loyalty, Some(4));
}

#[test]
#[ignore = "adv10: a modal DSL spell copy chooses its mode again"]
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
fn icy_receptions_spell_mode_accepts_legendary_spells_but_not_an_ordinary_sorcery() {
    for (name, wanted) in [("Sol Ring", false), ("Serra Angel", true), ("Jace, the Mind Sculptor", true)] {
        let mut g = game();
        let c = card(&g, name);
        g.stack.push(sim_core::state::StackItem {
            id: 1,
            controller: P1,
            card: Some(c),
            ctx: Default::default(),
            zone: "hand",
            imp: 6.0,
            aff: vec![],
            generic: true,
            kind: sim_core::state::StackKind::Spell,
            name: name.into(),
            passed: vec![],
            countered: false,
            countered_by: None,
        });
        let icy = card(&g, "Icy Reception");
        assert_eq!(!sim_core::human::human::counter_cands(&g, P0, icy).is_empty(), wanted, "{name}");
        assert_eq!(stack::counter_ok(&g, icy, c), wanted, "{name}: AI filter");
    }
}

#[test]
fn rite_of_oblivion_flashback_pays_its_sacrifice_and_exiles_the_spell() {
    let mut g = game();
    let target = perm(&mut g, P1, "Serra Angel");
    let fodder = perm(&mut g, P0, "Sol Ring");
    let c = card(&g, "Rite of Oblivion");
    g.player_mut(P0).gy.push(c);
    pool(&mut g, P0, &[('W', 1), ('B', 1), ('C', 2)]);
    seat(&mut g, P0, vec![by_text("Serra Angel"), by_text("Sol Ring")]);
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do": "cast", "zone": "gy", "card": 0})).unwrap();
    assert!(why.is_none(), "{why:?}");
    settle(&mut g);
    assert!(!g.perm(target).on_bf && !g.perm(fodder).on_bf);
    assert!(g.player(P0).exile.contains(&c), "flashback exiles Rite");
    assert!(g.player(P0).gy.contains(&card(&g, "Sol Ring")));
}

#[test]
#[ignore = "adv10: Coerced to Kill never adds the Assassin type"]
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
fn a_tidebinders_duration_ends_for_good_when_only_its_source_phases_out() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let source = perm(&mut g, P0, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(source));
    assert!(!g.perm(m).fly);
    zones::phase_out(&mut g, &[source]);
    settle(&mut g);
    assert!(g.perm(m).fly, "CR 702.26e: 'for as long as' ends when the source phases out");
    turn::phase_in_for(&mut g, P0);
    settle(&mut g);
    assert!(g.perm(m).fly, "phasing back in does not restart the ended duration");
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
fn a_valuable_nonbasic_land_remains_an_available_removal_target() {
    let mut g = game();
    lands(&mut g, P1, "Swamp", 8, false);
    let coffers = lands(&mut g, P1, "Cabal Coffers", 1, false)[0];
    let elf = perm(&mut g, P1, "Llanowar Elves");
    lands(&mut g, P0, "Mountain", 3, false);
    let c = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[elf, coffers], 0, None).unwrap());
    settle(&mut g);
    assert!(!g.perm(coffers).on_bf, "a valuable nonbasic must remain eligible beside a low-value nonland");
}

#[test]
fn removal_has_a_target_when_only_a_basic_land_is_legal() {
    let mut g = game();
    let l = lands(&mut g, P1, "Swamp", 1, false)[0];
    lands(&mut g, P0, "Mountain", 3, false);
    let c = hand(&mut g, P0, &["Chaos Warp"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[l], 0, None).unwrap());
    settle(&mut g);
    assert!(!g.perm(l).on_bf);
}
