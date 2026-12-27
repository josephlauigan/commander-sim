//! Independent attacks on de436b1b9..288b5160a. Ignored cases are demonstrated open defects.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{cast, life, removal, stack, turn, values, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::human::{Target, choices};
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const RED: &str = "krenko-mono-red-goblins";

fn game() -> Game {
    let mut g = table(&[KR, RED, "captain_sisay"]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
        let cmds: Vec<_> = g.player(q).cmds_in_zone().collect();
        for c in cmds {
            g.player_mut(q).set_cmd_zone(c, false);
        }
    }
    g
}

fn body(g: &mut Game, p: PlayerId, t: i32) -> PermId {
    let m = token(g, p, 1);
    g.perm_mut(m).tgh = t;
    m
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn yes(g: &mut Game, p: PlayerId) {
    g.humans.add(
        p,
        Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" {
                Answer::Action(serde_json::json!({"do":"pass"}))
            } else if r.choices.is_empty() {
                Answer::Cancel
            } else {
                Answer::Pick(r.choices.iter().position(|s| s.contains("Krenko")).unwrap_or(0))
            }
        })),
    );
}

fn resolve(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    for col in ['W', 'U', 'B', 'R', 'G'] {
        g.player_mut(p).pool.add(col, 12);
    }
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    settle(g);
}

#[test]
fn damage_paths_apply_opposing_multipliers_once() {
    for path in ["aimed", "removal", "direct", "batch", "strike"] {
        let mut g = game();
        perm(&mut g, P, "Fiery Emancipation");
        perm(&mut g, P, "Gisela, Blade of Goldnight");
        g.player_mut(Q).stagger = Some((P, g.player(P).turns));
        let s = body(&mut g, P, 5);
        let m = body(&mut g, Q, 100);
        let d = match path {
            "aimed" => life::aimed_damage(&mut g, P, Some(s), m, 2, None).unwrap(),
            "removal" => life::removal_damage(&mut g, P, Some(s), m, 2, None).unwrap(),
            "direct" => {
                removal::apply_removal(&mut g, Some(P), m, "dmg2", None).unwrap();
                life::marked(&g, m)
            }
            "batch" => life::damage_creatures(&mut g, P, Some(s), &[(m, 2)]).unwrap(),
            _ => {
                assert!(!life::strike(&mut g, P, Some(s), m, 2).unwrap());
                life::marked(&g, m)
            }
        };
        assert_eq!((d, life::marked(&g, m)), (24, 24), "{path}: {:?}", g.log);
    }
}

#[test]
#[ignore = "advs8: removal damage to an own creature is not multiplied, open"]
fn self_damage_uses_the_same_fiery_multiplier_in_every_path() {
    let mut got = vec![];
    for path in ["aimed", "removal", "direct", "batch", "strike"] {
        let mut g = game();
        perm(&mut g, P, "Fiery Emancipation");
        let s = body(&mut g, P, 5);
        let m = body(&mut g, P, 20);
        match path {
            "aimed" => {
                life::aimed_damage(&mut g, P, Some(s), m, 2, None).unwrap();
            }
            "removal" => {
                life::removal_damage(&mut g, P, Some(s), m, 2, None).unwrap();
            }
            "direct" => removal::apply_removal(&mut g, Some(P), m, "dmg2", None).unwrap(),
            "batch" => {
                life::damage_creatures(&mut g, P, Some(s), &[(m, 2)]).unwrap();
            }
            _ => {
                life::strike(&mut g, P, Some(s), m, 2).unwrap();
            }
        }
        got.push((path, life::marked(&g, m)));
    }
    assert!(got.iter().all(|x| x.1 == 6), "{got:?}");
}

#[test]
#[ignore = "advs8: Trance Kuja's doubling is missing from the damage helpers, open"]
fn source_damage_helpers_apply_trance_kuja_to_a_wizard() {
    let mut g = game();
    let k = perm(&mut g, P, "Kuja, Genome Sorcerer // Trance Kuja, Fate Defied");
    g.perm_mut(k).data.set(DataKey::Flipped, Val::Bool(true));
    let s = perm(&mut g, P, "Niv-Mizzet, Parun");
    let m = body(&mut g, Q, 10);
    assert_eq!(life::damage_creatures(&mut g, P, Some(s), &[(m, 1)]).unwrap(), 2);
    assert_eq!(life::marked(&g, m), 2);
}

#[test]
fn surviving_wither_with_doubling_season_rechecks_zero_toughness() {
    let mut g = game();
    perm(&mut g, Q, "Doubling Season");
    let s = body(&mut g, P, 4);
    g.perm_mut(s).eot_kw.push("wither");
    let m = body(&mut g, Q, 3);
    assert_eq!(life::aimed_damage(&mut g, P, Some(s), m, 2, None).unwrap(), 2);
    assert!(!g.perm(m).on_bf, "four -1/-1 counters leave no toughness");
}

#[test]
#[ignore = "advs8: wither counters are put by the creature's controller, not the source's, open"]
fn wither_replacement_reads_the_damage_sources_controller() {
    let mut g = game();
    perm(&mut g, P, "Vorinclex, Monstrous Raider");
    let s = body(&mut g, P, 4);
    g.perm_mut(s).eot_kw.push("wither");
    let m = body(&mut g, Q, 10);
    life::damage_creatures(&mut g, P, Some(s), &[(m, 2)]).unwrap();
    assert_eq!(g.perm(m).plus, -4, "the source controller puts the counters, CR 120.3d");
}

#[test]
#[ignore = "advs8: lethal wither damage destroys though no counter is put, open"]
fn wither_does_not_destroy_a_creature_when_melira_stops_its_counters() {
    let mut g = game();
    perm(&mut g, Q, "Melira, Sylvok Outcast");
    let s = body(&mut g, P, 4);
    // Melira removes infect from opposing creatures, so use wither, which she does not remove.
    g.perm_mut(s).eot_kw.push("wither");
    let m = body(&mut g, Q, 2);
    assert_eq!(life::removal_damage(&mut g, P, Some(s), m, 2, None).unwrap(), 2);
    assert!(g.perm(m).on_bf, "neither counters nor marked damage were put on it: {:?}", g.log);
    assert_eq!(g.perm(m).plus, 0);
}

#[test]
fn repeated_hits_to_one_creature_form_one_death_event() {
    let mut g = game();
    let s = body(&mut g, P, 3);
    let m = body(&mut g, Q, 3);
    let a = perm(&mut g, Q, "Blood Artist");
    let out = life::damage_by_sources(&mut g, P, &[(Some(s), m, 2), (Some(s), m, 2), (Some(s), a, 1)]).unwrap();
    settle(&mut g);
    assert_eq!(out, vec![2, 2, 1]);
    assert_eq!((g.player(P).life, g.player(Q).life), (38, 42), "{:?}", g.log);
    assert_eq!((g.resolving, g.cur_batch), (0, None));
}

#[test]
fn shrink_repeats_state_actions_after_an_anthem_dies() {
    let mut g = game();
    let lord = perm(&mut g, Q, "Elvish Archdruid");
    let elf = perm(&mut g, Q, "Llanowar Elves");
    assert_eq!(values::etgh(&g, elf), 2);
    life::shrink_creatures(&mut g, &[(lord, 2), (elf, 1)], false).unwrap();
    settle(&mut g);
    assert!(!g.perm(lord).on_bf && !g.perm(elf).on_bf);
}

#[test]
#[ignore = "advs8: a phased-out creature with no toughness dies, open"]
fn a_phased_creature_is_not_killed_by_the_zero_toughness_batch() {
    let mut g = game();
    let m = body(&mut g, Q, 0);
    g.perm_mut(m).phased = true;
    life::shrink_creatures(&mut g, &[(m, 1)], false).unwrap();
    assert!(g.perm(m).on_bf && g.perm(m).phased, "phased-out objects are treated as nonexistent");
}

#[test]
fn sba_bypasses_regeneration_and_umbra() {
    for armor in [false, true] {
        let mut g = game();
        let m = body(&mut g, Q, 2);
        g.player_mut(Q).regen_turn = Some(g.turn_stamp());
        let aura = if armor {
            let a = perm(&mut g, Q, "Spider Umbra");
            sim_core::impls::cloud::attach(&mut g, a, m);
            Some(a)
        } else {
            None
        };
        life::shrink_creatures(&mut g, &[(m, 10)], false).unwrap();
        assert!(!g.perm(m).on_bf, "armor {armor}: {:?}", g.log);
        if let Some(a) = aura {
            assert!(!g.perm(a).on_bf);
        }
    }
}

#[test]
fn dragonfire_on_indestructible_exiles_only_when_it_later_dies() {
    let mut g = game();
    let m = perm(&mut g, Q, "Bontu the Glorified");
    let c = card(&g, "Scorching Dragonfire");
    life::removal_damage(&mut g, P, None, m, 3, Some(c)).unwrap();
    assert!(g.perm(m).on_bf);
    zones::die(&mut g, m, "sac").unwrap();
    assert!(g.player(Q).exile.contains(&card(&g, "Bontu the Glorified")), "{:?}", g.log);
}

#[test]
#[ignore = "advs8: a person's damage to a planeswalker is not multiplied, open"]
fn human_planeswalker_damage_uses_multipliers_and_lifelink() {
    let mut g = game();
    let s = body(&mut g, P, 2);
    g.perm_mut(s).lifelink = true;
    perm(&mut g, P, "Fiery Emancipation");
    let m = perm(&mut g, Q, "Jace, the Mind Sculptor");
    g.perm_mut(m).loyalty = Some(10);
    assert_eq!(choices::apply_damage_by(&mut g, P, Target::Perm(m), 2, "source", "burn", Some((s, true))).unwrap(), 6);
    assert_eq!((g.perm(m).loyalty, g.player(P).life), (Some(4), 46));
}

#[test]
fn shock_on_turn_one_saves_life_for_a_two_drop_next_turn() {
    let mut g = game();
    hand(&mut g, P, &["Mind Stone"]);
    let c = card(&g, "Watery Grave");
    assert!(!turn::pays_for_land(&g, P, c, 2));
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    assert_eq!(g.player(P).life, 40);
    for l in g.player(P).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
    lands(&mut g, P, "Island", 1, false);
    let stone = card(&g, "Mind Stone");
    assert!(brain::do_cast(&mut g, P, stone, None).unwrap());
}

#[test]
fn shock_keeps_an_instant_up_on_either_players_turn() {
    for active in [P, Q] {
        let mut g = game();
        g.active = Some(active);
        lands(&mut g, P, "Island", 1, false);
        hand(&mut g, P, &["Counterspell"]);
        let c = card(&g, "Watery Grave");
        assert!(turn::pays_for_land(&g, P, c, 2), "active {active:?}");
    }
}

#[test]
#[ignore = "advs8: a shock land is paid for a second spell a one-spell lock forbids, open"]
fn shock_does_not_buy_two_spells_under_rule_of_law() {
    let mut g = game();
    g.player_mut(P).turns = 6;
    g.round = 6;
    lands(&mut g, P, "Swamp", 1, false);
    hand(&mut g, P, &["Entomb", "Vampiric Tutor"]);
    perm(&mut g, Q, "Rule of Law");
    let c = card(&g, "Watery Grave");
    assert!(!turn::pays_for_land(&g, P, c, 2), "only one spell is allowed");
}

#[test]
#[ignore = "advs8: Chrome Mox imprints the card the shock land is paid for, open"]
fn shock_does_not_count_a_card_needed_to_imprint_chrome_mox() {
    let mut g = game();
    g.player_mut(P).turns = 6;
    g.round = 6;
    hand(&mut g, P, &["Chrome Mox", "Counterspell"]);
    let c = card(&g, "Watery Grave");
    assert!(!turn::pays_for_land(&g, P, c, 2), "Counterspell is the only imprint, so cannot also be cast");
}

#[test]
fn shock_counts_a_usable_spirit_guide() {
    let mut g = game();
    hand(&mut g, P, &["Elvish Spirit Guide", "Sylvan Library"]);
    let c = card(&g, "Breeding Pool");
    assert!(turn::pays_for_land(&g, P, c, 2), "the Guide and the Pool cast Sylvan Library");
}

#[test]
#[ignore = "advs8: a shock land is not paid for a spell that a Mox Amber or Mox Opal in hand helps cast, open"]
fn shock_counts_usable_mox_amber_and_mox_opal_in_hand() {
    let mut wrong = vec![];
    for name in ["Mox Amber", "Mox Opal"] {
        let mut g = game();
        if name == "Mox Amber" {
            perm(&mut g, P, "Rograkh, Son of Rohgahh");
        } else {
            for n in ["Sol Ring", "Mana Vault"] {
                let m = perm(&mut g, P, n);
                g.perm_mut(m).tapped = true;
            }
        }
        hand(&mut g, P, &[name, "Mind Stone"]);
        let c = card(&g, "Steam Vents");
        let pays = turn::pays_for_land(&g, P, c, 2);
        // Control: the Mox plus the untapped land really do enable the cast.
        let mox = card(&g, name);
        assert!(brain::do_cast(&mut g, P, mox, None).unwrap());
        g.add_land(P, c, false);
        let stone = card(&g, "Mind Stone");
        assert!(brain::do_cast(&mut g, P, stone, None).unwrap(), "{name}: {:?}", g.log);
        if !pays {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "lost plays with {wrong:?}");
}

#[test]
#[ignore = "advs8: a shock land is paid for mana from a Lotus Petal that is shut off, open"]
fn shock_does_not_count_a_disabled_lotus_petal() {
    let mut g = game();
    g.player_mut(P).turns = 6;
    g.round = 6;
    perm(&mut g, Q, "Collector Ouphe");
    hand(&mut g, P, &["Lotus Petal", "Mind Stone"]);
    let c = card(&g, "Steam Vents");
    assert!(!turn::pays_for_land(&g, P, c, 2), "Null Rod prevents the Petal from making mana");
}

#[test]
#[ignore = "advs8: a shock land is not paid for a convoke spell, open"]
fn shock_counts_the_creatures_that_can_convoke_a_spell() {
    let mut g = game();
    g.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
    zones::make_tokens(
        &mut g,
        P,
        zones::Tokens { color: Some(sim_core::cards::Colors::from_letters("G")), ..zones::Tokens::new(3, 1) },
    )
    .unwrap();
    let chord = hand(&mut g, P, &["Chord of Calling"])[0];
    let shock = card(&g, "Breeding Pool");
    let pays = turn::pays_for_land(&g, P, shock, 2);
    assert!(!sim_core::engine::mana::can_pay_spell(&g, P, chord, 1, "GGG", true));
    g.add_land(P, shock, false);
    assert!(sim_core::engine::mana::can_pay_spell(&g, P, chord, 1, "GGG", true));
    assert!(pays, "the Pool and three convokers cast Chord for X=1");
}

#[test]
fn once_for_follows_the_object_across_control_and_turns() {
    let mut g = game();
    let m = body(&mut g, P, 2);
    assert!(values::once_for(&mut g, m, DataKey::Once));
    assert!(!values::once_for(&mut g, m, DataKey::Once));
    sim_core::engine::control::gain_control(&mut g, Q, m, sim_core::engine::control::Duration::Permanent);
    assert!(!values::once_for(&mut g, m, DataKey::Once));
    g.active = Some(Q);
    g.player_mut(Q).turns += 1;
    assert!(values::once_for(&mut g, m, DataKey::Once));
    g.round += 1;
    assert!(values::once_for(&mut g, m, DataKey::Once));
}

#[test]
#[ignore = "advs8: would_die ignores Phyrexian Unlife, open"]
fn unlife_is_not_a_life_total_kill() {
    let mut g = game();
    perm(&mut g, Q, "Phyrexian Unlife");
    g.player_mut(Q).life = 1;
    assert!(!life::would_die(&g, Q, 3));
}

#[test]
#[ignore = "advs8: once each turn is not renewed in a consecutive extra turn, open"]
fn once_for_refreshes_on_a_consecutive_extra_turn() {
    let mut g = game();
    yes(&mut g, P);
    perm(&mut g, P, "Jin-Gitaxias, Progress Tyrant");
    resolve(&mut g, P, "Mind Stone", Ctx::default());
    assert_eq!(g.player(P).perms.iter().filter(|&&m| g.perm(m).name == "Mind Stone").count(), 2);
    turn::step_start(&mut g, P).unwrap();
    resolve(&mut g, P, "Mind Stone", Ctx::default());
    assert_eq!(
        g.player(P).perms.iter().filter(|&&m| g.perm(m).name == "Mind Stone").count(),
        4,
        "a new turn even with the same active player and round"
    );
}

#[test]
#[ignore = "advs8: lands put in at once count each other as they enter, open"]
fn land_replacements_see_the_battlefield_before_simultaneous_entries() {
    let mut g = game();
    lands(&mut g, P, "Island", 2, false);
    let cs = [card(&g, "Botanical Sanctum"), card(&g, "Darkslick Shores")];
    turn::lands_put_in(&mut g, P, &cs, Default::default()).unwrap();
    let ls = &g.player(P).lands;
    assert!(ls[2..].iter().all(|&m| !g.perm(m).tapped), "both saw two other lands, CR 614.12");
}

#[test]
#[ignore = "advs8: the AI pays 2 life for a shock land that Spelunking untaps, open"]
fn spelunking_does_not_charge_for_an_already_untapped_shock() {
    let mut g = game();
    perm(&mut g, P, "Spelunking");
    hand(&mut g, P, &["Dark Ritual"]);
    let c = card(&g, "Watery Grave");
    let l = turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
    assert!(!g.perm(l).tapped);
    assert_eq!(g.player(P).life, 40, "{:?}", g.log);
}

#[test]
fn an_effect_that_puts_two_lands_in_has_two_landfalls_and_plays_none() {
    let mut g = game();
    perm(&mut g, P, "Tatyova, Benthic Druid");
    let cs = [card(&g, "Forest"), card(&g, "Island")];
    turn::lands_put_in(&mut g, P, &cs, Default::default()).unwrap();
    settle(&mut g);
    assert_eq!((g.player(P).life, g.player(P).hand.len()), (42, 2));
    assert_eq!(g.player(P).lands_played, 0);
}

/// CR 400.3: a land put in from an opponent's cards goes to its owner's zone when it leaves
#[test]
#[ignore = "advs8: a land from an opponent's cards goes to its controller's zone, open"]
fn a_land_put_in_from_an_opponents_cards_goes_back_to_them() {
    let mut g = game();
    let c = card(&g, "Forest");
    let l = turn::land_put_in(&mut g, P, c, turn::PutIn { owner: Some(Q), ..Default::default() }).unwrap();
    assert!(turn::remove_land(&mut g, P, l, Some(zones::Zone::Gy)));
    assert!(g.player(Q).gy.contains(&c) && !g.player(P).gy.contains(&c));
}

#[test]
fn priest_keeps_out_each_creature_land_without_eating_the_next_landfall() {
    let mut g = game();
    perm(&mut g, P, "Tatyova, Benthic Druid");
    perm(&mut g, Q, "Containment Priest");
    let arbor = card(&g, "Dryad Arbor");
    turn::lands_put_in(&mut g, P, &[arbor, arbor], Default::default()).unwrap();
    assert!(g.player(P).lands.is_empty());
    assert_eq!(g.player(P).life, 40);
    let forest = card(&g, "Forest");
    turn::land_put_in(&mut g, P, forest, Default::default()).unwrap();
    settle(&mut g);
    assert_eq!((g.player(P).life, g.player(P).hand.len()), (41, 1));
    assert!(g.lands_kept_out.is_empty());
}

#[test]
#[ignore = "advs8: a targeted hit that is prevented pays no ward, open"]
fn a_prevented_damage_spell_still_triggers_ward() {
    let mut g = game();
    lands(&mut g, P, "Island", 2, false);
    let m = perm(&mut g, Q, "Colossal Skyturtle");
    perm(&mut g, Q, "Tajic, Legion's Edge");
    assert_eq!(life::aimed_damage(&mut g, P, None, m, 1, None).unwrap(), 0);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P, false), 0, "ward triggers from targeting, not dealing damage");
}

#[test]
fn one_targeted_hit_pays_ward_once_on_both_damage_paths() {
    for n in [1, 10] {
        let mut g = game();
        lands(&mut g, P, "Island", 2, false);
        let m = perm(&mut g, Q, "Colossal Skyturtle");
        assert_eq!(life::aimed_damage(&mut g, P, None, m, n, None).unwrap(), n);
        assert_eq!(sim_core::engine::mana::total_mana(&g, P, false), 0);
        assert_eq!(g.perm(m).on_bf, n == 1);
    }
}

/// CR 701.34a: any permanent with a counter, a land with a +1/+1 counter included
#[test]
#[ignore = "advs8: proliferate passes over lands, open"]
fn a_land_with_a_counter_is_proliferated() {
    let mut g = game();
    let l = lands(&mut g, P, "Forest", 1, false)[0];
    g.perm_mut(l).plus = 1;
    perm(&mut g, P, "Atraxa, Praetors' Voice");
    turn::end_step(&mut g, P).unwrap();
    settle(&mut g);
    assert_eq!(g.perm(l).plus, 2);
}

#[test]
fn each_removed_proliferate_tag_still_proliferates_the_army_and_poison_once() {
    for name in ["Atraxa, Praetors' Voice", "Flux Channeler", "Inexorable Tide"] {
        let mut g = game();
        let m = body(&mut g, P, 2);
        g.perm_mut(m).army = true;
        g.perm_mut(m).plus = 1;
        g.player_mut(Q).poison = 1;
        perm(&mut g, P, name);
        if name == "Atraxa, Praetors' Voice" {
            turn::end_step(&mut g, P).unwrap();
        } else {
            resolve(&mut g, P, "Mind Stone", Ctx::default());
        }
        settle(&mut g);
        assert_eq!((g.perm(m).plus, g.player(Q).poison), (2, 2), "{name}");
    }
}

#[test]
fn agent_does_not_replace_its_controllers_own_search() {
    let mut g = game();
    perm(&mut g, P, "Opposition Agent");
    let c = card(&g, "Sol Ring");
    g.player_mut(P).library = vec![c];
    assert!(zones::take_found(&mut g, P, c));
    assert!(g.player(P).hand.is_empty());
}

#[test]
fn a_multi_card_mindcensor_search_never_reaches_a_fifth_card() {
    let mut g = game();
    perm(&mut g, Q, "Aven Mindcensor");
    let forest = card(&g, "Forest");
    let island = card(&g, "Island");
    g.player_mut(P).library = vec![forest, forest, forest, island, island, island, island];
    yes(&mut g, P);
    let found = choices::search_cards(&mut g, P, &|_, _| true, 6, "Search for six cards", false, false).unwrap();
    assert_eq!(found, vec![island; 4]);
    assert_eq!(g.player(P).library, vec![forest; 3]);
}

#[test]
#[ignore = "advs8: at_once deals its damage one hit after another, open"]
fn divided_damage_uses_gisela_until_all_damage_has_been_dealt() {
    let mut g = game();
    let angel = perm(&mut g, Q, "Gisela, Blade of Goldnight");
    life::mark(&mut g, angel, 4);
    let other = body(&mut g, Q, 2);
    g.perm_mut(other).name = "other target";
    let mut point = 0;
    g.humans.add(
        P,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            let want = if point < 2 { "Gisela" } else { "other target" };
            let i = r.choices.iter().position(|s| s.contains(want)).unwrap();
            point += 1;
            Answer::Pick(i)
        })),
    );
    choices::divide_damage(&mut g, P, 4, "Pyrokinesis", "burn", None).unwrap();
    settle(&mut g);
    assert!(!g.perm(angel).on_bf);
    assert!(g.perm(other).on_bf, "Gisela prevents one of the other target's two damage: {:?}", g.log);
    assert_eq!(life::marked(&g, other), 1);
}

#[test]
fn a_single_damage_batch_keeps_gisela_for_every_hit() {
    let mut g = game();
    let angel = perm(&mut g, Q, "Gisela, Blade of Goldnight");
    life::mark(&mut g, angel, 4);
    let other = body(&mut g, Q, 2);
    assert_eq!(life::damage_creatures(&mut g, P, None, &[(angel, 2), (other, 2)]).unwrap(), 2);
    assert!(!g.perm(angel).on_bf && g.perm(other).on_bf);
    assert_eq!(life::marked(&g, other), 1);
}

#[test]
#[ignore = "advs8: the two halves of a fight are dealt one after another, open"]
fn a_fight_deals_both_halves_before_gisela_dies() {
    let mut g = game();
    let angel = perm(&mut g, P, "Gisela, Blade of Goldnight");
    let other = body(&mut g, Q, 20);
    g.perm_mut(other).pow = 40;
    resolve(&mut g, P, "Chelonian Tackle", Ctx { host: Some(angel), target: Some(other), ..Default::default() });
    assert!(!g.perm(angel).on_bf, "40 damage, halved to 20, kills even with the +0/+10");
    assert_eq!(life::marked(&g, other), 10, "Gisela doubles its five damage before dying: {:?}", g.log);
}

#[test]
#[ignore = "advs8: a shock land is paid for a graveyard spell that may not be cast, open"]
fn shock_does_not_count_a_graveyard_spell_forbidden_by_drannith() {
    let mut g = game();
    g.player_mut(P).turns = 6;
    g.round = 6;
    perm(&mut g, Q, "Drannith Magistrate");
    lands(&mut g, P, "Island", 1, false);
    let c = card(&g, "Deep Analysis");
    g.player_mut(P).gy.push(c);
    let shock = card(&g, "Watery Grave");
    assert!(!turn::pays_for_land(&g, P, shock, 2), "flashback cannot be cast through Drannith Magistrate");
}

#[test]
#[ignore = "advs8: a locked life total stops the poison of Phyrexian Unlife, open"]
fn life_lock_does_not_prevent_unlifes_poison_damage() {
    let mut g = game();
    perm(&mut g, Q, "Phyrexian Unlife");
    g.player_mut(Q).life = 0;
    g.player_mut(Q).life_locked = true;
    g.player_mut(Q).poison = 9;
    assert_eq!(life::lose_life_dealt(&mut g, Q, 1, Some(P), "burn", None).unwrap(), 1);
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive, "Flare's life lock does not prevent poison counters");
}

#[test]
#[ignore = "advs8: Boseiju gives no land search, open"]
fn boseiju_channel_gives_the_controller_its_land_search() {
    let mut g = game();
    lands(&mut g, P, "Forest", 3, false);
    perm(&mut g, Q, "Rhystic Study");
    let forest = card(&g, "Forest");
    g.player_mut(Q).library = vec![forest];
    hand(&mut g, P, &["Boseiju, Who Endures"]);
    let a = brain::main_options(&mut g, P, false)
        .unwrap()
        .into_iter()
        .find(|o| o.label.to_lowercase().contains("channel boseiju"))
        .expect("control: channel is offered")
        .act
        .unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, &a).unwrap());
    settle(&mut g);
    assert_eq!(g.player(Q).lands.len(), 1, "the destroyed permanent's controller may search: {:?}", g.log);
}

#[test]
fn all_jins_spend_their_counter_trigger_even_for_an_uncounterable_spell() {
    let mut g = game();
    let a = perm(&mut g, Q, "Jin-Gitaxias, Progress Tyrant");
    let b = perm(&mut g, R, "Jin-Gitaxias, Progress Tyrant");
    resolve(&mut g, P, "Supreme Verdict", Ctx::default());
    assert!(values::used_for(&g, a, DataKey::Once2) && values::used_for(&g, b, DataKey::Once2));
    resolve(&mut g, P, "Mind Stone", Ctx::default());
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).name == "Mind Stone"));
}

#[test]
fn a_person_gets_the_jin_copy_of_their_first_artifact() {
    let mut g = game();
    yes(&mut g, P);
    perm(&mut g, P, "Jin-Gitaxias, Progress Tyrant");
    resolve(&mut g, P, "Mind Stone", Ctx::default());
    assert_eq!(g.player(P).perms.iter().filter(|&&m| g.perm(m).name == "Mind Stone").count(), 2);
}

#[test]
fn targeted_death_and_cast_triggers_skip_a_protected_player() {
    let names = [
        "Boggart Shenanigans",
        "Disciple of the Vault",
        "Marionette Master",
        "Susurian Voidborn",
        "Ob Nixilis, the Fallen",
        "Exhibition Tidecaller",
    ];
    for name in names {
        for human in [false, true] {
            for protected in [false, true] {
                let mut g = game();
                g.player_mut(Q).life = 10;
                g.player_mut(Q).ring_prot = protected;
                g.player_mut(R).ring_prot = true;
                if human {
                    yes(&mut g, P);
                }
                perm(&mut g, P, name);
                match name {
                    "Ob Nixilis, the Fallen" => {
                        let c = card(&g, "Forest");
                        turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
                    }
                    "Exhibition Tidecaller" => resolve(&mut g, P, "Brainstorm", Ctx::default()),
                    _ => {
                        let dead = perm(
                            &mut g,
                            P,
                            if name == "Boggart Shenanigans" { "Goblin Piledriver" } else { "Ornithopter" },
                        );
                        zones::die(&mut g, dead, "sac").unwrap();
                    }
                }
                settle(&mut g);
                let changed =
                    if name == "Exhibition Tidecaller" { !g.player(Q).gy.is_empty() } else { g.player(Q).life != 10 };
                assert_eq!(changed, !protected, "{name}, human {human}, protected {protected}: {:?}", g.log);
            }
        }
    }
}

#[test]
fn a_player_protected_from_targeting_is_not_chanted() {
    let mut g = game();
    g.player_mut(Q).ring_prot = true;
    resolve(&mut g, P, "Orim's Chant", Ctx { face: Some(Q), ..Default::default() });
    let c = card(&g, "Mind Stone");
    assert!(cast::cast_allowed(&g, Q, c, "hand"));
}

#[test]
fn damage_restores_the_outer_batch_and_resolving_depth_on_error() {
    let mut g = game();
    let m = body(&mut g, Q, 1);
    g.resolving = 3;
    g.batch = 71;
    g.cur_batch = Some(71);
    g.work_cap = 0;
    let r = life::damage_creatures(&mut g, P, None, &[(m, 2)]);
    assert_eq!(r, Err(sim_core::flow::Stop::OutOfWork));
    assert_eq!((g.resolving, g.cur_batch), (3, Some(71)));
}

#[test]
fn damage_source_and_result_are_restored_after_a_nested_call() {
    let mut g = game();
    let outer = body(&mut g, P, 2);
    let inner = body(&mut g, P, 2);
    let m = body(&mut g, Q, 20);
    g.damage_src = Some(outer);
    g.damage_dealt = 17;
    assert_eq!(life::removal_damage(&mut g, P, Some(inner), m, 2, None).unwrap(), 2);
    assert_eq!((g.damage_src, g.damage_dealt), (Some(outer), 17));
}

#[test]
fn live_combo_cast_lists_obey_every_one_spell_lock() {
    use sim_core::cards::Types;
    use sim_core::impls::combos;
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("decks.json")).unwrap()).unwrap();
    let live: Vec<_> = raw["mine"]
        .as_array()
        .unwrap()
        .iter()
        .chain(raw["pool"].as_array().unwrap())
        .map(|d| d["key"].as_str().unwrap())
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut wrong = std::collections::BTreeSet::new();
    let mut not_ready = std::collections::BTreeSet::new();
    for deck in decks().iter().filter(|d| live.contains(&d.key.as_str())) {
        let mut base = table(&[&deck.key, if deck.key == RED { KR } else { RED }]);
        base.active = Some(P);
        base.step = Step::Main1;
        for q in [P, Q] {
            base.player_mut(q).hand.clear();
        }
        for col in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            lands(&mut base, P, col, 10, false);
        }
        for _ in 0..6 {
            body(&mut base, P, 1);
        }
        for i in combos::deck_combos(&base, P) {
            let cmb = combos::all()[i];
            let names: Vec<&str> = cmb
                .groups
                .iter()
                .filter_map(|grp| {
                    grp.iter().copied().find(|n| {
                        deck.cards.iter().chain([&deck.commander]).chain(deck.commander2.iter()).any(|s| s == n)
                    })
                })
                .collect();
            if names.len() != cmb.groups.len() {
                continue;
            }
            let mut reached = false;
            for mask in 0..(1usize << names.len().min(8)) {
                let mut g = base.clone();
                for (j, name) in names.iter().enumerate() {
                    let c = card(&g, name);
                    g.player_mut(P).library.retain(|&x| x != c);
                    g.player_mut(P).set_cmd_zone(c, false);
                    if g.db.get(c).land {
                        g.add_land(P, c, false);
                    } else if g.db.get(c).perm && mask & (1 << j) == 0 {
                        let m = perm(&mut g, P, name);
                        g.perm_mut(m).sick = false;
                        g.perm_mut(m).is_cmd = g.player(P).is_commander(c);
                    } else {
                        g.player_mut(P).hand.push(c);
                    }
                }
                if !combos::ready_to_go(&g, P, i) {
                    continue;
                }
                reached = true;
                let casts = (cmb.ready)(&g, P).2;
                for lock in ["Rule of Law", "Deafening Silence", "Archon of Emeria", "Ethersworn Canonist"] {
                    let count = casts
                        .iter()
                        .filter(|&&c| match lock {
                            "Deafening Silence" => !g.db.get(c).creature,
                            "Ethersworn Canonist" => !g.db.get(c).types.has(Types::ARTIFACT),
                            _ => true,
                        })
                        .count();
                    if count < 2 {
                        continue;
                    }
                    seen.insert((deck.key.clone(), cmb.name, lock));
                    let mut locked = g.clone();
                    perm(&mut locked, Q, lock);
                    if combos::ready_to_go(&locked, P, i) {
                        wrong.insert((deck.key.clone(), cmb.name, lock));
                    }
                }
            }
            if !reached {
                not_ready.insert((deck.key.clone(), cmb.name));
            }
        }
    }
    println!("{} explicit multi-cast/lock checks; controls not constructed: {not_ready:?}", seen.len());
    assert!(!seen.is_empty());
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Opposition Agent: "while they're searching their libraries". Bribery searches another player's
#[test]
fn bribery_is_not_a_search_of_ones_own_library() {
    for human in [false, true] {
        let mut g = game();
        let c = card(&g, "Craterhoof Behemoth");
        g.player_mut(Q).library = vec![c];
        g.player_mut(R).library.clear();
        perm(&mut g, Q, "Opposition Agent");
        if human {
            yes(&mut g, P);
        }
        resolve(&mut g, P, "Bribery", Ctx { face: Some(Q), ..Default::default() });
        assert!(g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c)), "human {human}: {:?}", g.log);
    }
}

/// Gisela prevents half of 1 damage, rounded up: all of it. No damage is dealt, so deathtouch destroys nothing (CR 120.8)
#[test]
#[ignore = "advs8: 0 damage from a deathtouch source destroys in removal_damage, open"]
fn giselas_prevented_point_from_a_deathtouch_source_kills_nothing() {
    let mut dead = vec![];
    for path in ["aimed", "removal", "batch", "strike"] {
        let mut g = game();
        perm(&mut g, Q, "Gisela, Blade of Goldnight");
        let s = body(&mut g, P, 1);
        g.perm_mut(s).dt = true;
        let m = body(&mut g, Q, 4);
        match path {
            "aimed" => drop(life::aimed_damage(&mut g, P, Some(s), m, 1, None).unwrap()),
            "removal" => drop(life::removal_damage(&mut g, P, Some(s), m, 1, None).unwrap()),
            "batch" => drop(life::damage_creatures(&mut g, P, Some(s), &[(m, 1)]).unwrap()),
            _ => assert!(!life::strike(&mut g, P, Some(s), m, 1).unwrap(), "strike"),
        }
        if !g.perm(m).on_bf {
            dead.push(path);
        }
    }
    assert!(dead.is_empty(), "{dead:?}");
}

/// Feed the Swarm needs an opponent's creature or enchantment
#[test]
#[ignore = "advs8: a shock land is paid for a sorcery with no legal target, open"]
fn shock_does_not_pay_for_a_sorcery_without_a_legal_target() {
    let mut g = game();
    g.player_mut(P).turns = 6;
    g.round = 6;
    lands(&mut g, P, "Swamp", 1, false);
    hand(&mut g, P, &["Feed the Swarm"]);
    let c = card(&g, "Watery Grave");
    assert!(!turn::pays_for_land(&g, P, c, 2), "no opponent has a creature or an enchantment");
}

/// three Islands and the Breeding Pool are Thrasios's {4}
#[test]
#[ignore = "advs8: a shock land is not paid for an activated ability, open"]
fn shock_counts_an_activated_ability() {
    let mut g = game();
    perm(&mut g, P, "Thrasios, Triton Hero");
    lands(&mut g, P, "Island", 3, false);
    let shock = card(&g, "Breeding Pool");
    let pays = turn::pays_for_land(&g, P, shock, 2);
    g.add_land(P, shock, false);
    let offered = brain::main_options(&mut g, P, true).unwrap().iter().any(|o| o.label.contains("Thrasios"));
    assert!(offered, "control: with the Pool untapped the AI is offered Thrasios");
    assert!(pays, "the Pool untapped is one Thrasios activation");
}

/// Boros Charm's 4 damage is 2 to a player with Gisela
#[test]
#[ignore = "advs8: would_die reads the damage before Gisela changes it, open"]
fn a_lethal_burn_counts_giselas_halving() {
    let offered = |gisela: bool| {
        let mut g = game();
        lands(&mut g, P, "Sacred Foundry", 2, false);
        g.player_mut(Q).life = 4;
        if gisela {
            perm(&mut g, Q, "Gisela, Blade of Goldnight");
        }
        hand(&mut g, P, &["Boros Charm"]);
        brain::main_options(&mut g, P, false).unwrap().iter().any(|o| o.label.contains("lethal"))
    };
    assert!(offered(false), "control");
    assert!(!offered(true), "2 damage does not kill a player at 4");
}

/// "Search target opponent's library for a card and exile it face down"
#[test]
#[ignore = "advs8: Praetor's Grasp draws a card and searches nothing, open"]
fn praetors_grasp_searches_the_opponents_library() {
    let mut g = game();
    let c = card(&g, "Sol Ring");
    g.player_mut(Q).library = vec![c];
    g.player_mut(R).library = vec![c];
    resolve(&mut g, P, "Praetor's Grasp", Ctx { face: Some(Q), ..Default::default() });
    assert!(g.player(Q).library.is_empty() || g.player(R).library.is_empty(), "{:?}", g.log);
}

/// "Its controller may search their library for a basic land card, put it onto the battlefield"
#[test]
#[ignore = "advs8: Assassin's Trophy gives no land search, open"]
fn assassins_trophy_gives_the_controller_its_land_search() {
    let mut g = game();
    let study = perm(&mut g, Q, "Rhystic Study");
    let forest = card(&g, "Forest");
    g.player_mut(Q).library = vec![forest];
    resolve(&mut g, P, "Assassin's Trophy", Ctx { target: Some(study), ..Default::default() });
    assert!(!g.perm(study).on_bf, "control: the Study is destroyed");
    assert_eq!(g.player(Q).lands.len(), 1, "{:?}", g.log);
}

/// basic landcycling {1}, for a hand without a coloured land
#[test]
#[ignore = "advs8: Ash Barrens has no basic landcycling, open"]
fn ash_barrens_can_be_landcycled() {
    let mut g = game();
    lands(&mut g, P, "Wastes", 1, false);
    let c = hand(&mut g, P, &["Ash Barrens"])[0];
    g.player_mut(P).library = vec![card(&g, "Swamp"), card(&g, "Plains")];
    yes(&mut g, P);
    let ways = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
    assert!(!ways.is_empty(), "a person holding it is offered no basic landcycling");
}

/// "Whenever you cast a colorless spell with mana value 7 or greater, you may sacrifice this land. If you do, search"
#[test]
#[ignore = "advs8: Sanctum of Ugin has no search, open"]
fn sanctum_of_ugin_searches_when_a_big_colourless_spell_is_cast() {
    let mut g = game();
    let l = lands(&mut g, P, "Sanctum of Ugin", 1, false)[0];
    let titan = card(&g, "Kozilek, Butcher of Truth");
    g.player_mut(P).library = vec![titan];
    yes(&mut g, P);
    for _ in 0..2 {
        lands(&mut g, P, "Wastes", 10, false);
    }
    resolve(&mut g, P, "Void Winnower", Ctx::default());
    assert!(!g.perm(l).on_bf && g.player(P).hand.contains(&titan), "{:?}", g.log);
}

/// "When this land enters, sacrifice it. When you do, search your library for a basic ..., then shuffle and you gain 1 life"
#[test]
#[ignore = "advs8: Brokers Hideout and Riveteers Overlook stay in play, open"]
fn the_hideout_lands_are_sacrificed_for_a_basic() {
    let mut stayed = vec![];
    for name in ["Brokers Hideout", "Riveteers Overlook"] {
        let mut g = game();
        g.player_mut(P).library = vec![card(&g, "Forest")];
        let c = card(&g, name);
        turn::play_land_card(&mut g, P, c, "plays").unwrap();
        settle(&mut g);
        if g.player(P).lands.iter().any(|&l| g.perm(l).card() == c) {
            stayed.push(name);
        }
    }
    assert!(stayed.is_empty(), "{stayed:?} stay on the battlefield");
}

/// The Restoration of Eiganjo, chapter I: a search for a basic Plains, which Opposition Agent takes
#[test]
#[ignore = "advs8: chapter I of The Restoration of Eiganjo does nothing, open"]
fn restoration_of_eiganjo_searches_for_a_plains() {
    for agent in [false, true] {
        let mut g = game();
        let plains = card(&g, "Plains");
        g.player_mut(P).library = vec![plains];
        if agent {
            perm(&mut g, Q, "Opposition Agent");
        }
        resolve(&mut g, P, "The Restoration of Eiganjo // Architect of Restoration", Ctx::default());
        if g.player(P).library.len() == 1 {
            sim_core::impls::common::saga_step(&mut g, P).unwrap(); // in case the chapter waits for the turn's step
            settle(&mut g);
        }
        assert!(g.player(P).library.is_empty(), "agent {agent}: {:?}", g.log);
        assert_eq!(g.player(P).hand.contains(&plains), !agent, "agent {agent}: {:?}", g.log);
    }
}

/// cards the round's own sweep does not exercise: each reaches an opponent it may target and passes over protected ones
#[test]
fn unswept_target_cards_skip_protected_players() {
    let state = |g: &Game| {
        let bolt = card(g, "Lightning Bolt");
        [Q, R].map(|q| {
            let x = g.player(q);
            (x.life, x.library.len(), x.hand.len(), cast::cast_allowed(g, q, bolt, "hand"))
        })
    };
    for name in ["Abeyance", "Goblin War Strike", "Bloodgift Demon", "Gix, Yawgmoth Praetor"] {
        for human in [false, true] {
            // the AI keeps the Demon's card itself; Gix's ability is taken from the AI's options
            if (name == "Bloodgift Demon" && !human) || (name == "Gix, Yawgmoth Praetor" && human) {
                continue;
            }
            for protected in [false, true] {
                let mut g = game();
                perm(&mut g, P, "Goblin Piledriver");
                for q in [Q, R] {
                    g.player_mut(q).ring_prot = protected;
                }
                if human {
                    yes(&mut g, P);
                }
                let before = state(&g);
                match name {
                    "Bloodgift Demon" => {
                        perm(&mut g, P, name);
                        turn::upkeep(&mut g, P).unwrap();
                    }
                    "Gix, Yawgmoth Praetor" => {
                        let m = perm(&mut g, P, name);
                        lands(&mut g, P, "Swamp", 7, false);
                        hand(&mut g, P, &["Swamp", "Forest", "Mountain"]);
                        let opts = brain::main_options(&mut g, P, false).unwrap();
                        for a in opts.into_iter().filter_map(|o| o.act) {
                            if matches!(a, sim_core::hooks::Action::Ability { src, .. } if src == m) {
                                sim_core::ai::act::perform(&mut g, P, &a).unwrap();
                            }
                        }
                    }
                    _ => resolve(&mut g, P, name, Ctx::default()),
                }
                settle(&mut g);
                assert_eq!(
                    state(&g) != before,
                    !protected,
                    "{name}, human {human}, protected {protected}: {:?}",
                    g.log
                );
            }
        }
    }
}

/// turn two, an Island out: the Island casts the rock, the rock and the shock land's blue cast the three-drop
#[test]
#[ignore = "advs8: a shock land is not paid for a spell that needs the mana of a rock cast first, open"]
fn shock_counts_the_mana_of_a_rock_cast_first() {
    let mut lost = vec![];
    for rock in ["Sol Ring", "Mana Vault"] {
        let mut g = game();
        g.player_mut(P).turns = 2;
        lands(&mut g, P, "Island", 1, false);
        hand(&mut g, P, &[rock, "Rhystic Study"]);
        let shock = card(&g, "Watery Grave");
        let pays = turn::pays_for_land(&g, P, shock, 2);
        let (r, study) = (card(&g, rock), card(&g, "Rhystic Study"));
        g.add_land(P, shock, false);
        assert!(brain::do_cast(&mut g, P, r, None).unwrap(), "control: {rock}");
        assert!(brain::do_cast(&mut g, P, study, None).unwrap(), "control: the Study off {rock}: {:?}", g.log);
        if !pays {
            lost.push(rock);
        }
    }
    assert!(lost.is_empty(), "the Study waits a turn with {lost:?}");
}

/// a loop that casts Gravecrawler again and again, and a drain pair with one half and its starter still in hand
#[test]
fn a_line_that_recasts_or_casts_two_is_off_under_a_one_spell_lock() {
    use sim_core::impls::combos;
    let ready = |line: &str, lock: Option<&str>| {
        let crawler = line.starts_with("Gravecrawler");
        let deck = if crawler { "yawgmoth-mono-black-aristocrats" } else { "edgar-markov-mardu-vampires" };
        let mut g = table(&[deck, RED]);
        g.active = Some(P);
        g.step = Step::Main1;
        g.player_mut(P).hand.clear();
        lands(&mut g, P, "Swamp", 14, false);
        if crawler {
            for n in ["Phyrexian Altar", "Gravecrawler", "Cryptbreaker", "Blood Artist"] {
                let m = perm(&mut g, P, n);
                g.perm_mut(m).sick = false;
            }
        } else {
            perm(&mut g, P, "Sanguine Bond");
            hand(&mut g, P, &["Exquisite Blood", "Gray Merchant of Asphodel"]);
        }
        if let Some(l) = lock {
            perm(&mut g, Q, l);
        }
        let i = combos::all().iter().position(|c| c.name.starts_with(line)).unwrap();
        combos::ready_to_go(&g, P, i)
    };
    for line in ["Gravecrawler + Phyrexian Altar", "Sanguine Bond + Exquisite Blood"] {
        assert!(ready(line, None), "control: {line}");
        assert!(!ready(line, Some("Rule of Law")), "{line} casts more than one spell");
    }
}
