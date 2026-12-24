//! Independent Oracle/CR probes for 4137063d. Cast-event tests deliberately stop before spell resolution so that
//! unrelated spell effects cannot hide a wrong color test. Integration tests below exercise actual cast routes.
//! Rules: CR 202.2 (hybrid/Phyrexian/indicators), 603.3a, 614.1c, 702.26, 702.114a, 707.2 and 707.10.
//! AI-choice expectations additionally use Q3 of /tmp/handoff/opus-diamond-mare.md; Oracle permits any color.

use sim_core::ai::{search, values};
use sim_core::control::{Answer, Request};
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::{cast, life, mana, stack, turn, zones};
use sim_core::hooks::Action;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Val};
use sim_core::testkit::parts;
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const MARE: &str = "Diamond Mare";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn choose(g: &mut Game, p: PlayerId, color: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.prompt == "Diamond Mare: choose a color" {
            Answer::Pick(r.choices.iter().position(|c| c == color).unwrap())
        } else if r.prompt.starts_with("Spark Double: enter as a copy") {
            Answer::Pick(0)
        } else {
            Answer::Decline
        }
    }));
    g.humans.add(p, h.clone());
    h
}

fn mare(g: &mut Game, p: PlayerId, color: &'static str) -> PermId {
    choose(g, p, color);
    perm(g, p, MARE)
}

fn chosen(g: &Game, m: PermId) -> &str {
    match g.perm(m).data.get(DataKey::ChosenColor) {
        Some(Val::Str(s)) => s,
        other => panic!("missing chosen color: {other:?}"),
    }
}

fn empty_zones(g: &mut Game, p: PlayerId) {
    let pl = g.player_mut(p);
    pl.library.clear();
    pl.hand.clear();
    pl.gy.clear();
    pl.cmd_in_zone = false;
    pl.cmd2_in_zone = false;
}

fn event(g: &mut Game, p: PlayerId, name: &str) {
    let c = card(g, name);
    cast::on_cast(g, p, c).unwrap();
}

fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    assert!(
        cast::cast_card(g, p, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    );
    c
}

fn flush(g: &mut Game) {
    g.resolving -= 1;
    stack::flush_triggers(g).unwrap();
}

#[test]
fn valid_human_choice_is_offered_exactly_once_even_with_enter_multipliers() {
    let mut g = game();
    perm(&mut g, P0, "Panharmonicon");
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    perm(&mut g, P1, "Hushbringer");
    let h = choose(&mut g, P0, "green");
    let m = perm(&mut g, P0, MARE);
    let asked: Vec<_> = h.asked().into_iter().filter(|r| r.prompt == "Diamond Mare: choose a color").collect();
    assert_eq!(asked.len(), 1, "as-enters choices are neither suppressed nor doubled (CR 614.1c)");
    let mut colors = asked[0].choices.clone();
    colors.sort();
    assert_eq!(colors, ["black", "blue", "green", "red", "white"]);
    assert_eq!(chosen(&g, m), "G");
}

#[test]
fn out_of_range_human_answer_retries_then_accepts_a_valid_choice() {
    let mut g = game();
    let mut calls = 0;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        calls += 1;
        if calls == 1 {
            Answer::Pick(usize::MAX)
        } else {
            Answer::Pick(r.choices.iter().position(|s| s == "white").unwrap())
        }
    }));
    g.humans.add(P0, h.clone());
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "W");
    assert_eq!(h.asked_kind("choose").len(), 2);
}

#[test]
fn repeated_invalid_human_answers_terminate_with_a_legal_color() {
    let mut g = game();
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Pick(usize::MAX)));
    g.humans.add(P0, h.clone());
    let m = perm(&mut g, P0, MARE);
    assert_eq!(h.asked_kind("choose").len(), 5);
    assert_eq!(chosen(&g, m), "B");
}

#[test]
fn ai_counts_multicolor_cards_across_hand_library_and_graveyard() {
    let mut g = game();
    empty_zones(&mut g, P0);
    let spiral = card(&g, "Growth Spiral");
    let ritual = card(&g, "Dark Ritual");
    g.player_mut(P0).library = vec![spiral];
    g.player_mut(P0).hand = vec![spiral];
    g.player_mut(P0).gy = vec![ritual];
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "U", "two blue/green spells beat one black; WUBRG breaks the U/G tie");
}

#[test]
fn ai_counts_both_commanders_but_excludes_lands_and_exile() {
    let mut g = game();
    empty_zones(&mut g, P0);
    set_commander(&mut g, P0, "Rograkh, Son of Rohgahh");
    let shivan = card(&g, "Shivan Dragon");
    let arbor = card(&g, "Dryad Arbor");
    let ritual = card(&g, "Dark Ritual");
    let pl = g.player_mut(P0);
    pl.cmd2 = Some(shivan);
    pl.cmd2_in_zone = true;
    pl.library = vec![arbor; 10];
    pl.exile = vec![ritual; 10].into();
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "R");
}

#[test]
fn ai_empty_library_and_empty_zones_still_choose_a_legal_color() {
    let mut g = game();
    empty_zones(&mut g, P0);
    let m = perm(&mut g, P0, MARE);
    assert!(["W", "U", "B", "R", "G"].contains(&chosen(&g, m)));
}

#[test]
fn ai_counts_color_indicators_when_only_a_no_mana_cost_spell_remains() {
    let mut g = game();
    empty_zones(&mut g, P0);
    hand(&mut g, P0, &["Resurgent Belief"]);
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "W", "the spec counts colored spells, including color indicators");
}

#[test]
fn bounce_and_recast_choose_again_without_changing_old_object_data() {
    let mut g = game();
    let m = mare(&mut g, P0, "blue");
    zones::bounce(&mut g, m).unwrap();
    choose(&mut g, P0, "red");
    let c = card(&g, MARE);
    assert!(g.player(P0).hand.contains(&c));
    assert!(
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    let m2 = *g.player(P0).perms.last().unwrap();
    assert_ne!(m, m2);
    assert_eq!(chosen(&g, m2), "R");
    assert_eq!(chosen(&g, m), "U");
    event(&mut g, P0, "Shivan Dragon");
    assert_eq!(g.player(P0).life, 41);
}

#[test]
fn phase_in_retains_the_choice_and_does_not_ask_again() {
    let mut g = game();
    let h = choose(&mut g, P0, "red");
    let m = perm(&mut g, P0, MARE);
    g.perm_mut(m).phased = true;
    event(&mut g, P0, "Shivan Dragon");
    assert_eq!(g.player(P0).life, 40);
    g.perm_mut(m).phased = false;
    event(&mut g, P0, "Shivan Dragon");
    assert_eq!(chosen(&g, m), "R");
    assert_eq!(g.player(P0).life, 41);
    assert_eq!(h.asked_kind("choose").len(), 1);
}

#[test]
fn spark_double_chooses_separately_and_gets_its_counter() {
    let mut g = game();
    let original = mare(&mut g, P0, "black");
    choose(&mut g, P0, "green");
    let copy = perm(&mut g, P0, "Spark Double");
    assert_eq!(&*g.perm(copy).name, MARE);
    assert_eq!(chosen(&g, copy), "G");
    assert_eq!(chosen(&g, original), "B");
    assert_eq!(g.perm(copy).plus, 1);
    event(&mut g, P0, "Growth Spiral");
    assert_eq!(g.player(P0).life, 41);
}

#[test]
fn opponents_copy_chooses_for_its_controller_and_only_its_spells_trigger() {
    let mut g = game();
    let original = mare(&mut g, P0, "black");
    choose(&mut g, P1, "red");
    let copy = perm(&mut g, P1, "Clever Impersonator");
    assert_eq!(&*g.perm(copy).name, MARE);
    assert_eq!(chosen(&g, copy), "R");
    assert_eq!(chosen(&g, original), "B");
    event(&mut g, P1, "Dark Ritual");
    event(&mut g, P0, "Shivan Dragon");
    assert_eq!((g.player(P0).life, g.player(P1).life), (40, 40));
    event(&mut g, P1, "Shivan Dragon");
    assert_eq!((g.player(P0).life, g.player(P1).life), (40, 41));
}

#[test]
fn queued_trigger_belongs_to_original_controller_after_theft_and_phasing() {
    let mut g = game();
    let m = mare(&mut g, P0, "black");
    g.resolving += 1;
    event(&mut g, P0, "Dark Ritual");
    assert_eq!(g.player(P0).life, 40);
    assert!(gain_control(&mut g, P1, m, Duration::Permanent));
    g.perm_mut(m).phased = true;
    flush(&mut g);
    assert_eq!((g.player(P0).life, g.player(P1).life), (41, 40), "CR 603.3a");
    g.perm_mut(m).phased = false;
    event(&mut g, P1, "Dark Ritual");
    assert_eq!((g.player(P0).life, g.player(P1).life), (41, 41));
    assert_eq!(chosen(&g, m), "B");
}

#[test]
fn queued_trigger_uses_old_choice_after_blink_and_new_choice() {
    let mut g = game();
    let m = mare(&mut g, P0, "black");
    g.resolving += 1;
    event(&mut g, P0, "Dark Ritual");
    let c = g.perm(m).card();
    zones::exile_perm(&mut g, m).unwrap();
    choose(&mut g, P0, "red");
    let m2 = zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    assert_eq!(chosen(&g, m2), "R");
    flush(&mut g);
    assert_eq!(g.player(P0).life, 41);
}

#[test]
fn two_mares_with_different_choices_each_trigger_once_on_a_multicolor_spell() {
    let mut g = game();
    mare(&mut g, P0, "blue");
    mare(&mut g, P0, "green");
    event(&mut g, P0, "Growth Spiral");
    assert_eq!(g.player(P0).life, 42);
    assert_eq!(g.player(P0).gained_turn.unwrap().1, 2);
}

// A full five-color matrix checks false positives as well as missed triggers. No spell effects run here.
macro_rules! color_probe {
    ($test:ident, $card:expr, $colors:expr) => {
        #[test]
        fn $test() {
            for (label, letter) in [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')] {
                let mut g = game();
                mare(&mut g, P0, label);
                event(&mut g, P0, $card);
                assert_eq!(
                    g.player(P0).life,
                    40 + i32::from($colors.contains(letter)),
                    "{} with {} chosen",
                    $card,
                    label
                );
            }
        }
    };
}

color_probe!(profane_tutor_color_indicator, "Profane Tutor", "B");
color_probe!(slaughter_pact_zero_cost_indicator, "Slaughter Pact", "B");
color_probe!(negation_pact_zero_cost_indicator, "Pact of Negation", "U");
color_probe!(gitaxian_probe_phyrexian_only_cost, "Gitaxian Probe", "U");
color_probe!(resurgent_belief_color_indicator, "Resurgent Belief", "W");
color_probe!(rograkh_zero_cost_indicator, "Rograkh, Son of Rohgahh", "R");
color_probe!(real_cost_does_not_use_identity_of_other_split_face, "Wear // Tear", "R");
color_probe!(multicolor_spell_contains_both_colors, "Growth Spiral", "UG");
color_probe!(hybrid_has_both_colors, "Kitchen Finks", "WG");
color_probe!(phyrexian_with_generic_is_still_black, "Dismember", "B");
color_probe!(x_cost_does_not_give_colorless_spell_a_color, "Walking Ballista", "");
color_probe!(real_colorless_cost_does_not_fall_back, "Sol Ring", "");
color_probe!(all_color_characteristic_defining_ability, "Transguild Courier", "WUBRG");
color_probe!(modal_spell_face_has_its_hybrid_colors, "Bloodsoaked Insight // Sanguine Morass", "BR");

#[test]
#[ignore = "BUG: spell_has_color ignores devoid and gains life for colorless Unfathomable Truths"]
fn devoid_spell_is_colorless_even_though_its_cost_contains_blue() {
    let mut g = game();
    mare(&mut g, P0, "blue");
    cast_hand(&mut g, P0, "Unfathomable Truths");
    assert_eq!(g.player(P0).life, 40, "devoid applies on the stack too (CR 702.114a)");
}

#[test]
fn spells_cast_from_library_and_exile_trigger() {
    for zone in ["lib", "ex"] {
        let mut g = game();
        mare(&mut g, P0, "black");
        let c = take(&mut g, P0, "Dark Ritual");
        if zone == "lib" {
            g.player_mut(P0).library.push(c);
        } else {
            g.player_mut(P0).exile.push(c);
        }
        assert!(
            cast::cast_card(&mut g, P0, c, zone, Ctx::default())
                .map(sim_core::engine::cast::CastOutcome::resolved)
                .unwrap()
        );
        assert_eq!(g.player(P0).life, 41, "cast from {zone}");
    }
}

#[test]
#[ignore = "BUG: documented L1; prepared Bloodletting cast fires no Event::Cast and misses Mare life gain"]
fn prepared_bloodletting_copy_is_a_cast_and_must_trigger_mare_l1() {
    let mut g = game();
    mare(&mut g, P0, "black");
    g.humans = Default::default();
    lands(&mut g, P0, "Swamp", 2, false);
    let leech = perm(&mut g, P0, "Leech Collector // Bloodletting");
    life::gain(&mut g, P0, 1).unwrap();
    let options = g.registry.get(g.perm(leech).card()).unwrap().options.unwrap();
    let opts = options(&mut g, leech, P0, Some(false)).unwrap();
    assert_eq!(opts.len(), 1);
    let before = g.player(P0).life;
    match opts[0].act.clone().unwrap() {
        Action::Ability { src, f, arg } => assert!(f(&mut g, src, P0, arg).unwrap()),
        Action::Plan { f, arg } => assert!(f(&mut g, P0, arg).unwrap()),
        other => panic!("unexpected prepared option: {other:?}"),
    }
    assert_eq!(g.player(P1).life, 38, "the copy actually resolved");
    assert_eq!(g.player(P0).life, before + 1, "casting a copy is still casting a black spell");
}

#[test]
fn activating_an_ability_and_playing_a_land_are_not_casts() {
    let mut g = game();
    mare(&mut g, P0, "green");
    let c = hand(&mut g, P0, &["Dryad Arbor"])[0];
    turn::play_land_card(&mut g, P0, c, "hand").unwrap();
    assert_eq!(g.player(P0).life, 40);
    mare(&mut g, P0, "black");
    lands(&mut g, P0, "Swamp", 2, false);
    let leech = perm(&mut g, P0, "Leech Collector // Bloodletting");
    assert!(!g.perm(leech).data.truthy(DataKey::Prepared));
    // A mana ability adds black mana, but no black spell is cast.
    g.humans = Default::default();
    assert!(parts::pay(&mut g, P0, 0, "B", false).unwrap());
    assert_eq!(g.player(P0).life, 40);
}

#[test]
fn doubled_gain_drains_the_doubled_amount_with_each_bond_hook() {
    for payoff in ["Vito, Thorn of the Dusk Rose", "Sanguine Bond", "Enduring Tenacity", "Marauding Blight-Priest"] {
        let mut g = game();
        perm(&mut g, P0, "The Wind Crystal");
        perm(&mut g, P0, payoff);
        mare(&mut g, P0, "black");
        g.humans = Default::default();
        event(&mut g, P0, "Dark Ritual");
        assert_eq!(g.player(P0).life, 42, "{payoff}");
        assert_eq!(g.player(P0).gained_turn.unwrap().1, 2);
        assert_eq!(g.player(P1).life, if payoff == "Marauding Blight-Priest" { 39 } else { 38 }, "{payoff}");
    }
}

#[test]
fn human_gain_payoff_does_not_make_mare_gain_twice() {
    let mut g = game();
    perm(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    mare(&mut g, P0, "black");
    cast_hand(&mut g, P0, "Dark Ritual");
    assert_eq!(
        (g.player(P0).life, g.player(P1).life),
        (41, 39),
        "one cast must produce exactly one life-gain event and Vito drain"
    );
}

#[test]
fn mare_cast_trigger_offers_a_response_window_before_gaining_life() {
    let mut g = game();
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.prompt == "Diamond Mare: choose a color" {
            Answer::Pick(r.choices.iter().position(|c| c == "black").unwrap())
        } else if &*r.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else {
            Answer::Decline
        }
    }));
    h.set_autopass("all"); // a person is offered priority on their own trigger only in this mode
    g.humans.add(P0, h.clone());
    perm(&mut g, P0, MARE);
    let before = h.asked_kind("priority").len();
    event(&mut g, P0, "Dark Ritual");
    assert!(
        h.asked_kind("priority").len() > before,
        "CR 603.3: the Mare trigger goes on the stack and can be answered"
    );
}

#[test]
fn gain_prevention_at_resolution_blocks_a_queued_trigger_and_all_payoffs() {
    let mut g = game();
    mare(&mut g, P0, "black");
    perm(&mut g, P0, "The Wind Crystal");
    perm(&mut g, P0, "Enduring Tenacity");
    g.resolving += 1;
    event(&mut g, P0, "Dark Ritual");
    perm(&mut g, P1, "Erebos, God of the Dead");
    flush(&mut g);
    assert_eq!((g.player(P0).life, g.player(P1).life), (40, 40));
    assert!(g.player(P0).gained_turn.is_none());
}

#[test]
fn blood_bond_loop_terminates_for_multiple_opponents_and_unwinds_the_guard() {
    let mut g = table(&["sheoldred", "seph", "cloud"]);
    mare(&mut g, P0, "black");
    perm(&mut g, P0, "Exquisite Blood");
    perm(&mut g, P0, "Sanguine Bond");
    event(&mut g, P0, "Dark Ritual");
    assert_eq!(g.resolving, 0); // the loop holds nothing back
    assert!(g.player(P0).life > 40);
    assert!(g.over, "the loop runs until every opponent is dead");
}

#[test]
fn search_clone_preserves_choice_and_does_not_share_permanent_state() {
    let mut g = game();
    let m = mare(&mut g, P0, "green");
    let mut copy = search::clone(&mut g);
    assert_eq!(chosen(&copy, m), "G");
    event(&mut copy, P0, "Growth Spiral");
    assert_eq!(copy.player(P0).life, 41);
    assert_eq!(g.player(P0).life, 40);
    copy.perm_mut(m).phased = true;
    assert!(!g.perm(m).phased);
}

#[test]
fn mare_has_a_generic_playable_priority_and_no_custom_priority_hook() {
    let g = game();
    let c = card(&g, MARE);
    assert!(g.registry.get(c).unwrap().prio.is_none());
    assert!(values::cast_prio(&g, P0, c) > 0);
}

#[test]
fn human_casts_mare_with_mana_and_chooses_as_it_enters() {
    let mut g = game();
    let h = choose(&mut g, P0, "green");
    let c = hand(&mut g, P0, &[MARE])[0];
    g.player_mut(P0).pool.add('C', 2);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(!g.player(P0).hand.contains(&c));
    let m = *g.player(P0).perms.last().unwrap();
    assert_eq!(chosen(&g, m), "G");
    assert_eq!(h.asked_kind("choose").len(), 1);
    assert_eq!(g.player(P0).life, 40, "Mare is colorless and does not trigger itself");
}

#[test]
fn hybrid_paid_entirely_with_green_still_triggers_a_white_mare_once() {
    let mut g = game();
    mare(&mut g, P0, "white");
    g.humans = Default::default();
    lands(&mut g, P0, "Forest", 3, false);
    let c = hand(&mut g, P0, &["Kitchen Finks"])[0];
    assert!(parts::pay_spell(&mut g, P0, c, 1, "GG", false).unwrap());
    assert!(
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert_eq!(g.player(P0).life, 43, "1 from Mare, 2 from Finks; payment does not change color");
}

#[test]
fn human_phyrexian_probe_paid_with_life_is_still_a_blue_spell() {
    let mut g = game();
    mare(&mut g, P0, "blue");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if &*r.kind == "priority" {
            Answer::Decline
        } else if r.prompt.contains("with mana or life") {
            Answer::Pick(r.choices.iter().position(|s| s.contains("life")).unwrap())
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h);
    let c = hand(&mut g, P0, &["Gitaxian Probe"])[0];
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(g.player(P0).life, 39, "pay 2 life, then gain 1 for the blue cast");
}

#[test]
fn force_of_will_pitch_cost_still_triggers_a_blue_mare() {
    let mut g = game();
    mare(&mut g, P0, "blue");
    g.humans = Default::default();
    g.active = Some(P1);
    let fow = hand(&mut g, P0, &["Force of Will", "Counterspell"])[0];
    let pitch = card(&g, "Counterspell");
    let target = card(&g, "Lightning Bolt");
    g.stack_pushes += 1;
    let id = g.stack_pushes;
    g.stack.push(StackItem {
        id,
        controller: P1,
        card: Some(target),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: "Lightning Bolt".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    assert!(stack::cast_counter_spell(&mut g, P0, fow, id).unwrap());
    assert!(g.stack.iter().find(|s| s.id == id).unwrap().countered);
    assert!(g.player(P0).exile.contains(&pitch), "alternative cost was paid");
    assert_eq!(g.player(P0).life, 40, "pay 1 life, gain 1 from Mare");
}

#[test]
fn x_in_a_colorless_spell_does_not_change_its_color() {
    for x in [0, 1, 4] {
        let mut g = game();
        mare(&mut g, P0, "black");
        let c = hand(&mut g, P0, &["Walking Ballista"])[0];
        assert!(
            cast::cast_card(&mut g, P0, c, "hand", Ctx { x, ..Ctx::default() })
                .map(sim_core::engine::cast::CastOutcome::resolved)
                .unwrap()
        );
        assert_eq!(g.player(P0).life, 40, "X = {x}");
    }
}

#[test]
fn ai_counts_second_commander_when_it_breaks_a_color_tie() {
    let mut g = game();
    empty_zones(&mut g, P0);
    set_commander(&mut g, P0, "Shivan Dragon");
    let blue = card(&g, "Growth Spiral");
    g.player_mut(P0).cmd2 = Some(blue);
    g.player_mut(P0).cmd2_in_zone = true;
    let m = perm(&mut g, P0, MARE);
    assert_eq!(chosen(&g, m), "U", "without the second commander, red would be chosen");
}

#[test]
fn colored_x_spell_gains_once_for_casting_independently_of_x() {
    for x in [0, 3] {
        let mut g = game();
        mare(&mut g, P0, "black");
        g.humans = Default::default();
        lands(&mut g, P0, "Swamp", 5, false);
        let c = hand(&mut g, P0, &["Exsanguinate"])[0];
        assert!(parts::pay_spell(&mut g, P0, c, x as u32, "BB", false).unwrap());
        assert!(
            cast::cast_card(&mut g, P0, c, "hand", Ctx { x, ..Ctx::default() })
                .map(sim_core::engine::cast::CastOutcome::resolved)
                .unwrap()
        );
        assert_eq!(g.player(P0).life, 41 + x, "1 from casting, X from resolving");
        assert_eq!(g.player(P1).life, 40 - x);
    }
}

#[test]
#[ignore = "BUG: fused Wear // Tear is read as red only; Mare misses the white half's cast trigger"]
fn fused_wear_tear_is_white_as_well_as_red_when_cast() {
    let mut g = game();
    mare(&mut g, P0, "white");
    g.humans = Default::default();
    lands(&mut g, P0, "Plains", 1, false);
    let artifact = perm(&mut g, P1, "Sol Ring");
    let enchantment = perm(&mut g, P1, "Sanguine Bond");
    let c = hand(&mut g, P0, &["Wear // Tear"])[0];
    assert!(
        cast::cast_card(&mut g, P0, c, "hand", Ctx { target: Some(artifact), ..Ctx::default() })
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert!(!g.perm(artifact).on_bf && !g.perm(enchantment).on_bf, "both halves resolved and the fuse cost was paid");
    assert_eq!(g.player(P0).life, 41, "a fused split spell combines both halves' colors (CR 702.102b, 709.4d)");
}
