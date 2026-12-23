//! Independent third review of fix-choices. Oracle source: code/data/scryfall_cache.json.
//! Open defects are ignored only after observing the assertion fail.

use sim_core::ai::{brain, t6_table};
use sim_core::control::{Answer, Request};
use sim_core::engine::{altcost, cast, stack, tutors, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, LockKind, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const SISAY: &str = "sisay-legends-toolbox";

fn game() -> Game {
    let mut g = table(&[KRAUM, SISAY]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).library = names.iter().map(|n| card(g, n)).collect();
}

fn pool(g: &mut Game, p: PlayerId, colors: &str) {
    for ch in colors.chars() {
        g.player_mut(p).pool.add(ch, 1);
    }
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().chain(&g.player(p).lands).any(|&m| g.perm(m).name == name)
}

fn person(g: &mut Game, p: PlayerId, rules: &[(&str, &str)]) -> Arc<ScriptHuman> {
    let rules: Vec<(String, String)> = rules.iter().map(|&(a, b)| (a.into(), b.into())).collect();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if let Some((_, want)) = rules.iter().find(|(key, _)| r.prompt.contains(key)) {
            if want == "decline" {
                return Answer::Decline;
            }
            if !r.choices.is_empty() {
                return Answer::Pick(
                    r.choices
                        .iter()
                        .position(|c| c.contains(want))
                        .unwrap_or_else(|| panic!("missing {want} in {} {:?}", r.prompt, r.choices)),
                );
            }
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h
}

fn play(g: &mut Game, p: PlayerId, c: CardId) -> Option<String> {
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"cast","card":i})).unwrap()
}

fn free(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::clear_mana_record(g);
    g.last_x = 0;
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    c
}

fn chalice(g: &mut Game, n: i64) {
    let m = perm(g, Q, "Chalice of the Void");
    g.perm_mut(m).data.set(DataKey::Charge, Val::Int(n));
}

fn go(g: &mut Game, p: PlayerId, needle: &str) {
    let opts = brain::main_options(g, p, false).unwrap();
    let o = opts
        .iter()
        .find(|o| o.label.contains(needle))
        .unwrap_or_else(|| panic!("no {needle}: {:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>()));
    assert!(sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap());
}

#[test]
fn importance_is_invariant_under_hidden_hand_and_library_permutations() {
    for name in [
        "Thassa's Oracle",
        "Demonic Consultation",
        "Tainted Pact",
        "Underworld Breach",
        "Intuition",
        "Doomsday",
        "Lion's Eye Diamond",
        "Brain Freeze",
        "Ad Nauseam",
        "Walking Ballista",
    ] {
        let mut g = game();
        let c = card(&g, name);
        hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation", "Island"]);
        library(&mut g, P, &["Underworld Breach", "Forest", "Demonic Tutor", "Sol Ring"]);
        let before = cast::spell_imp(&g, P, c, &Ctx::default());
        let cmp_before = combos::combo_imp_seen(&g, P, c);
        g.player_mut(P).hand = ["Forest", "Mountain", "Plains"].iter().map(|n| card(&g, n)).collect();
        g.player_mut(P).library.reverse();
        assert_eq!(cast::spell_imp(&g, P, c, &Ctx::default()), before, "{name}");
        assert_eq!(combos::combo_imp_seen(&g, P, c), cmp_before, "{name}");
    }
}

#[test]
#[ignore = "adv3: Laboratory Maniac is a certain win without a draw, open"]
fn a_labman_without_a_draw_is_not_a_resolving_win() {
    let mut g = game();
    g.player_mut(P).library.clear();
    let c = card(&g, "Laboratory Maniac");
    let imp = cast::spell_imp(&g, P, c, &Ctx::default()).0;
    assert!(imp < cast::WIN_IMP, "no draw, no mana, no other permanents: importance {imp}");
}

#[test]
#[ignore = "adv3: Finale is a likely win with no creature to find or pump, open"]
fn finale_with_no_creatures_to_find_or_pump_is_not_a_likely_win() {
    let mut g = game();
    g.player_mut(P).library.clear();
    let c = card(&g, "Finale of Devastation");
    let imp = cast::spell_imp(&g, P, c, &Ctx { x: 10, ..Ctx::default() }).0;
    assert!(imp < cast::LIKELY_IMP, "empty battlefield, library and graveyard: importance {imp}");
}

#[test]
#[ignore = "adv3: all 40 counterspells are spent on an Oracle with no trigger, open"]
fn a_hushed_oracle_does_not_force_every_available_counter() {
    let mut countered = 0;
    for seed in 0..40 {
        let mut g = table_with(&[KRAUM, SISAY], seed, 40);
        perm(&mut g, Q, "Hushbringer");
        g.player_mut(P).library.clear();
        hand(&mut g, Q, &["Counterspell"]);
        lands(&mut g, Q, "Island", 2, false);
        let c = free(&mut g, P, "Thassa's Oracle", Ctx::default());
        countered += usize::from(g.player(P).gy.contains(&c));
    }
    assert!(countered < 40, "{countered}/40 counters spent on an Oracle whose enter trigger cannot happen");
}

#[test]
#[ignore = "adv3: a zero Ballista is treated as a live Heliod combo, open"]
fn a_zero_ballista_with_heliod_is_not_a_resolving_win() {
    let mut g = game();
    perm(&mut g, P, "Heliod, Sun-Crowned");
    let c = card(&g, "Walking Ballista");
    let imp = cast::spell_imp(&g, P, c, &Ctx::default()).0;
    assert!(imp < cast::WIN_IMP, "X=0 Ballista dies, and no mana can give lifelink: importance {imp}");
}

#[test]
#[ignore = "adv3: Oracle importance ignores suppressed enters triggers, open"]
fn oracle_under_hushbringer_is_not_a_resolving_win() {
    let mut g = game();
    perm(&mut g, Q, "Hushbringer");
    g.player_mut(P).library.clear();
    let c = card(&g, "Thassa's Oracle");
    let imp = cast::spell_imp(&g, P, c, &Ctx::default()).0;
    assert!(imp < cast::WIN_IMP, "its trigger is suppressed: importance {imp}");
}

#[test]
#[ignore = "adv3: free cast tax is assumed to be colored mana, open"]
fn taxed_free_cast_does_not_invent_colored_mana() {
    let mut g = game();
    perm(&mut g, Q, "Void Mirror");
    perm(&mut g, Q, "Sphere of Resistance");
    lands(&mut g, P, "Wastes", 2, false);
    let c = card(&g, "Solitude");
    assert_eq!(altcost::tax(&g, P, c), 1);
    assert!(cast::free_cast_countered(&g, P, c, 0), "the only payment is one colorless mana");
}

#[test]
#[ignore = "adv3: Solitude is offered into Void Mirror with a colorless tax, open"]
fn ai_does_not_pitch_solitude_with_only_a_colorless_tax_payment() {
    let mut g = game();
    perm(&mut g, Q, "Void Mirror");
    perm(&mut g, Q, "Sphere of Resistance");
    perm(&mut g, Q, "Archon of Cruelty");
    lands(&mut g, P, "Wastes", 1, false);
    hand(&mut g, P, &["Solitude", "Swords to Plowshares"]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    assert!(
        !opts.iter().any(|o| o.label.contains("evoke Solitude")),
        "{:?}",
        opts.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
}

#[test]
fn an_adventure_uses_its_own_mana_value_against_chalice() {
    for (n, enters) in [(3, false), (7, true)] {
        let mut g = game();
        chalice(&mut g, n);
        lands(&mut g, P, "Forest", 3, false);
        library(&mut g, P, &["Forest", "Island"]);
        hand(&mut g, P, &["Beanstalk Giant // Fertile Footsteps"]);
        go(&mut g, P, "Fertile Footsteps");
        assert_eq!(g.player(P).lands.len(), 3 + usize::from(enters));
    }
}

#[test]
fn the_wear_half_of_a_split_spell_has_mana_value_two() {
    let mut g = game();
    chalice(&mut g, 2);
    let target = perm(&mut g, Q, "Sol Ring");
    let c = hand(&mut g, P, &["Wear // Tear"])[0];
    pool(&mut g, P, "RR");
    person(&mut g, P, &[("target", "Sol Ring")]);
    assert_eq!(play(&mut g, P, c), None);
    assert!(g.player(P).gy.contains(&c));
    assert!(g.perm(target).on_bf, "Chalice at 2 counters Wear before its removal resolves");
}

#[test]
#[ignore = "adv3: Tear cannot be selected or paid as a separate split half, open"]
fn the_tear_half_of_a_split_spell_is_castable_for_one_white() {
    let mut g = game();
    let target = perm(&mut g, Q, "Rhystic Study");
    let c = hand(&mut g, P, &["Wear // Tear"])[0];
    pool(&mut g, P, "W");
    person(&mut g, P, &[("target", "Rhystic Study")]);
    assert_eq!(play(&mut g, P, c), None, "Tear costs W, not Wear's 1R");
    assert!(!g.perm(target).on_bf);
}

#[test]
fn x_and_multikicker_still_cast_through_paid_spell_hosers() {
    for hoser in ["Vexing Bauble", "Void Mirror", "Lavinia, Azorius Renegade", "Boromir, Warden of the Tower"] {
        for name in ["Walking Ballista", "Everflowing Chalice"] {
            let mut g = game();
            perm(&mut g, Q, hoser);
            lands(&mut g, P, "Island", 6, false);
            hand(&mut g, P, &[name]);
            go(&mut g, P, name);
            assert!(has(&g, P, name), "{name} into {hoser}");
        }
    }
}

#[test]
fn silence_and_chant_mute_both_kinds_but_ranger_captain_allows_creatures() {
    for name in ["Silence", "Orim's Chant"] {
        let mut g = game();
        free(&mut g, P, name, Ctx { face: Some(Q), ..Ctx::default() });
        assert!(t6_table::muted(&g, Q), "{name}");
        assert!(!cast::may_cast_spell(&g, Q, false), "{name}");
        assert!(cast::may_cast_spell(&g, P, false), "{name}: its caster");
    }
    let mut g = game();
    cast::lock_this_turn(&mut g, Q, LockKind::Noncreature);
    assert!(t6_table::muted(&g, Q));
    assert!(cast::may_cast_spell(&g, Q, false));
}

#[test]
fn ordinary_boards_and_unused_rule_of_law_do_not_mute_players() {
    let mut g = game();
    assert!(!t6_table::muted(&g, Q));
    perm(&mut g, P, "Rule of Law");
    assert!(!t6_table::muted(&g, Q));
    let c = card(&g, "Sol Ring");
    cast::record_cast(&mut g, Q, c);
    cast::on_cast(&mut g, Q, c).unwrap();
    assert!(t6_table::muted(&g, Q));
    assert!(!cast::may_cast_spell(&g, Q, false));
}

#[test]
fn empty_and_declined_searches_fire_once_and_nonsearch_shuffle_does_not() {
    for human in [false, true] {
        for empty in [false, true] {
            let mut g = game();
            perm(&mut g, Q, "Archivist of Oghma");
            library(&mut g, P, if empty { &["Sol Ring"] } else { &["Forest", "Island", "Plains"] });
            if human {
                person(&mut g, P, &[("basic land", "decline")]);
            }
            let n = g.player(Q).hand.len();
            zones::land_ramp(&mut g, P, 1, true).unwrap();
            sim_core::engine::life::check_state(&mut g).unwrap();
            assert_eq!(g.player(Q).hand.len(), n + 1, "human={human}, empty={empty}");
            tutors::shuffle_only(&mut g, P);
            sim_core::engine::life::check_state(&mut g).unwrap();
            assert_eq!(g.player(Q).hand.len(), n + 1);
        }
    }
}

#[test]
fn cultivate_with_one_basic_puts_it_onto_the_battlefield() {
    // CR 609.3: with one found, do the first possible instruction. It cannot go to hand instead.
    for human in [false, true] {
        let mut g = game();
        library(&mut g, P, &["Forest", "Sol Ring"]);
        if human {
            person(&mut g, P, &[]);
        }
        free(&mut g, P, "Cultivate", Ctx::default());
        assert_eq!(g.player(P).lands.len(), 1);
        assert!(has(&g, P, "Forest"));
        assert!(g.player(P).hand.is_empty());
    }
}

#[test]
fn unrestricted_search_forces_a_card_and_restricted_search_may_fail() {
    let mut g = game();
    library(&mut g, P, &["Forest", "Island"]);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Demonic Tutor", Ctx::default());
    let searches = h.asked_kind("search");
    assert_eq!(searches.len(), 1);
    assert!(!searches[0].choices.iter().any(|c| c.contains("nothing")));
    let mut g = game();
    library(&mut g, P, &["Forest", "Island"]);
    person(&mut g, P, &[("basic land", "decline")]);
    free(&mut g, P, "Rampant Growth", Ctx::default());
    assert!(g.player(P).lands.is_empty());
}

#[test]
#[ignore = "adv3: searching player still chooses under Opposition Agent, open"]
fn a_person_controlling_opposition_agent_chooses_the_other_players_find() {
    let mut g = game();
    perm(&mut g, Q, "Opposition Agent");
    let forest = card(&g, "Forest");
    library(&mut g, P, &["Forest", "Sol Ring"]);
    person(&mut g, P, &[("Search", "Sol Ring")]);
    let agent = person(&mut g, Q, &[("Search", "Forest")]);
    free(&mut g, P, "Demonic Tutor", Ctx::default());
    assert!(!agent.asked_kind("search").is_empty(), "the Agent's controller must control the search choice");
    assert!(g.player(Q).hand.contains(&forest));
}

#[test]
fn a_paid_commander_and_a_cost_reduced_x_spell_keep_their_stack_values() {
    for human in [false, true] {
        let mut g = game();
        chalice(&mut g, 4);
        set_commander(&mut g, P, "Kinnan, Bonder Prodigy");
        g.player_mut(P).tax = 2;
        lands(&mut g, P, "Breeding Pool", 6, false);
        if human {
            person(&mut g, P, &[]);
            pool(&mut g, P, "GUUU");
            assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast","zone":"cmd"})).unwrap(), None);
        } else {
            let c = card(&g, "Kinnan, Bonder Prodigy");
            assert!(brain::do_cast(&mut g, P, c, Some("cmd")).unwrap());
        }
        assert!(has(&g, P, "Kinnan, Bonder Prodigy"), "commander tax is not mana value");
    }
    let mut g = game();
    chalice(&mut g, 1);
    perm(&mut g, P, "Foundry Inspector");
    lands(&mut g, P, "Island", 3, false);
    hand(&mut g, P, &["Hangarback Walker"]);
    go(&mut g, P, "Hangarback Walker");
    assert!(has(&g, P, "Hangarback Walker"), "X=1 has mana value 2, despite spending 1");
}

#[test]
fn countered_destination_matrix_and_stale_counter_record() {
    for (zone, ctr, expected) in [
        ("hand", "Memory Lapse", "library"),
        ("hand", "Fatehold Charm", "hand"),
        ("hand", "Force of Negation", "exile"),
        ("gy", "Fatehold Charm", "exile"),
        ("mgy", "Memory Lapse", "library"),
        ("mgy", "Counterspell", "gy"),
    ] {
        let mut g = game();
        let c = take(&mut g, P, "Ponder");
        let by = card(&g, ctr);
        cast::countered_to_zone(&mut g, P, c, zone, &Ctx::default(), Some(by)).unwrap();
        let pl = g.player(P);
        let found = match expected {
            "library" => pl.library.contains(&c),
            "hand" => pl.hand.contains(&c),
            "exile" => pl.exile.contains(&c),
            _ => pl.gy.contains(&c),
        };
        assert!(found, "{zone}, {ctr}, {expected}");
    }
    let mut g = game();
    chalice(&mut g, 1);
    g.last_counter = Some(card(&g, "Fatehold Charm"));
    let c = take(&mut g, P, "Ponder");
    let done = cast::cast_unstacked(&mut g, P, c).unwrap();
    assert!(!done.resolves);
    cast::countered(&mut g, P, c, "hand", &done).unwrap();
    assert!(g.player(P).gy.contains(&c), "old Remand must not return the new spell to hand");
}

#[test]
#[ignore = "adv3: AI Grace protects before resolving, open"]
fn grace_has_no_effect_before_its_kaervek_cast_trigger_resolves() {
    for human in [true, false] {
        let mut g = game();
        perm(&mut g, Q, "Kaervek the Merciless");
        g.player_mut(P).life = 1;
        lands(&mut g, P, "Plains", 1, false);
        let c = hand(&mut g, P, &["Angel's Grace"])[0];
        if human {
            person(&mut g, P, &[]);
            pool(&mut g, P, "W");
            assert_eq!(play(&mut g, P, c), None);
        } else {
            t6_table::grace_save(&mut g, P).unwrap();
        }
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert!(!g.player(P).alive, "human={human}: Grace has not resolved when Kaervek deals 1");
    }
}

#[test]
#[ignore = "adv3: sacrificed Flare omits the tax the hoser prediction assumes, open"]
fn a_sacrificed_flare_must_pay_the_tax_that_its_hoser_check_assumes() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    perm(&mut g, Q, "Sphere of Resistance");
    let fodder = perm(&mut g, P, "Imperial Recruiter");
    lands(&mut g, P, "Island", 3, false);
    let c = hand(&mut g, P, &["Flare of Duplication"])[0];
    let spell = take(&mut g, P, "Jeska's Will");
    g.log = Some(vec![]);
    cast::on_cast(&mut g, P, spell).unwrap();
    let log = g.log.as_ref().unwrap().join("\n");
    assert!(!g.perm(fodder).on_bf && !g.player(P).hand.contains(&c), "setup: alternative cost: {log}");
    assert!(!log.contains("Flare of Duplication is countered as it is cast"), "Sphere's tax must be paid: {log}");
    assert!(g.player(P).lands.iter().any(|&l| g.perm(l).tapped), "the tax spends one mana");
}

#[test]
fn transmute_pays_a_discard_before_search_for_both_controllers() {
    // Install lands BEFORE the library: adv2 does it after, consuming both Islands above the desired card.
    for (name, found) in
        [("Drift of Phantasms", "Rhystic Study"), ("Dizzy Spell", "Sol Ring"), ("Muddle the Mixture", "Demonic Tutor")]
    {
        for human in [false, true] {
            let mut g = game();
            perm(&mut g, P, "Bone Miser");
            lands(&mut g, P, "Island", 3, false);
            library(&mut g, P, &["Forest", found, "Island", "Island"]);
            let c = hand(&mut g, P, &[name])[0];
            let before = g.player(P).perms.len();
            if human {
                pool(&mut g, P, "UUU");
                person(&mut g, P, &[("which?", "transmute")]);
                assert_eq!(play(&mut g, P, c), None);
            } else {
                let f = g.registry.get(c).unwrap().hand_options.unwrap();
                let opts = f(&mut g, c, P, Some(false)).unwrap();
                let Some(o) = opts.iter().find(|o| o.label.to_lowercase().contains("transmute")) else {
                    continue; // same as adv2: an AI without a desired target does not transmute
                };
                assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
            }
            sim_core::engine::life::check_state(&mut g).unwrap();
            assert!(g.player(P).gy.contains(&c), "{name}: discarded");
            assert_eq!(g.player(P).hand.len() + g.player(P).perms.len() - before, 2, "{name}, human={human}");
        }
    }
}

#[test]
fn ertai_reaches_dualcasters_enter_trigger_when_the_creature_cannot_be_countered() {
    let mut g = table(&["godo", "seph"]);
    g.log = Some(vec![]);
    perm(&mut g, P, "Destiny Spinner");
    token(&mut g, P, 1);
    hand(&mut g, P, &["Twinflame", "Dualcaster Mage"]);
    lands(&mut g, P, "Mountain", 5, false);
    lands(&mut g, Q, "Island", 2, false);
    lands(&mut g, Q, "Swamp", 2, false);
    hand(&mut g, Q, &["Ertai Resurrected"]);
    let i = combos::combo_index("Dualcaster Mage + a copy spell").unwrap();
    assert!(combos::ready(&g, P, i));
    assert!(combos::attempt(&mut g, P, i as i64).unwrap());
    assert!(has(&g, P, "Dualcaster Mage"), "the spell resolved");
    assert!(has(&g, Q, "Ertai Resurrected"));
    assert_eq!(g.winner, None);
    let log = g.log.as_ref().unwrap().join("\n");
    assert!(log.contains("stops at step 3"), "the actual enter-trigger step: {log}");
}

/// Cast Q's first card in response to the named spell or trigger, passing all other priority.
fn respond_with_first(g: &mut Game, needle: &'static str) -> Arc<ScriptHuman> {
    let mut sent = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            if !sent && r.prompt.contains(needle) {
                sent = true;
                return Answer::Action(serde_json::json!({"do":"cast","card":0}));
            }
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(Q, h.clone());
    h
}

#[test]
#[ignore = "adv3: counter_window loses Desertion destination, open"]
fn desertion_takes_a_creature_cast_through_card_code() {
    let mut g = game();
    let c = hand(&mut g, P, &["Ragavan, Nimble Pilferer"])[0];
    hand(&mut g, Q, &["Desertion"]);
    pool(&mut g, P, "RR");
    pool(&mut g, Q, "UUUUU");
    person(&mut g, P, &[("which?", "dash")]);
    let h = respond_with_first(&mut g, "Ragavan");
    assert_eq!(play(&mut g, P, c), None);
    assert!(!g.player(Q).hand.contains(&card(&g, "Desertion")), "counter was cast: {:?}", h.told());
    assert!(has(&g, Q, "Ragavan, Nimble Pilferer"), "Desertion's destination must survive counter_window");
    assert!(!g.player(P).gy.contains(&c));
}

#[test]
fn stolen_generic_spells_return_to_their_owners_graveyard() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let c = hand(&mut g, P, &["Ponder"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { owner: Some(Q), ..Ctx::default() }).unwrap();
    assert!(g.player(Q).gy.contains(&c));
    assert!(!g.player(P).gy.contains(&c));
}

#[test]
fn krasis_cast_trigger_and_mikaeus_counters_use_the_chosen_x() {
    for human in [false, true] {
        let mut g = game();
        lands(&mut g, P, "Breeding Pool", 6, false);
        let c = hand(&mut g, P, &["Hydroid Krasis"])[0];
        let life = g.player(P).life;
        if human {
            pool(&mut g, P, "GUUUUU");
            person(&mut g, P, &[("choose X", "X = 4")]);
            assert_eq!(play(&mut g, P, c), None);
        } else {
            go(&mut g, P, "Hydroid Krasis");
        }
        assert_eq!(g.player(P).life, life + 2, "human={human}");
        assert_eq!(g.player(P).hand.len(), 2, "human={human}");
        let m = *g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).unwrap();
        assert_eq!(g.perm(m).plus, 4, "human={human}");
    }
    let mut g = game();
    lands(&mut g, P, "Plains", 5, false);
    let c = hand(&mut g, P, &["Mikaeus, the Lunarch"])[0];
    pool(&mut g, P, "WWWWW");
    person(&mut g, P, &[("choose X", "X = 4")]);
    assert_eq!(play(&mut g, P, c), None);
    let m = *g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(m).plus, 4);
}

#[test]
#[ignore = "adv3: nested counter destination leaks into the outer cast, open"]
fn a_nested_cast_does_not_supply_the_outer_spells_counter_destination() {
    let mut g = game();
    g.log = Some(vec![]);
    chalice(&mut g, 5);
    perm(&mut g, P, "Maelstrom Nexus");
    let c = hand(&mut g, P, &["Birgi, God of Storytelling // Harnfel, Horn of Bounty"])[0];
    library(&mut g, P, &["Ponder"]);
    person(&mut g, P, &[("which?", "Harnfel")]);
    pool(&mut g, P, "RRRRR");
    hand(&mut g, Q, &["Force of Negation"]);
    pool(&mut g, Q, "UUU");
    let h = respond_with_first(&mut g, "Ponder");
    assert_eq!(play(&mut g, P, c), None);
    let log = g.log.as_ref().unwrap().join("\n");
    assert!(!g.player(Q).hand.contains(&card(&g, "Force of Negation")), "nested counter cast: {:?}: {log}", h.told());
    assert!(g.player(P).gy.contains(&c), "Chalice, not the earlier Force, counters Harnfel: {log}");
    assert!(!g.player(P).exile.contains(&c));
}

#[test]
fn bribery_searching_an_opponents_library_does_not_trigger_archivist() {
    let r = PlayerId(2);
    let mut g = table(&[KRAUM, SISAY, "yshtola"]);
    perm(&mut g, r, "Archivist of Oghma");
    library(&mut g, Q, &["Llanowar Elves", "Forest"]);
    library(&mut g, r, &["Island"]);
    person(&mut g, P, &[("which opponent", "Sisay")]);
    let n = g.player(r).hand.len();
    free(&mut g, P, "Bribery", Ctx::default());
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(has(&g, P, "Llanowar Elves"));
    // Archivist says an opponent searches THEIR library. Bribery searches someone else's.
    assert_eq!(g.player(r).hand.len(), n, "shuffling the searched library is not its owner's search");
}

#[test]
fn a_failed_search_shuffles_exactly_once_and_clears_the_known_top() {
    let mut g = game();
    library(&mut g, P, &["Forest", "Island", "Swamp", "Mountain", "Plains"]);
    g.player_mut(P).known_top = vec![card(&g, "Plains")];
    person(&mut g, P, &[("basic land", "decline")]);
    let mut expected_rng = g.rng.clone();
    let mut expected_library = g.player(P).library.clone();
    expected_rng.shuffle(&mut expected_library);
    zones::basic_search(&mut g, P, 1, true, 1).unwrap();
    assert_eq!(g.rng, expected_rng, "one shuffle, no second search for Cultivate's second land");
    assert_eq!(g.player(P).library, expected_library);
    assert!(g.player(P).known_top.is_empty());
}

#[test]
fn mindcensor_limits_both_ai_and_person_to_four_cards() {
    for human in [false, true] {
        let mut g = game();
        perm(&mut g, Q, "Aven Mindcensor");
        library(&mut g, P, &["Forest", "Sol Ring", "Demonic Tutor", "Ponder", "Brainstorm"]);
        if human {
            person(&mut g, P, &[]);
        }
        zones::land_ramp(&mut g, P, 1, true).unwrap();
        assert!(g.player(P).lands.is_empty(), "human={human}: Forest is below the top four");
        assert!(g.player(P).library.contains(&card(&g, "Forest")));
    }
}

#[test]
fn copies_put_on_the_stack_are_not_cast_into_chalice_or_bauble() {
    let mut g = game();
    chalice(&mut g, 1);
    perm(&mut g, Q, "Vexing Bauble");
    library(&mut g, P, &["Forest", "Forest", "Forest"]);
    let c = card(&g, "Ponder");
    let before = g.player(P).spells_this_turn;
    cast::copy_spell(&mut g, P, c, Some(&Ctx::default()), false).unwrap();
    assert_eq!(g.player(P).hand.len(), 1);
    assert_eq!(g.player(P).spells_this_turn, before);
}

#[test]
fn abolisher_teferi_and_split_second_are_visible_cast_locks() {
    for name in ["Grand Abolisher", "Teferi, Time Raveler"] {
        let mut g = game();
        perm(&mut g, P, name);
        assert!(t6_table::muted(&g, Q), "{name}");
        assert!(!cast::may_cast_spell(&g, Q, false), "{name}: flash creatures too");
        assert!(!t6_table::muted(&g, P), "{name}: active controller");
    }
    let mut g = game();
    let c = card(&g, "Angel's Grace");
    g.locks_used = true;
    g.stack.push(sim_core::state::StackItem {
        id: 1,
        controller: P,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 0.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Angel's Grace".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    assert!(cast::split_second_up(&g));
    assert!(!cast::may_cast_spell(&g, Q, false));
    assert!(!cast::may_cast_spell(&g, P, false));
}

#[test]
fn lower_tier_ad_nauseam_importance_is_unchanged() {
    let g = game();
    let c = card(&g, "Ad Nauseam");
    let it = sim_core::state::StackItem {
        id: 1,
        controller: P,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: cast::spell_imp(&g, P, c, &Ctx::default()).0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Ad Nauseam".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    };
    let mut lower = g.clone();
    lower.player_mut(Q).key = "yshtola";
    assert_eq!(stack::imp_seen_by(&lower, Q, &it), sim_core::ai::pool::spell_importance_generic(&lower, P, c));
}

#[test]
#[ignore = "adv3: AI Mikaeus is cast for X zero, open"]
fn ai_mikaeus_uses_payable_x_instead_of_casting_a_zero_zero() {
    let mut g = game();
    lands(&mut g, P, "Plains", 5, false);
    let c = hand(&mut g, P, &["Mikaeus, the Lunarch"])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    assert!(has(&g, P, "Mikaeus, the Lunarch"), "five mana available, but Mikaeus was cast for X=0");
    let m = *g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(m).plus, 4);
}

#[test]
#[ignore = "adv3: a pending ability is counted as a live combo permanent, open"]
fn a_permanents_ability_on_the_stack_is_not_the_combo_piece_itself() {
    use sim_core::state::{StackItem, StackKind};
    let mut g = game();
    let basalt = perm(&mut g, P, "Basalt Monolith");
    let cd = g.perm(basalt).card();
    zones::die(&mut g, basalt, "destroy").unwrap();
    g.stack.push(StackItem {
        id: 1,
        controller: P,
        card: Some(cd),
        ctx: Ctx { source: Some(basalt), ..Ctx::default() },
        zone: "ability",
        imp: 3.0,
        aff: vec![],
        generic: false,
        kind: StackKind::Ability,
        name: "Basalt Monolith: untap".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    let c = card(&g, "Kinnan, Bonder Prodigy");
    assert!(
        combos::combo_imp_seen(&g, P, c) < cast::WIN_IMP,
        "the destroyed Monolith's ability cannot supply the Monolith in a Kinnan loop"
    );
}

#[test]
fn talon_gates_from_hand_is_an_ability_during_silence() {
    let mut g = game();
    g.active = Some(Q);
    cast::lock_this_turn(&mut g, P, LockKind::AllSpells);
    let target = perm(&mut g, Q, "Llanowar Elves");
    let c = hand(&mut g, P, &["Talon Gates of Madara"])[0];
    person(&mut g, P, &[("which?", "put Talon Gates"), ("phases out", "Llanowar Elves")]);
    pool(&mut g, P, "CCCC");
    assert_eq!(play(&mut g, P, c), None);
    assert!(has(&g, P, "Talon Gates of Madara"));
    assert!(g.perm(target).phased);
    assert_eq!(g.player(P).spells_this_turn, 0);
}

#[test]
fn cauldron_borrowed_mana_abilities_tap_a_creature_only_once() {
    let mut g = game();
    let cauldron = perm(&mut g, P, "Agatha's Soul Cauldron");
    let mut donors = vec![];
    for name in ["Birds of Paradise", "Priest of Titania"] {
        let c = card(&g, name);
        g.player_mut(P).exile.push(c);
        donors.push(Val::List(vec![Val::Card(c), Val::Player(P)]));
    }
    g.perm_mut(cauldron).data.set(DataKey::Exiled, Val::List(donors));
    let m = perm(&mut g, P, "Elvish Mystic");
    g.perm_mut(m).plus = 1;
    person(&mut g, P, &[]);
    let sources = sim_core::human::mana::sources(&g, P);
    let white = sources.iter().find(|s| s.colours.contains('W')).expect("borrowed Birds");
    let max = sources.iter().map(|s| s.amount).max().unwrap();
    assert_eq!(sim_core::human::mana::available(&g, P), max);
    assert!(!sim_core::human::mana::can_tap_to_pay(&g, P, max, "W"));
    assert_eq!(sim_core::human::mana::tap(&mut g, P, white.id as i64, Some('W')).unwrap(), None);
    assert!(g.perm(m).tapped);
    assert!(sim_core::human::mana::sources(&g, P).is_empty());
}
