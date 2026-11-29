//! Independent adversarial review of aeca88ca. Expectations follow the brief's
//! Oracle text and local KB, not observed engine output. No deck simulations.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::cards::{Colors, Types};
use sim_core::engine::cast::{self, lock_this_turn};
use sim_core::engine::chars::{card_types, has_keyword};
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::values::{colors_of, epow, etgh, has_type, untargetable};
use sim_core::engine::zones::{self, Tokens};
use sim_core::state::{LockKind, Step};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const CALL: &str = "Call of the Conclave";
const TROSTANI: &str = "Trostani, Selesnya's Voice";

fn position(seed: u64) -> Game {
    let mut g = table_with(&["trostani", "seph"], seed, 40);
    // testkit defaults to conservative; review the requested loose profile.
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn funded() -> Game {
    let mut g = position(1);
    lands(&mut g, P0, "Forest", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    g
}

fn centaurs(g: &Game) -> Vec<PermId> {
    g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token && has_type(g, m, "centaur")).collect()
}

fn cast(g: &mut Game) {
    let c = hand(g, P0, &[CALL])[0];
    assert!(brain::do_cast(g, P0, c, None).unwrap(), "paid cast should be accepted");
    flush_triggers(g).unwrap();
}

fn offered(g: &mut Game) -> Option<sim_core::hooks::Opt> {
    brain::main_options(g, P0, false).unwrap().into_iter().find(|o| o.label.contains(CALL))
}

fn game_hash(g: &Game) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{:?}", (&g.players, &g.perms, &g.stack, &g.trig_queue, &g.rng, g.bf_ver)).hash(&mut h);
    h.finish()
}

#[test]
fn token_is_only_a_green_vanilla_nonlegendary_three_three_centaur() {
    let mut g = funded();
    cast(&mut g);
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 1);
    assert_eq!(g.player(P0).perms.len(), 1);
    let m = cs[0];
    let x = g.perm(m);
    assert!(x.token && x.cd.is_none() && x.on_bf && x.sick && !x.tapped);
    assert_eq!((x.owner, x.orig), (P0, P0));
    assert_eq!((x.pow, x.tgh, x.plus), (3, 3, 0));
    assert_eq!((epow(&g, m), etgh(&g, m)), (3, 3));
    assert_eq!(colors_of(&g, m), Colors::from_letters("G"));
    assert_eq!(x.ttypes, ["centaur"]);
    assert_eq!(card_types(&g, m), Types::CREATURE);
    assert!(!sim_core::cardcode::is_legendary(&g, m));
    assert!(!x.fly && !x.dt && !x.vig && !x.lifelink && !x.undying && !x.noatk && !x.army && !x.warrior);
    assert!(x.eot_kw.is_empty());
    for kw in ["flying", "trample", "haste", "vigilance", "lifelink", "deathtouch", "first strike", "indestructible"] {
        assert!(!has_keyword(&g, m, kw), "unexpected {kw}");
    }
    assert_eq!(g.player(P0).gy, [card(&g, CALL)]);
    assert_eq!(g.player(P0).spells_this_turn, 1);
    assert!(g.player(P0).hand.is_empty() && g.stack.is_empty() && g.trig_queue.is_empty());
}

#[test]
fn populate_copies_base_values_without_counters_and_retains_color_and_type() {
    let mut g = funded();
    cast(&mut g);
    let original = centaurs(&g)[0];
    g.perm_mut(original).plus = 5;
    g.perm_mut(original).eot_pt = (7, 7);
    g.perm_mut(original).eot_kw.push("flying");
    g.perm_mut(original).tapped = true;
    sim_core::impls::zur::populate(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 2);
    let copy = *cs.iter().find(|&&m| m != original).unwrap();
    assert_eq!((epow(&g, copy), etgh(&g, copy), g.perm(copy).plus), (3, 3, 0));
    assert_eq!(colors_of(&g, copy), Colors::from_letters("G"));
    assert!(!g.perm(copy).tapped && !has_keyword(&g, copy, "flying"));
    assert!(!sim_core::cardcode::is_legendary(&g, copy));
}

#[test]
fn trigger_suppressors_and_additive_doublers_do_not_change_token_creation() {
    for (effects, owner, copies) in [
        (vec!["Elesh Norn, Mother of Machines"], P1, 0),
        (vec!["Hushbringer"], P1, 0),
        (vec!["Hushbringer"], P0, 0),
        (vec!["Elesh Norn, Mother of Machines"], P0, 2),
        (vec!["Panharmonicon"], P0, 2),
        (vec!["Starfield Vocalist"], P0, 2),
        (vec!["Panharmonicon", "Starfield Vocalist"], P0, 3),
    ] {
        let mut g = funded();
        for name in &effects {
            perm(&mut g, owner, name);
        }
        perm(&mut g, P0, "Cathars' Crusade");
        perm(&mut g, P0, TROSTANI);
        perm(&mut g, P0, "Black Panther, Wakandan King");
        let before = g.player(P0).life;
        let land_before: i32 = g.player(P0).lands.iter().map(|&l| g.perm(l).plus).sum();
        cast(&mut g);
        let cs = centaurs(&g);
        assert_eq!(cs.len(), 1, "{effects:?}");
        assert_eq!(g.perm(cs[0]).plus, copies, "{effects:?}");
        assert_eq!(g.player(P0).life - before, copies * (3 + copies), "{effects:?}");
        let land_after: i32 = g.player(P0).lands.iter().map(|&l| g.perm(l).plus).sum();
        assert_eq!(land_after - land_before, copies, "{effects:?}");
    }
}

#[test]
fn doubled_tokens_each_get_both_crusade_triggers_before_lifegain() {
    let mut g = funded();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, "Cathars' Crusade");
    perm(&mut g, P0, TROSTANI);
    let before = g.player(P0).life;
    cast(&mut g);
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 2);
    // Two enters, two counters per placement: each Centaur is 7/7.
    assert!(cs.iter().all(|&m| (g.perm(m).plus, etgh(&g, m)) == (4, 7)));
    assert_eq!(g.player(P0).life - before, 14);
}

#[test]
fn opponents_doubling_season_does_not_double_our_tokens() {
    let mut g = funded();
    perm(&mut g, P1, "Doubling Season");
    cast(&mut g);
    assert_eq!(centaurs(&g).len(), 1);
}

#[test]
fn solemnity_stops_counters_but_not_the_token_or_its_lifegain() {
    let mut g = funded();
    perm(&mut g, P1, "Solemnity");
    perm(&mut g, P0, "Cathars' Crusade");
    perm(&mut g, P0, TROSTANI);
    perm(&mut g, P0, "Black Panther, Wakandan King");
    let before = g.player(P0).life;
    cast(&mut g);
    assert_eq!(centaurs(&g).len(), 1);
    assert_eq!(etgh(&g, centaurs(&g)[0]), 3);
    assert_eq!(g.player(P0).life - before, 3);
    assert!(g.player(P0).perms.iter().chain(&g.player(P0).lands).all(|&m| g.perm(m).plus == 0));
}

#[test]
fn emiel_can_pay_for_the_token_counter_and_trostani_reads_four_toughness() {
    let mut g = position(1);
    perm(&mut g, P0, "Emiel the Blessed");
    perm(&mut g, P0, TROSTANI);
    lands(&mut g, P0, "Forest", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    let before = g.player(P0).life;
    cast(&mut g);
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 1);
    assert_eq!((g.perm(cs[0]).plus, etgh(&g, cs[0])), (1, 4));
    assert_eq!(g.player(P0).life - before, 4);
    assert_eq!(g.player(P0).pool.total(), 0);
}

#[test]
fn emiel_cannot_reuse_mana_already_spent_casting_the_spell() {
    let mut g = funded();
    perm(&mut g, P0, "Emiel the Blessed");
    cast(&mut g);
    assert_eq!(g.perm(centaurs(&g)[0]).plus, 0);
}

#[test]
fn craterhoof_counts_and_buffs_the_centaur() {
    let mut g = funded();
    cast(&mut g);
    let m = centaurs(&g)[0];
    let hoof = perm(&mut g, P0, "Craterhoof Behemoth");
    assert_eq!((epow(&g, m), etgh(&g, m)), (5, 5));
    assert_eq!((epow(&g, hoof), etgh(&g, hoof)), (7, 7));
    assert!(has_keyword(&g, m, "trample"));
}

#[test]
fn graveyard_replacement_exiles_the_sorcery_but_does_not_stop_its_token() {
    let mut g = funded();
    perm(&mut g, P1, "Rest in Peace");
    cast(&mut g);
    assert_eq!(centaurs(&g).len(), 1);
    assert!(!g.player(P0).gy.contains(&card(&g, CALL)));
    assert_eq!(g.player(P0).exile, [card(&g, CALL)]);
}

#[test]
fn divine_visitation_replaces_the_creature_token_instead_of_adding_an_angel() {
    let mut g = funded();
    perm(&mut g, P0, "Divine Visitation");
    perm(&mut g, P0, "Doubling Season");
    cast(&mut g);
    assert!(centaurs(&g).is_empty());
    let ts: Vec<_> = g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
    assert_eq!(ts.len(), 2);
    for m in ts {
        assert_eq!((epow(&g, m), etgh(&g, m)), (4, 4));
        assert_eq!(colors_of(&g, m), Colors::from_letters("W"));
        // The combat engine reads these intrinsic token flags directly.
        assert!(has_type(&g, m, "angel") && g.perm(m).fly && g.perm(m).vig);
    }
}

#[test]
fn paid_ai_cast_requires_both_colors_and_failed_payment_is_atomic() {
    for (green, white, allowed) in [(2, 0, false), (0, 2, false), (1, 0, false), (0, 1, false), (1, 1, true)] {
        let mut g = position(1);
        lands(&mut g, P0, "Forest", green, false);
        lands(&mut g, P0, "Plains", white, false);
        let c = hand(&mut g, P0, &[CALL])[0];
        let rng = g.rng.clone();
        assert_eq!(offered(&mut g).is_some(), allowed);
        assert_eq!(brain::do_cast(&mut g, P0, c, None).unwrap(), allowed);
        assert_eq!(centaurs(&g).len(), usize::from(allowed));
        assert_eq!(g.player(P0).hand.contains(&c), !allowed);
        assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), if allowed { 2 } else { 0 });
        assert_eq!(g.rng, rng, "neither options nor payment should need random choices");
    }
}

#[test]
fn birds_and_talisman_supply_the_missing_white_and_are_spent_once() {
    for name in ["Birds of Paradise", "Talisman of Unity"] {
        let mut g = position(1);
        lands(&mut g, P0, "Forest", 1, false);
        let source = perm(&mut g, P0, name);
        let life = g.player(P0).life;
        hand(&mut g, P0, &[CALL, CALL]);
        let opt = offered(&mut g).expect("white is payable");
        assert!(act::perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
        assert!(g.perm(source).tapped);
        assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped));
        assert!(offered(&mut g).is_none(), "cannot spend the same sources twice");
        assert!(!act::perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
        assert_eq!(centaurs(&g).len(), 1);
        assert_eq!(g.player(P0).hand.len(), 1);
        assert_eq!(life - g.player(P0).life, i32::from(name == "Talisman of Unity"));
    }
}

#[test]
fn survivor_tax_only_applies_to_opponents_and_needs_a_third_mana() {
    for (owner, extra, allowed) in [(P0, 0, true), (P1, 0, false), (P1, 1, true)] {
        let mut g = funded();
        perm(&mut g, owner, "Thalia, the Survivor");
        lands(&mut g, P0, "Forest", extra, false);
        let c = hand(&mut g, P0, &[CALL])[0];
        assert_eq!(offered(&mut g).is_some(), allowed);
        assert_eq!(brain::do_cast(&mut g, P0, c, None).unwrap(), allowed);
        assert_eq!(centaurs(&g).len(), usize::from(allowed));
        assert_eq!(
            g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(),
            if allowed { 2 + extra } else { 0 }
        );
    }
}

#[test]
fn generic_reduction_never_erases_colored_pips_but_cancels_a_tax() {
    for (tax, white, allowed) in [(false, 0, false), (false, 1, true), (true, 1, true)] {
        let mut g = position(1);
        lands(&mut g, P0, "Forest", 1, false);
        lands(&mut g, P0, "Plains", white, false);
        perm(&mut g, P0, "Pearl Medallion");
        if tax {
            perm(&mut g, P1, "Thalia, the Survivor");
        }
        let c = hand(&mut g, P0, &[CALL])[0];
        assert_eq!(offered(&mut g).is_some(), allowed);
        assert_eq!(brain::do_cast(&mut g, P0, c, None).unwrap(), allowed);
        assert_eq!(centaurs(&g).len(), usize::from(allowed));
    }
}

#[test]
fn rule_of_law_allows_the_first_spell_and_stops_the_second() {
    let mut g = funded();
    perm(&mut g, P1, "Rule of Law");
    hand(&mut g, P0, &[CALL, CALL]);
    let opt = offered(&mut g).unwrap();
    assert!(act::perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
    // Refill mana to isolate the casting restriction from affordability.
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
    assert!(offered(&mut g).is_none());
    assert_eq!(centaurs(&g).len(), 1);
    assert_eq!(g.player(P0).spells_this_turn, 1);
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn noncreature_cast_lock_leaves_card_and_mana_untouched() {
    let mut g = funded();
    let c = hand(&mut g, P0, &[CALL])[0];
    lock_this_turn(&mut g, P0, LockKind::Noncreature);
    assert!(offered(&mut g).is_none());
    assert!(!brain::do_cast(&mut g, P0, c, None).unwrap());
    assert!(g.player(P0).hand.contains(&c));
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
    assert!(centaurs(&g).is_empty());
}

#[test]
fn sorcery_is_illegal_off_turn_outside_main_or_in_response() {
    for (active, step, responding, allowed) in [
        (P0, Step::Main1, 0, true),
        (P0, Step::Main2, 0, true),
        (P1, Step::Main1, 0, false),
        (P0, Step::End, 0, false),
        (P0, Step::Main1, 1, false),
    ] {
        let mut g = funded();
        let c = hand(&mut g, P0, &[CALL])[0];
        pool(&mut g, P0, &[('G', 1), ('W', 1)]);
        g.active = Some(active);
        g.step = step;
        g.responding = responding;
        let problem = sim_core::human::legal::check_cast(&mut g, P0, c, "hand");
        assert_eq!(problem.is_none(), allowed, "{active:?} {step:?}: {problem:?}");
        assert!(!sim_core::human::legal::instant_speed(&g, P0, c));
    }
}

#[test]
fn ai_end_step_window_never_casts_the_sorcery() {
    let mut g = funded();
    hand(&mut g, P0, &[CALL]);
    g.active = Some(P1);
    g.step = Step::End;
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand, [card(&g, CALL)]);
    assert!(centaurs(&g).is_empty());
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn real_opponent_counterspell_spends_both_costs_and_leaves_no_token() {
    let mut g = funded();
    let c = hand(&mut g, P0, &[CALL])[0];
    let counter = hand(&mut g, P1, &["Counterspell"])[0];
    pool(&mut g, P1, &[('U', 2)]);
    let mut used = false;
    let human = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !used {
                used = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|s| s.contains(CALL)).expect("the pending spell"))
        }
    }));
    g.humans.add(P1, human.clone());
    // do_cast reports that the action was taken, including a countered cast.
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(!human.asked_kind("priority").is_empty());
    assert_eq!(g.player(P0).gy, [c]);
    assert_eq!(g.player(P1).gy, [counter]);
    assert_eq!(g.player(P1).pool.total(), 0);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped));
    assert!(centaurs(&g).is_empty() && g.stack.is_empty());
}

#[test]
fn spell_copy_creates_a_second_token_without_a_second_card_or_cast() {
    let mut g = funded();
    perm(&mut g, P1, "Rule of Law");
    cast(&mut g);
    let c = card(&g, CALL);
    cast::copy_spell(&mut g, P0, c, None, false).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(centaurs(&g).len(), 2);
    assert_eq!(g.player(P0).gy, [c]);
    assert_eq!(g.player(P0).spells_this_turn, 1);
}

#[test]
fn granted_flashback_pays_again_creates_a_token_and_exiles_the_card() {
    let mut g = funded();
    cast(&mut g);
    lands(&mut g, P0, "Forest", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    // The engine's public flashback-grant path chooses the only sorcery in gy,
    // pays its printed cost and casts it; no invented native flashback tag.
    cast::flashback_grant(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(centaurs(&g).len(), 2);
    assert!(g.player(P0).gy.is_empty());
    assert_eq!(g.player(P0).exile, [card(&g, CALL)]);
    assert_eq!(g.player(P0).spells_this_turn, 2);
    assert_eq!(g.player(P0).pool.total(), 0);
}

#[test]
#[ignore = "AI flashback_grant bypasses Rule of Law and casts an illegal second spell"]
fn granting_flashback_under_rule_of_law_cannot_cast_a_second_spell() {
    let mut g = funded();
    perm(&mut g, P1, "Rule of Law");
    let c = take(&mut g, P0, CALL);
    g.player_mut(P0).gy.push(c); // in the graveyard from a previous turn
    lands(&mut g, P0, "Mountain", 1, false);
    let grant = hand(&mut g, P0, &["Flashback"])[0];
    assert!(brain::do_cast(&mut g, P0, grant, None).unwrap());
    flush_triggers(&mut g).unwrap();
    // Granting permission does not override the one-spell-per-turn restriction.
    assert_eq!(centaurs(&g).len(), 0);
    assert_eq!(g.player(P0).spells_this_turn, 1);
    assert!(g.player(P0).gy.contains(&c));
    assert!(!g.player(P0).exile.contains(&c));
}

#[test]
#[ignore = "AI flashback_grant casts the sorcery on an opponent's end step"]
fn granting_flashback_on_an_opponents_end_step_does_not_cast_the_sorcery() {
    let mut g = funded();
    let c = take(&mut g, P0, CALL);
    g.player_mut(P0).gy.push(c);
    lands(&mut g, P0, "Mountain", 1, false);
    g.active = Some(P1);
    g.step = Step::End;
    let grant = hand(&mut g, P0, &["Flashback"])[0];
    assert!(brain::do_cast(&mut g, P0, grant, None).unwrap());
    flush_triggers(&mut g).unwrap();
    assert_eq!(centaurs(&g).len(), 0);
    assert_eq!(g.player(P0).spells_this_turn, 1);
    assert!(g.player(P0).gy.contains(&c));
}

#[test]
#[ignore = "AI flashback_grant pays printed cost and omits the noncreature tax"]
fn flashback_recast_pays_the_opponents_noncreature_tax_too() {
    let mut g = position(1);
    perm(&mut g, P1, "Thalia, the Survivor");
    lands(&mut g, P0, "Forest", 2, false);
    lands(&mut g, P0, "Plains", 2, false);
    lands(&mut g, P0, "Mountain", 1, false);
    let c = take(&mut g, P0, CALL);
    g.player_mut(P0).gy.push(c);
    let grant = hand(&mut g, P0, &["Flashback"])[0];
    assert!(brain::do_cast(&mut g, P0, grant, None).unwrap());
    flush_triggers(&mut g).unwrap();
    assert_eq!(centaurs(&g).len(), 1);
    // {1}{R} for the grant, then {1}{G}{W} for the flashback: five mana.
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 5);
    assert_eq!(g.player(P0).exile, [c]);
    assert_eq!(g.player(P0).spells_this_turn, 2);
}

#[test]
fn token_batch_triggers_also_work_with_real_priority_windows() {
    let mut g = funded();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, "Cathars' Crusade");
    perm(&mut g, P0, TROSTANI);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        assert_eq!(r.kind, "priority");
        Answer::Action(json!({"do": "pass"}))
    }));
    g.humans.add(P1, h.clone());
    let before = g.player(P0).life;
    cast(&mut g);
    assert!(!h.asked_kind("priority").is_empty());
    let cs = centaurs(&g);
    assert_eq!(cs.len(), 2);
    assert!(cs.iter().all(|&m| (g.perm(m).plus, etgh(&g, m)) == (4, 7)));
    assert_eq!(g.player(P0).life - before, 14);
    assert!(g.stack.is_empty() && g.trig_queue.is_empty());
}

#[test]
fn actual_ai_main_phases_cast_once_without_double_spending_across_seeds() {
    for seed in [1, 7, 41, 20261128] {
        let run = || {
            let mut g = position(seed);
            let mut settings = (*g.settings).clone();
            settings.temp_scale = 0.0; // highest-utility play, no random refusal
            g.settings = Arc::new(settings);
            lands(&mut g, P0, "Forest", 1, false);
            lands(&mut g, P0, "Plains", 1, false);
            hand(&mut g, P0, &[CALL, CALL]);
            brain::main(&mut g, P0, false).unwrap();
            g.step = Step::Main2;
            brain::main(&mut g, P0, true).unwrap();
            assert_eq!(centaurs(&g).len(), 1, "seed {seed}");
            assert_eq!(g.player(P0).hand, [card(&g, CALL)]);
            assert_eq!(g.player(P0).gy, [card(&g, CALL)]);
            assert_eq!(g.player(P0).spells_this_turn, 1);
            assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped));
            game_hash(&g)
        };
        assert_eq!(run(), run());
    }
}

#[test]
fn identical_paid_sequences_have_identical_game_hash_and_consume_no_rng() {
    for seed in [1, 7, 41, 20261128] {
        let sequence = || {
            let mut g = position(seed);
            lands(&mut g, P0, "Forest", 1, false);
            lands(&mut g, P0, "Plains", 1, false);
            let rng = g.rng.clone();
            cast(&mut g);
            sim_core::impls::zur::populate(&mut g, P0).unwrap();
            assert_eq!(g.rng, rng);
            (game_hash(&g), g.rng.clone())
        };
        assert_eq!(sequence(), sequence());
    }
}

#[test]
fn ordinary_token_creation_and_compiled_spell_have_the_same_rng_cost() {
    let mut g = funded();
    let mut reference = g.clone();
    cast(&mut g);
    zones::make_tokens(
        &mut reference,
        P0,
        Tokens { color: Some(Colors::from_letters("G")), types: vec!["centaur"], ..Tokens::new(1, 3) },
    )
    .unwrap();
    assert_eq!(g.rng, reference.rng);
}

#[test]
fn deck_exports_match_fixture_and_only_the_intended_deck_changed() {
    let root = data_dir().parent().unwrap().to_owned();
    let data: Value = serde_json::from_str(&std::fs::read_to_string(root.join("data/decks.json")).unwrap()).unwrap();
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("tests/fixtures/my_decks_parsed.json")).unwrap())
            .unwrap();
    for deck in data["mine"].as_array().unwrap() {
        let key = deck["key"].as_str().unwrap();
        assert_eq!(deck["cards"], fixture[key], "{key}");
    }
    let trostani = data["mine"].as_array().unwrap().iter().find(|d| d["key"] == "trostani").unwrap();
    let cards = trostani["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 100);
    assert_eq!(cards.iter().filter(|c| *c == CALL).count(), 1);
    assert!(!cards.iter().any(|c| c == "Sterling Grove"));
    // Freeze the pre-swap commit, rather than comparing the export to itself.
    let before = std::process::Command::new("git")
        .current_dir(&root)
        .args(["show", "8b4b4d7c^:data/decks.json"])
        .output()
        .unwrap();
    assert!(before.status.success());
    let mut expected: Value = serde_json::from_slice(&before.stdout).unwrap();
    let deck = expected["mine"].as_array_mut().unwrap().iter_mut().find(|d| d["key"] == "trostani").unwrap();
    let cards = deck["cards"].as_array_mut().unwrap();
    let cut = cards.iter().position(|c| c == "Sterling Grove").expect("the cut was in the pre-swap deck");
    cards[cut] = json!(CALL);
    // later swaps on the same deck (trostani-mirri): Walking Ballista for Mirri, Hangarback Walker for Ugin
    for (out, into) in [("Walking Ballista", "Mirri, Weatherlight Duelist"), ("Hangarback Walker", "Ugin, the Ineffable")] {
        let at = cards.iter().position(|c| c == out).expect("the later cut was in the pre-swap deck");
        cards[at] = json!(into);
    }
    cards.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    assert_eq!(data, expected, "all other deck records, including the pool, must remain unchanged");
}

#[test]
fn sterling_grove_still_shrouds_and_tutors_after_its_removal_from_this_deck() {
    let mut g = funded();
    let grove = perm(&mut g, P0, "Sterling Grove");
    let season = perm(&mut g, P0, "Doubling Season");
    assert!(untargetable(&g, season));
    assert!(!untargetable(&g, grove));
    let target = take(&mut g, P0, "Cathars' Crusade");
    g.player_mut(P0).library = vec![card(&g, "Forest"), target];
    pool(&mut g, P0, &[('C', 1)]);
    let human = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else {
            Answer::Pick(r.choices.iter().position(|s| s.contains("Cathars' Crusade")).expect("tutor choice"))
        }
    }));
    g.humans.add(P0, human);
    let options = g.registry.get(card(&g, "Sterling Grove")).unwrap().options.unwrap();
    let opt = options(&mut g, grove, P0, Some(false)).unwrap().remove(0);
    assert!(act::perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(grove).on_bf);
    assert_eq!(g.player(P0).library.last(), Some(&target));
    assert!(g.player(P0).gy.contains(&card(&g, "Sterling Grove")));
    assert!(!untargetable(&g, season));
    assert!(
        include_str!("practice_trostani.rs")
            .contains("fn a_person_uses_sterling_grove_at_any_time_and_picks_the_enchantment")
    );
}
