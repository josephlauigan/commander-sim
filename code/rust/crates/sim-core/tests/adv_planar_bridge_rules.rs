//! Independent regression probes; production code and the author's tests are unchanged.
mod play_common;
use play_common::*;
use sim_core::ai::brain::{self, Situation};
use sim_core::engine::values::card_name;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::impls::kr_bridge::{self, BRIDGE, bridge_go, context, fetch_value};
use sim_core::state::{DataKey, Val};

fn board(names: &[&str]) -> (Game, PermId) {
    let mut g = table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"]);
    g.settings = Arc::new({
        let mut s = (*g.settings).clone();
        s.profile = sim_core::settings::Profile::Loose;
        s
    });
    let b = perm(&mut g, P0, BRIDGE);
    g.player_mut(P0).library = names.iter().map(|n| card(&g, n)).collect();
    (g, b)
}

use std::sync::Arc;

fn ai_options(g: &mut Game, b: PermId, post: Option<bool>) -> Vec<sim_core::hooks::Opt> {
    let f = g.registry.get(card(g, BRIDGE)).unwrap().options.unwrap();
    f(g, b, P0, post).unwrap()
}

fn human_activate(g: &mut Game, b: PermId, pick: Option<&'static str>) -> Option<String> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.kind == "search" {
            return pick
                .map_or(Answer::Decline, |n| Answer::Pick(r.choices.iter().position(|c| c.contains(n)).unwrap()));
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h);
    let mut options = abilities_of(g, P0, b).unwrap();
    assert_eq!(options.len(), 1, "the Bridge must be listed once");
    let (_, AbilityKind::Extra(f)) = options.remove(0) else { panic!("practice ability missing") };
    f(g, P0, b).unwrap()
}

#[test]
fn angel_danger_starts_at_half_life_as_documented() {
    let (mut g, _) = board(&["Platinum Angel", "Wurmcoil Engine"]);
    // 100 ground power / three opponents * 0.6 = 20 incoming, exactly half of 40 life.
    token(&mut g, P1, 100);
    let s = Situation::new(&g, P0);
    assert_eq!(s.incoming, 20.0);
    assert!(!s.combo_near);
    let x = context(&g, P0, false, 0);
    assert!(x.danger, "half-life danger was ignored (ratio {})", s.danger);
    assert_eq!(fetch_value(&g, P0, card(&g, "Platinum Angel"), &x), 90.0);
}

#[test]
fn ai_refuses_to_tap_an_animated_summoning_sick_bridge() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    g.perm_mut(b).data.set(DataKey::Anim, Val::Bool(true));
    g.perm_mut(b).sick = true;
    g.perm_mut(b).pow = 6;
    g.perm_mut(b).tgh = 6;
    g.player_mut(P0).mana.add_art(8);
    assert!(g.is_creature(b));
    assert!(sim_core::engine::combat::tap_sick(&g, b));
    let c = card(&g, "Wurmcoil Engine");
    assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap(), "an animated sick Bridge activated");
    assert_eq!(g.player(P0).mana.art(), 8);
    assert!(!g.perm(b).tapped);
}

#[test]
fn human_refuses_to_tap_an_animated_summoning_sick_bridge() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    g.perm_mut(b).data.set(DataKey::Anim, Val::Bool(true));
    g.perm_mut(b).sick = true;
    g.perm_mut(b).pow = 6;
    g.perm_mut(b).tgh = 6;
    g.player_mut(P0).pool.art = 8;
    assert!(g.is_creature(b));
    assert!(sim_core::engine::combat::tap_sick(&g, b));
    assert!(human_activate(&mut g, b, Some("Wurmcoil Engine")).is_some(), "an animated sick Bridge activated");
    assert_eq!(g.player(P0).pool.art, 8);
    assert!(!g.perm(b).tapped);
}

#[test]
fn human_fetching_duplicate_dark_depths_obeys_legend_rule() {
    let (mut g, b) = board(&["Dark Depths"]);
    let d = lands(&mut g, P0, "Dark Depths", 1, false)[0];
    g.perm_mut(d).orig = P1; // the existing copy was taken from another player
    // lands() removes a library copy; restore the second physical copy for this legal search state.
    let c = card(&g, "Dark Depths");
    g.player_mut(P0).library = vec![c];
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_activate(&mut g, b, Some("Dark Depths")), None);
    let live =
        g.player(P0).lands.iter().filter(|&&l| g.perm(l).on_bf && card_name(&g, l) == Some("Dark Depths")).count();
    assert_eq!(live, 1, "both legendary lands survived the fetch state check");
    assert!(g.player(P0).gy.contains(&c));
}

#[test]
fn ai_spends_restricted_mana_before_ordinary_sources() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    let ls = lands(&mut g, P0, "Wastes", 8, false);
    g.player_mut(P0).mana.add_art(8);
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert_eq!(g.player(P0).mana.art(), 0);
    assert!(ls.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn human_spends_restricted_mana_before_ordinary_pool() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    g.player_mut(P0).pool.art = 8;
    pool(&mut g, P0, &[('U', 8)]);
    assert_eq!(human_activate(&mut g, b, Some("Wurmcoil Engine")), None);
    assert_eq!(g.player(P0).pool.art, 0);
    assert_eq!(pool_total(&g, P0), 8);
}

#[test]
fn mixed_mana_and_both_reducers_charge_five() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    perm(&mut g, P0, "Forensic Gadgeteer");
    let a = perm(&mut g, P0, "Power Artifact");
    g.perm_mut(a).attached = Some(b);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    assert_eq!(kr_bridge::cost(&g, P0, b), 5);
    g.player_mut(P0).mana.add_art(3);
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert_eq!(g.player(P0).mana.art(), 0);
    assert!(ls.iter().all(|&l| g.perm(l).tapped));
}

#[test]
fn human_both_reducers_charge_five_and_label_matches() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    perm(&mut g, P0, "Forensic Gadgeteer");
    let a = perm(&mut g, P0, "Power Artifact");
    g.perm_mut(a).attached = Some(b);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    assert!(abilities_of(&mut g, P0, b).unwrap()[0].0.starts_with("{5}, {T}"));
    g.player_mut(P0).pool.art = 5;
    assert_eq!(human_activate(&mut g, b, Some("Wurmcoil Engine")), None);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn unavailable_sources_refuse_without_spending() {
    for state in ["tapped", "neutered", "phased", "gone", "opponents", "locked"] {
        let (mut g, b) = board(&["Wurmcoil Engine"]);
        match state {
            "tapped" => g.perm_mut(b).tapped = true,
            "neutered" => g.perm_mut(b).neutered = true,
            "phased" => g.perm_mut(b).phased = true,
            "gone" => g.perm_mut(b).on_bf = false,
            "opponents" => g.perm_mut(b).owner = P1,
            "locked" => {
                perm(&mut g, P1, "Karn, the Great Creator");
            }
            _ => unreachable!(),
        }
        g.player_mut(P0).mana.add_art(8);
        let c = card(&g, "Wurmcoil Engine");
        assert!(ai_options(&mut g, b, Some(false)).is_empty(), "{state}");
        assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap(), "{state}");
        assert_eq!(g.player(P0).mana.art(), 8, "{state}");
    }
}

#[test]
fn no_permanent_and_empty_libraries_offer_no_ai_activation() {
    for ns in [vec![], vec!["Kozilek's Command", "All Is Dust"]] {
        let (mut g, b) = board(&ns);
        g.player_mut(P0).mana.add_art(8);
        assert!(ai_options(&mut g, b, Some(false)).is_empty());
    }
}

#[test]
fn vanished_choice_is_replaced_without_panic_or_instant_fetch() {
    for arg in [-1, i64::MAX, 65536] {
        let (mut g, b) = board(&["Wurmcoil Engine", "Kozilek's Command"]);
        g.player_mut(P0).mana.add_art(8);
        assert!(bridge_go(&mut g, b, P0, arg).unwrap());
        assert!(has_perm(&g, P0, "Wurmcoil Engine"));
        assert_eq!(g.player(P0).library, vec![card(&g, "Kozilek's Command")]);
    }
    let (mut g, b) = board(&["Blightsteel Colossus", "Wurmcoil Engine"]);
    g.player_mut(P0).mana.add_art(8);
    let old = card(&g, "Blightsteel Colossus");
    g.player_mut(P0).library.retain(|&c| c != old);
    assert!(bridge_go(&mut g, b, P0, old.0 as i64).unwrap());
    assert!(has_perm(&g, P0, "Wurmcoil Engine"));
}

#[test]
fn duplicate_named_card_removes_only_one_copy_and_cannot_activate_twice() {
    let (mut g, b) = board(&["Wurmcoil Engine", "Wurmcoil Engine"]);
    g.player_mut(P0).mana.add_art(16);
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert_eq!(g.player(P0).library, vec![c]);
    assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert_eq!(g.player(P0).mana.art(), 8);
}

#[test]
fn no_cast_triggers_sick_creature_and_no_commander_from_command_zone() {
    let (mut g, b) = board(&["Kozilek, Butcher of Truth"]);
    g.player_mut(P0).mana.add_art(8);
    let c = card(&g, "Kozilek, Butcher of Truth");
    let cmd = g.player(P0).cmd;
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    let k = perms_named(&g, P0, "Kozilek, Butcher of Truth")[0];
    assert!(g.perm(k).sick);
    assert!(g.player(P0).hand.is_empty());
    assert!(!g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(cmd)));
}

#[test]
fn human_find_nothing_shuffles_even_without_eligible_cards() {
    let (mut g, b) = board(&["Kozilek's Command", "All Is Dust", "Kozilek's Command", "All Is Dust"]);
    g.player_mut(P0).pool.art = 8;
    let mut expected_rng = g.rng.clone();
    let mut expected_lib = g.player(P0).library.clone();
    expected_rng.shuffle(&mut expected_lib);
    assert_eq!(human_activate(&mut g, b, None), None);
    assert_eq!(g.player(P0).library, expected_lib);
    assert_eq!(g.rng, expected_rng);
    assert!(g.perm(b).tapped);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn fetched_depths_has_ten_ice_counters_and_stage_combo_still_runs_both_ways() {
    for (out, fetched) in [("Thespian's Stage", "Dark Depths"), ("Dark Depths", "Thespian's Stage")] {
        let (mut g, b) = board(&[fetched]);
        lands(&mut g, P0, out, 1, false);
        g.player_mut(P0).mana.add_art(10);
        let c = card(&g, fetched);
        assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
        let d = g.player(P0).lands.iter().copied().find(|&l| card_name(&g, l) == Some("Dark Depths")).unwrap();
        assert_eq!(sim_core::impls::t12_windgrace::ice(&g, d), 10);
        let combo = &sim_core::impls::t12_windgrace::COMBOS[0];
        assert!((combo.ready)(&g, P0).0);
        assert!((combo.steps[0].run)(&mut g, P0).unwrap());
        assert!(has_perm(&g, P0, "Marit Lage"));
    }
}

#[test]
fn named_never_cards_lone_combo_halves_and_legendary_twins_are_not_ai_picks() {
    for n in [
        "The One Ring",
        "Walking Ballista",
        "Dark Depths",
        "Thespian's Stage",
        "Mycosynth Lattice",
        "Ulamog, the Defiler",
    ] {
        let (g, _) = board(&[n]);
        assert_eq!(fetch_value(&g, P0, card(&g, n), &context(&g, P0, false, 0)), 0.0, "{n}");
    }
    for n in [
        BRIDGE,
        "Karn, the Great Creator",
        "Emrakul, the Exigent Doom",
        "Kozilek, Butcher of Truth",
        "Ulamog, the Defiler",
    ] {
        let (mut g, _) = board(&[]);
        if n != BRIDGE {
            perm(&mut g, P0, n);
        }
        assert_eq!(fetch_value(&g, P0, card(&g, n), &context(&g, P0, false, 0)), 0.0, "{n}");
    }
}

#[test]
fn ai_selects_only_once_in_main_options() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    g.player_mut(P0).mana.add_art(8);
    let os = brain::main_options(&mut g, P0, false).unwrap();
    assert_eq!(os.iter().filter(|o| o.label.starts_with("Planar Bridge:")).count(), 1);
    assert!(!g.perm(b).tapped);
}

#[test]
fn human_fetched_land_keeps_its_enters_tapped_rule() {
    let (mut g, b) = board(&["Myriad Landscape"]);
    g.player_mut(P0).pool.art = 8;
    let c = card(&g, "Myriad Landscape");
    assert!(sim_core::engine::turn::land_enters_tapped(&g, P0, c));
    assert_eq!(human_activate(&mut g, b, Some("Myriad Landscape")), None);
    let l = g.player(P0).lands[0];
    assert_eq!(card_name(&g, l), Some("Myriad Landscape"));
    assert!(g.perm(l).tapped, "the fetched land ignored its printed enters-tapped rule");
}

#[test]
fn forge_gate_counts_artifact_tokens() {
    let (mut g, _) = board(&["Darksteel Forge", "Wurmcoil Engine"]);
    sim_core::engine::zones::make_artifact_tokens(&mut g, P0, "Clue", 3).unwrap();
    let w = card(&g, "Wrath of God");
    g.player_mut(P1).gy.push(w);
    assert_eq!(sim_core::impls::karn::artifacts(&g, P0), 4);
    let x = context(&g, P0, false, 0);
    assert!(x.wipe);
    assert_eq!(x.arts, 4, "the Forge gate ignored three artifact tokens");
    assert_eq!(fetch_value(&g, P0, card(&g, "Darksteel Forge"), &x), 80.0);
}

#[test]
fn forge_gate_counts_artifact_lands() {
    let (mut g, _) = board(&["Darksteel Forge"]);
    let ls = lands(&mut g, P0, "Darksteel Citadel", 3, false);
    assert!(ls.iter().all(|&l| sim_core::engine::values::is_artifact_perm(&g, l)));
    let w = card(&g, "Wrath of God");
    g.player_mut(P1).gy.push(w);
    let x = context(&g, P0, false, 0);
    assert_eq!(x.arts, 4, "three artifact lands were not counted");
    assert_eq!(fetch_value(&g, P0, card(&g, "Darksteel Forge"), &x), 80.0);
}

#[test]
fn stale_ai_choice_rechecks_the_minimum_value_before_spending() {
    let (mut g, b) = board(&["Wurmcoil Engine", "Darksteel Forge"]);
    g.player_mut(P0).mana.add_art(8);
    let options = ai_options(&mut g, b, Some(false));
    assert_eq!(options.len(), 1);
    let c = card(&g, "Wurmcoil Engine");
    g.player_mut(P0).library.retain(|&x| x != c);
    assert_eq!(fetch_value(&g, P0, card(&g, "Darksteel Forge"), &context(&g, P0, false, 0)), 6.0);
    assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap(), "spent eight on a value-6 fallback");
    assert_eq!(g.player(P0).mana.art(), 8);
    assert!(!g.perm(b).tapped);
}

#[test]
fn counterspell_cannot_counter_the_bridge_ability_or_its_fetched_creature() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    hand(&mut g, P1, &["Counterspell"]);
    lands(&mut g, P1, "Island", 2, false);
    g.player_mut(P0).mana.add_art(8);
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert!(has_perm(&g, P0, "Wurmcoil Engine"));
    assert!(g.player(P1).hand.contains(&card(&g, "Counterspell")));
    assert!(g.stack.is_empty());
}

#[test]
fn tidebinder_counters_search_after_costs_and_prevents_shuffle() {
    let (mut g, b) = board(&["Wurmcoil Engine", "Wastes", "Wastes"]);
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    pool(&mut g, P1, &[('U', 3)]);
    let mut answered = false;
    g.humans.add(
        P1,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" && r.prompt.contains("search for a permanent card") && !answered {
                answered = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else if r.prompt.contains("counter which ability") {
                Answer::Pick(0)
            } else if r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Decline
            }
        })),
    );
    g.player_mut(P0).mana.add_art(8);
    let lib = g.player(P0).library.clone();
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert!(has_perm(&g, P1, "Tishana's Tidebinder"), "the response must actually have happened");
    assert!(!has_perm(&g, P0, "Wurmcoil Engine"));
    assert_eq!(g.player(P0).library, lib);
    assert!(g.perm(b).tapped);
    assert!(g.perm(b).neutered);
    assert_eq!(g.player(P0).mana.art(), 0);
    assert!(g.stack.is_empty());
}

#[test]
fn mindcensor_searches_top_four_and_never_fetches_the_hidden_finisher() {
    let (mut g, b) = board(&["Blightsteel Colossus", "Wastes", "Wastes", "Wastes", "Wurmcoil Engine"]);
    perm(&mut g, P1, "Aven Mindcensor");
    perm(&mut g, P0, "Lightning Greaves");
    g.player_mut(P0).mana.add_art(8);
    let c = card(&g, "Blightsteel Colossus");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert!(has_perm(&g, P0, "Wurmcoil Engine"));
    assert!(!has_perm(&g, P0, "Blightsteel Colossus"));
}

#[test]
fn human_fetch_completes_tron_and_makes_seven_mana() {
    let (mut g, b) = board(&["Urza's Tower"]);
    lands(&mut g, P0, "Urza's Mine", 1, false);
    lands(&mut g, P0, "Urza's Power Plant", 1, false);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_activate(&mut g, b, Some("Urza's Tower")), None);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 7);
}

#[test]
fn karn_mana_survives_phase_boundaries_after_activation() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    g.player_mut(P0).mana.add_art(11);
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    sim_core::engine::turn::end_step_pools(&mut g);
    assert_eq!(g.player(P0).mana.art(), 3);
    g.player_mut(P0).pool.art = 3;
    sim_core::engine::turn::step_start(&mut g, P1).unwrap();
    assert_eq!(g.player(P0).mana.art(), 0, "the next turn clears Karn's AI mana");
    assert_eq!(g.player(P0).pool.art, 0, "the next turn clears Karn's practice mana");
}

#[test]
fn bridge_goldfish_finishes_two_seeded_games_without_work_exhaustion() {
    use sim_core::engine::turn::{run_rounds, setup_game};
    use sim_core::settings::{AiMode, Profile, Settings};
    for seed in [500000, 500001] {
        let db = db();
        let mut seats = vec![seat_spec("jin_gitaxias_retired")];
        seats.extend(sim_core::goldfish::inert_seats(&db, 3).unwrap());
        let settings = Arc::new(Settings::new(Profile::Loose, AiMode::Adaptive, 1.0));
        let mut g = setup_game(db, registry(), settings, seed, &seats, false);
        let b = perm(&mut g, P0, BRIDGE);
        let c = card(&g, "Wurmcoil Engine");
        g.player_mut(P0).library.retain(|&x| x != c);
        g.player_mut(P0).library.push(c);
        g.player_mut(P0).mana.add_art(8);
        assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
        run_rounds(&mut g, 3);
        assert!(!g.stopped, "seed {seed}: engine work exhausted ({})", g.work);
        assert!(g.winner.is_some(), "seed {seed}: no terminal result");
        assert!(g.stack.is_empty(), "seed {seed}: unfinished stack");
        eprintln!(
            "goldfish seed={seed} AI=adaptive profile=loose rounds={} work={} result={:?}",
            g.round, g.work, g.wintype
        );
    }
}

#[test]
fn ai_finishes_shuffling_before_the_enter_trigger_draws() {
    let (mut g, b) = board(&[
        "Wastes",
        "All Is Dust",
        "Wurmcoil Engine",
        "Kozilek's Command",
        "Darksteel Forge",
        "The Mightstone and Weakstone",
    ]);
    let c = card(&g, "The Mightstone and Weakstone");
    let mut lib = g.player(P0).library.clone();
    lib.retain(|&x| x != c);
    let mut rng = g.rng.clone();
    rng.shuffle(&mut lib);
    let expected = [lib.pop().unwrap(), lib.pop().unwrap()];
    g.player_mut(P0).mana.add_art(8);
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert_eq!(
        g.player(P0).hand,
        expected,
        "the enter trigger resolves after Bridge finishes resolving, including its shuffle"
    );
}

#[test]
fn a_new_noncreature_bridge_and_an_animated_bridge_with_haste_can_activate() {
    for animated in [false, true] {
        for human in [false, true] {
            let (mut g, b) = board(&["Wurmcoil Engine"]);
            g.perm_mut(b).sick = true;
            if animated {
                g.perm_mut(b).data.set(DataKey::Anim, Val::Bool(true));
                g.perm_mut(b).pow = 6;
                g.perm_mut(b).tgh = 6;
                let boots = perm(&mut g, P0, "Swiftfoot Boots");
                g.perm_mut(boots).attached = Some(b);
            }
            assert!(!sim_core::engine::combat::tap_sick(&g, b));
            if human {
                g.player_mut(P0).pool.art = 8;
                assert_eq!(human_activate(&mut g, b, Some("Wurmcoil Engine")), None);
            } else {
                g.player_mut(P0).mana.add_art(8);
                let c = card(&g, "Wurmcoil Engine");
                assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
            }
            assert!(has_perm(&g, P0, "Wurmcoil Engine"));
        }
    }
}

#[test]
fn human_can_pay_and_find_nothing_in_an_empty_library() {
    let (mut g, b) = board(&[]);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_activate(&mut g, b, None), None);
    assert!(g.perm(b).tapped);
    assert_eq!(pool_total(&g, P0), 0);
    assert!(g.player(P0).library.is_empty());
}

#[test]
fn ai_failed_search_still_shuffles_on_resolution() {
    let (mut g, b) =
        board(&["Wurmcoil Engine", "Kozilek's Command", "All Is Dust", "Kozilek's Command", "All Is Dust"]);
    let mut rng = g.rng.clone();
    let mut lib = g.player(P0).library.clone();
    rng.shuffle(&mut lib);
    g.player_mut(P0).mana.add_art(8);
    // The opponent changes the searchable cards in response, AFTER the eight has been paid.
    hand(&mut g, P1, &["Aven Mindcensor"]);
    pool(&mut g, P1, &[('W', 3)]);
    let mut answered = false;
    g.humans.add(
        P1,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" && r.prompt.contains("search for a permanent card") && !answered {
                answered = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else if r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Decline
            }
        })),
    );
    let c = card(&g, "Wurmcoil Engine");
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert!(has_perm(&g, P1, "Aven Mindcensor"));
    assert!(!has_perm(&g, P0, "Wurmcoil Engine"));
    assert_eq!(g.player(P0).library, lib);
    assert_eq!(g.rng, rng);
}

/// the practice path shuffles inside `choices::search`, before the card enters: the enters trigger draws from the shuffled
/// library (the same order the AI path now uses)
#[test]
fn human_finishes_shuffling_before_the_enter_trigger_draws() {
    let (mut g, b) = board(&[
        "Wastes",
        "All Is Dust",
        "Wurmcoil Engine",
        "Kozilek's Command",
        "Darksteel Forge",
        "The Mightstone and Weakstone",
    ]);
    let c = card(&g, "The Mightstone and Weakstone");
    let mut lib = g.player(P0).library.clone();
    lib.retain(|&x| x != c);
    let mut rng = g.rng.clone();
    rng.shuffle(&mut lib);
    let expected = [lib.pop().unwrap(), lib.pop().unwrap()];
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_activate(&mut g, b, Some("The Mightstone and Weakstone")), None);
    assert_eq!(g.player(P0).hand, expected, "the enters trigger drew from an unshuffled library");
}

/// just under the half-life bar (19.6 incoming of 40 life, ratio 0.49) the Angel stays at its safe-board value
#[test]
fn angel_danger_just_below_half_life_stays_at_the_safe_value() {
    let (mut g, _) = board(&["Platinum Angel", "Wurmcoil Engine"]);
    token(&mut g, P1, 98);
    let s = Situation::new(&g, P0);
    assert!((s.danger - 0.49).abs() < 1e-9, "fixture ratio is {}", s.danger);
    assert!(!s.combo_near);
    let x = context(&g, P0, false, 0);
    assert!(!x.danger, "a ratio of 0.49 counted as danger");
    assert_eq!(fetch_value(&g, P0, card(&g, "Platinum Angel"), &x), 25.0);
}
