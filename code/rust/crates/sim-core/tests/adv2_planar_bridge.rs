//! Second independent pass: only new tests, no production changes.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::values::card_name;
use sim_core::human::human::{AbilityKind, abilities_of, apply};
use sim_core::impls::kr_bridge::{self, BRIDGE, bridge_go, context};
use sim_core::state::{DataKey, Val};
use std::sync::{Arc, Mutex};

fn board(names: &[&str]) -> (Game, PermId) {
    let mut g = table(&["jin_gitaxias", "sauron", "seph", "kefka"]);
    let mut s = (*g.settings).clone();
    s.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(s);
    let b = perm(&mut g, P0, BRIDGE);
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).library = names.iter().map(|n| card(&g, n)).collect();
    (g, b)
}

fn person(g: &mut Game, name: &'static str, yes: bool) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let out = seen.clone();
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r| {
            out.lock().unwrap().push(r.prompt.clone());
            if r.kind == "priority" {
                Answer::Action(json!({"do":"pass"}))
            } else if r.kind == "search" {
                Answer::Pick(r.choices.iter().position(|c| c.contains(name)).unwrap())
            } else if r.prompt.contains("enter as a copy") {
                Answer::Pick(r.choices.iter().position(|c| c.contains("Wurmcoil")).unwrap())
            } else if r.prompt.contains("pay 2 life") {
                if yes { Answer::Yes } else { Answer::No }
            } else if r.prompt.contains("reveal a card") && !yes {
                Answer::Decline
            } else {
                Answer::Pick(0)
            }
        })),
    );
    seen
}

fn human_go(g: &mut Game, b: PermId) -> Option<String> {
    let (_, AbilityKind::Extra(f)) = abilities_of(g, P0, b).unwrap().remove(0) else { panic!("Bridge ability") };
    f(g, P0, b).unwrap()
}

fn fetched_land(g: &Game, name: &str) -> PermId {
    *g.player(P0).lands.iter().find(|&&m| card_name(g, m) == Some(name)).unwrap()
}

#[test]
fn a_single_card_library_is_removed_once_and_consumes_no_shuffle_rng_ai_and_person() {
    for human in [false, true] {
        let (mut g, b) = board(&["Wurmcoil Engine"]);
        let mut expected_rng = g.rng.clone();
        if human {
            person(&mut g, "Wurmcoil Engine", false);
            g.player_mut(P0).pool.art = 8;
            assert_eq!(human_go(&mut g, b), None);
        } else {
            g.player_mut(P0).mana.add_art(8);
            let c = card(&g, "Wurmcoil Engine");
            assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
        }
        assert!(g.player(P0).library.is_empty());
        assert_eq!(perms_named(&g, P0, "Wurmcoil Engine").len(), 1);
        assert_eq!(g.rng.random(), expected_rng.random());
    }
}

#[test]
fn failed_as_enters_replacement_still_shuffles_and_moves_only_one_card() {
    let (mut g, b) = board(&["Mox Diamond", "Wurmcoil Engine", "Sol Ring", "Darksteel Forge"]);
    person(&mut g, "Mox Diamond", false);
    let c = card(&g, "Mox Diamond");
    let mut expected = g.player(P0).library.clone();
    expected.retain(|&x| x != c);
    let mut rng = g.rng.clone();
    rng.shuffle(&mut expected);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    assert!(!has_perm(&g, P0, "Mox Diamond"));
    assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1);
    assert_eq!(g.player(P0).library, expected);
    assert_eq!(g.rng.random(), rng.random());
}

#[test]
fn fetched_copy_keeps_its_physical_card_and_zero_x_creature_dies() {
    let (mut g, b) = board(&["Sculpting Steel"]);
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    person(&mut g, "Sculpting Steel", false);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    let m = perms_named(&g, P0, "Wurmcoil Engine")[0];
    assert_eq!(g.perm(m).phys, Some(card(&g, "Sculpting Steel")));
    assert!(g.perm(m).sick && g.perm(w).on_bf);
    let (mut g, b) = board(&["Walking Ballista"]);
    person(&mut g, "Walking Ballista", false);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    assert!(g.player(P0).gy.contains(&card(&g, "Walking Ballista")));
    assert!(g.player(P0).library.is_empty());
}

#[test]
fn fetch_land_stays_available_to_the_person_without_cracking_it() {
    let (mut g, b) = board(&["Polluted Delta", "Island"]);
    person(&mut g, "Polluted Delta", false);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    let l = fetched_land(&g, "Polluted Delta");
    assert!(!g.perm(l).tapped);
    assert!(g.player(P0).library.contains(&card(&g, "Island")));
    assert!(g.player(P0).gy.is_empty());
}

#[test]
#[ignore = "named limit L10, see PR text: a Bridge-fetched fetch land ignores an opponent's nonbasic-lands-enter-tapped effect"]
fn an_opponents_archon_also_taps_a_fetched_fetch_land() {
    let (mut g, b) = board(&["Polluted Delta"]);
    perm(&mut g, P1, "Archon of Emeria");
    person(&mut g, "Polluted Delta", false);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    assert!(g.perm(fetched_land(&g, "Polluted Delta")).tapped, "Archon's nonbasic-land replacement was bypassed");
}

#[test]
fn conditional_land_checks_existing_lands_and_opponents_replacement() {
    for (island, archon, tapped) in [(false, false, true), (true, false, false), (true, true, true)] {
        let (mut g, b) = board(&["Drowned Catacomb"]);
        if island {
            lands(&mut g, P0, "Island", 1, false);
        }
        if archon {
            perm(&mut g, P1, "Archon of Emeria");
        }
        person(&mut g, "Drowned Catacomb", false);
        g.player_mut(P0).pool.art = 8;
        assert_eq!(human_go(&mut g, b), None);
        assert_eq!(g.perm(fetched_land(&g, "Drowned Catacomb")).tapped, tapped);
    }
}

#[test]
fn conditional_reveal_is_actually_asked_and_honors_the_persons_answer() {
    for reveal in [false, true] {
        let (mut g, b) = board(&["Choked Estuary"]);
        hand(&mut g, P0, &["Island"]);
        let seen = person(&mut g, "Choked Estuary", reveal);
        g.player_mut(P0).pool.art = 8;
        assert_eq!(human_go(&mut g, b), None);
        assert!(seen.lock().unwrap().iter().any(|p| p.contains("reveal a card")));
        assert_eq!(g.perm(fetched_land(&g, "Choked Estuary")).tapped, !reveal);
    }
}

fn shock(yes: bool) -> (Game, Arc<Mutex<Vec<String>>>) {
    let (mut g, b) = board(&["Steam Vents"]);
    let seen = person(&mut g, "Steam Vents", yes);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    (g, seen)
}

#[test]
#[ignore = "named limit L9, see PR text: a Bridge-fetched shock land enters untapped without paying or asking"]
fn declining_shock_payment_makes_the_fetched_land_tapped() {
    let (g, seen) = shock(false);
    assert!(
        g.perm(fetched_land(&g, "Steam Vents")).tapped,
        "declined payment, but land entered untapped; prompts: {:?}",
        seen.lock().unwrap()
    );
    assert_eq!(g.player(P0).life, 40);
}

#[test]
#[ignore = "named limit L9, see PR text: a Bridge-fetched shock land enters untapped without paying or asking"]
fn accepting_shock_payment_costs_two_life() {
    let (g, seen) = shock(true);
    assert!(!g.perm(fetched_land(&g, "Steam Vents")).tapped);
    assert_eq!(g.player(P0).life, 38, "untapped shock cost no life; prompts: {:?}", seen.lock().unwrap());
}

#[test]
fn actual_karn_plus_one_sickness_then_haste_and_a_control_change() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    let k = perm(&mut g, P0, "Karn, the Great Creator");
    g.perm_mut(b).sick = true;
    person(&mut g, "Wurmcoil Engine", false);
    let index = g.player(P0).perms.iter().position(|&m| m == k).unwrap();
    assert_eq!(apply(&mut g, P0, &json!({"do":"use", "perm":index, "ability":0})).unwrap(), None);
    assert!(g.is_creature(b));
    assert!(sim_core::engine::combat::tap_sick(&g, b));
    g.player_mut(P0).pool.art = 8;
    assert!(human_go(&mut g, b).is_some());
    let boots = perm(&mut g, P0, "Swiftfoot Boots");
    g.perm_mut(boots).attached = Some(b);
    assert!(!sim_core::engine::combat::tap_sick(&g, b));
    assert_eq!(human_go(&mut g, b), None);
    assert!(gain_control(&mut g, P1, b, Duration::Permanent));
    g.perm_mut(b).tapped = false;
    g.perm_mut(boots).attached = None;
    assert!(sim_core::engine::combat::tap_sick(&g, b));
    g.player_mut(P1).mana.add_art(8);
    let c = card(&g, "Wurmcoil Engine");
    g.player_mut(P1).library = vec![c];
    assert!(!bridge_go(&mut g, b, P1, c.0 as i64).unwrap());
    assert_eq!(g.player(P1).mana.art(), 8);
}

#[test]
fn artifact_count_includes_bridge_lands_token_permanents_and_aggregate_tokens_once() {
    let (mut g, _) = board(&[]);
    assert_eq!(context(&g, P0, false, 0).arts, 1);
    let l = lands(&mut g, P0, "Darksteel Citadel", 1, false)[0];
    let t = token(&mut g, P0, 1);
    g.perm_mut(t).ttypes.push("artifact".into());
    g.player_mut(P0).tokens.put("Treasure", 2);
    g.player_mut(P0).tokens.put("Clue", 1);
    g.player_mut(P0).tokens.put("Food", 1);
    g.player_mut(P0).tokens.put("Blood", 1);
    assert_eq!(context(&g, P0, false, 0).arts, 8);
    // A land listed in both containers (as after gain_control) must count once.
    g.player_mut(P0).perms.push(l);
    assert_eq!(context(&g, P0, false, 0).arts, 8);
}

#[test]
fn phased_artifact_land_does_not_meet_forges_four_artifact_gate() {
    let (mut g, _) = board(&["Darksteel Forge"]);
    let l = lands(&mut g, P0, "Darksteel Citadel", 1, false)[0];
    lands(&mut g, P0, "Treasure Vault", 1, false);
    g.player_mut(P0).tokens.put("Clue", 1);
    let wipe = card(&g, "Wrath of God");
    g.player_mut(P1).gy.push(wipe);
    assert_eq!(context(&g, P0, false, 0).arts, 4);
    g.perm_mut(l).phased = true;
    let x = context(&g, P0, false, 0);
    assert_eq!(x.arts, 3, "a phased-out land still counts toward the Forge gate");
    assert_eq!(kr_bridge::fetch_value(&g, P0, card(&g, "Darksteel Forge"), &x), 6.0);
}

#[test]
fn real_main_options_keep_an_end_to_end_no_cast_trigger_test() {
    // Positive control: this cast listener really draws when this artifact creature is cast.
    let (mut control, _) = board(&["Wurmcoil Engine", "Sol Ring", "Darksteel Forge"]);
    perm(&mut control, P0, "Beast Whisperer");
    let c = hand(&mut control, P0, &["Wurmcoil Engine"])[0];
    control.player_mut(P0).mana.add_art(8);
    assert!(sim_core::engine::cast::cast_card(&mut control, P0, c, "hand", Default::default()).unwrap());
    assert_eq!(control.player(P0).hand.len(), 1, "positive control must see the cast trigger");
    let (mut g, b) = board(&["Wurmcoil Engine", "Sol Ring", "Darksteel Forge"]);
    perm(&mut g, P0, "Beast Whisperer");
    g.player_mut(P0).mana.add_art(8);
    let options = brain::main_options(&mut g, P0, false).unwrap();
    let o = options.iter().find(|o| o.label == "Planar Bridge: Wurmcoil Engine").unwrap();
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(has_perm(&g, P0, "Wurmcoil Engine"));
    assert!(g.player(P0).hand.is_empty(), "the verified cast listener must not draw for Bridge");
    assert_eq!(sim_core::engine::cast::casts_this_turn(&g, P0), 0);
    assert_eq!(g.player(P0).library.len(), 2);
    assert!(g.perm(b).tapped);
    // A second invocation while tapped must neither pay nor fetch.
    g.player_mut(P0).mana.add_art(8);
    let c = card(&g, "Sol Ring");
    assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert_eq!(g.player(P0).mana.art(), 8);
}

#[test]
fn opponent_karn_and_named_needle_block_both_public_option_paths() {
    for needle in [false, true] {
        let (mut g, b) = board(&["Wurmcoil Engine"]);
        let lock = perm(&mut g, P1, if needle { "Pithing Needle" } else { "Karn, the Great Creator" });
        if needle {
            let c = card(&g, BRIDGE);
            g.perm_mut(lock).data.set(DataKey::Imprint, Val::Card(c));
        }
        g.player_mut(P0).mana.add_art(8);
        g.player_mut(P0).pool.art = 8;
        assert!(sim_core::cardcode::ability_locked(&g, b, P0));
        let c = card(&g, "Wurmcoil Engine");
        assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
        person(&mut g, "Wurmcoil Engine", false);
        assert!(abilities_of(&mut g, P0, b).unwrap().is_empty());
        assert_eq!(g.player(P0).pool.art, 8);
        assert!(!g.perm(b).tapped);
    }
}

#[test]
fn workshop_spell_only_mana_cannot_pay_bridge_but_karn_mana_can() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    lands(&mut g, P0, "Mishra's Workshop", 3, false);
    let c = card(&g, "Wurmcoil Engine");
    assert!(!bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    g.player_mut(P0).mana.add_art(8);
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
#[ignore = "named limit L8, see PR text: the Bridge can be tapped for Urza's mana and again for its own {T}; needs the shared mana planner to reserve the source"]
fn bridge_cannot_be_tapped_for_urza_mana_and_its_own_activation() {
    let (mut g, b) = board(&["Wurmcoil Engine"]);
    perm(&mut g, P0, "Urza, Lord High Artificer");
    for m in g.player(P0).perms.clone() {
        if m != b {
            g.perm_mut(m).tapped = true;
        }
    }
    g.player_mut(P0).mana.add_art(7);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 8, "Bridge is the eighth mana via Urza");
    let options = brain::main_options(&mut g, P0, false).unwrap();
    let o = options.iter().find(|o| o.label == "Planar Bridge: Wurmcoil Engine").unwrap();
    let activated = act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap();
    eprintln!(
        "activation={activated}, Bridge tapped={}, restricted mana={}, fetched={}",
        g.perm(b).tapped,
        g.player(P0).mana.art(),
        has_perm(&g, P0, "Wurmcoil Engine")
    );
    assert!(!activated, "Bridge was tapped both for mana and for its own tap cost");
    assert_eq!(g.player(P0).mana.art(), 7);
    assert!(!g.perm(b).tapped);
}

#[test]
fn a_copied_bridge_uses_its_controllers_library_and_mana() {
    let mut g = table(&["jin_gitaxias", "sauron", "seph", "kefka"]);
    let original = perm(&mut g, P1, BRIDGE);
    let b = perm(&mut g, P0, "Sculpting Steel");
    assert_eq!(g.perm(b).name, BRIDGE);
    assert_eq!(g.perm(b).phys, Some(card(&g, "Sculpting Steel")));
    let c = card(&g, "Wurmcoil Engine");
    g.player_mut(P0).library = vec![c];
    let theirs = g.player(P1).library.clone();
    g.player_mut(P0).mana.add_art(8);
    assert!(bridge_go(&mut g, b, P0, c.0 as i64).unwrap());
    assert!(has_perm(&g, P0, "Wurmcoil Engine"));
    assert_eq!(g.player(P1).library, theirs);
    assert!(!g.perm(original).tapped);
}

#[test]
fn fetched_planeswalker_enters_with_replaced_loyalty() {
    let (mut g, b) = board(&["Karn, the Great Creator"]);
    perm(&mut g, P0, "Doubling Season");
    person(&mut g, "Karn, the Great Creator", false);
    g.player_mut(P0).pool.art = 8;
    assert_eq!(human_go(&mut g, b), None);
    let k = perms_named(&g, P0, "Karn, the Great Creator")[0];
    assert_eq!(g.perm(k).loyalty, Some(10));
    assert!(g.player(P0).library.is_empty());
}
