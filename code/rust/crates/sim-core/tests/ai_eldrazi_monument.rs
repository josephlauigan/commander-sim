//! Eldrazi Monument: the AI's rules (impls/marchesa.rs, engine/zones.rs `sac_worth`, engine/removal.rs `wipe_victim`,
//! engine/combat.rs `ai_blocks`, ai/brain.rs, ai/pool.rs, ai/decks.rs, impls/mine.rs, cardcode.rs): the fodder, the cast
//! rule, the attack and block reads, the wipe look-ahead, the Stairwell with the Monument out, and a play test on the
//! deck table (A1-A15). Every number the rules use is PROVISIONAL (named consts in `impls/marchesa.rs`).
//!
//! A5 (`a5_*`) pins the optional safe block in `ai_blocks` (decision D4): it is a separate hunk set and can be dropped.

use sim_core::ai::decks;
use sim_core::engine::{combat, removal, turn, values, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::marchesa as mon;
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const MONUMENT: &str = "Eldrazi Monument";
const STAIR: &str = "Tombstone Stairwell";

const CREATURES: [&str; 6] =
    ["Llanowar Elves", "Burglar Rat", "Stinkweed Imp", "Festering Goblin", "Guttersnipe", "Hellkite Tyrant"];

fn two() -> Game {
    table(&["gix", "sheoldred"])
}

fn gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

fn upkeep(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::upkeep(g, p).unwrap();
}

fn end_step(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::end_step(g, p).unwrap();
}

fn tombspawn(g: &Game, q: PlayerId, st: PermId) -> Vec<PermId> {
    g.player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).data.get(DataKey::Tombspawn) == Some(&Val::Perm(st)))
        .collect()
}

fn mark(g: &mut Game, t: PermId, st: PermId) {
    g.perm_mut(t).data.set(DataKey::Tombspawn, Val::Perm(st));
}

fn prio(g: &Game, p: PlayerId, name: &str) -> i32 {
    let c = card(g, name);
    g.registry.get(c).unwrap().prio.expect("a prio slot")(g, p, c)
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && &*g.perm(m).name == name).collect()
}

fn live(g: &Game, p: PlayerId, name: &str) -> bool {
    !named(g, p, name).is_empty()
}

// ------------------------------------------------------------------ A1
/// the creature the upkeep sacrificed, on a fresh table seeded `seed`
fn a1_first(seed: u64) -> String {
    let mut g = table_with(&["gix", "sheoldred"], seed, 40);
    perm(&mut g, P0, MONUMENT);
    let marchesa = perm(&mut g, P0, "Marchesa, the Black Rose");
    g.perm_mut(marchesa).is_cmd = true;
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    perm(&mut g, P0, "Yawgmoth, Thran Physician");
    perm(&mut g, P0, "Llanowar Elves");
    let t = token(&mut g, P0, 1);
    upkeep(&mut g, P0);
    assert!(!g.perm(t).on_bf, "seed {seed}: the token goes first");
    for n in ["Marchesa, the Black Rose", "Mikaeus, the Unhallowed", "Yawgmoth, Thran Physician", "Llanowar Elves"] {
        assert!(live(&g, P0, n), "seed {seed}: {n} stays");
    }
    "token".into()
}

#[test]
fn a1_fodder_tiers_token_then_a_creature_that_comes_back_then_the_rest() {
    for seed in 1..=20 {
        assert_eq!(a1_first(seed), "token");
    }
    // no token: the Elves (Mikaeus's undying brings them back with a counter)
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let marchesa = perm(&mut g, P0, "Marchesa, the Black Rose");
    g.perm_mut(marchesa).is_cmd = true;
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    perm(&mut g, P0, "Yawgmoth, Thran Physician");
    let elves = perm(&mut g, P0, "Llanowar Elves");
    upkeep(&mut g, P0);
    assert!(!g.perm(elves).on_bf);
    let back = named(&g, P0, "Llanowar Elves");
    assert_eq!(back.len(), 1, "undying returned them");
    assert_eq!(g.perm(back[0]).plus, 1);
    for n in ["Marchesa, the Black Rose", "Mikaeus, the Unhallowed", "Yawgmoth, Thran Physician"] {
        assert!(live(&g, P0, n));
    }
    // Marchesa with a counter and Mikaeus: Marchesa goes (she returns at the end step)
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let marchesa = perm(&mut g, P0, "Marchesa, the Black Rose");
    g.perm_mut(marchesa).is_cmd = true;
    g.perm_mut(marchesa).plus = 1;
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    upkeep(&mut g, P0);
    assert!(!g.perm(marchesa).on_bf);
    assert!(live(&g, P0, "Mikaeus, the Unhallowed"));
    // without Marchesa's counter the commander is a key piece: the Elves go before her
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let marchesa = perm(&mut g, P0, "Marchesa, the Black Rose");
    g.perm_mut(marchesa).is_cmd = true;
    let imp = perm(&mut g, P0, "Stinkweed Imp");
    upkeep(&mut g, P0);
    assert!(!g.perm(imp).on_bf && g.perm(marchesa).on_bf, "a plain creature goes before the commander");
}

#[test]
fn a1b_the_tier_outranks_the_sacrifice_value() {
    // a creature that comes back goes before a plain one worth less to lose (Mikaeus's undying)
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let tyrant = perm(&mut g, P0, "Hellkite Tyrant");
    let imp = perm(&mut g, P0, "Zulaport Cutthroat"); // a Human: no undying from Mikaeus
    assert!(values::pval(&g, tyrant) > values::pval(&g, imp), "the control: the Tyrant is worth more");
    upkeep(&mut g, P0);
    assert!(!g.perm(tyrant).on_bf, "the Tyrant is the one that comes back");
    assert!(g.perm(imp).on_bf);
    let back = named(&g, P0, "Hellkite Tyrant");
    assert_eq!(back.len(), 1);
    assert_eq!(g.perm(back[0]).plus, 1);

    // a key piece (the commander) goes last, even when it is worth less than a plain creature
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let tyrant = perm(&mut g, P0, "Hellkite Tyrant");
    let imp = perm(&mut g, P0, "Stinkweed Imp");
    g.perm_mut(imp).is_cmd = true;
    assert!(values::pval(&g, tyrant) > values::pval(&g, imp));
    upkeep(&mut g, P0);
    assert!(!g.perm(tyrant).on_bf && g.perm(imp).on_bf, "the commander is kept");
}

// ------------------------------------------------------------------ A2
#[test]
fn a2_cast_rule() {
    let mut g = two();
    let marchesa = perm(&mut g, P0, "Marchesa, the Black Rose");
    g.perm_mut(marchesa).is_cmd = true;
    assert_eq!(prio(&g, P0, MONUMENT), 0, "Marchesa alone");
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    assert_eq!(prio(&g, P0, MONUMENT), 0, "two key pieces and nothing to eat");
    token(&mut g, P0, 1);
    assert_eq!(prio(&g, P0, MONUMENT), mon::MON_PRIO, "a token to eat");
    assert_eq!(mon::MON_PRIO, 55);

    let mut g = two();
    perm(&mut g, P0, "Ophiomancer");
    assert!(prio(&g, P0, MONUMENT) > 0, "Ophiomancer makes the Snake first");

    let mut g = two();
    for _ in 0..3 {
        perm(&mut g, P0, "Llanowar Elves");
    }
    token(&mut g, P0, 1);
    assert_eq!(prio(&g, P0, MONUMENT), mon::MON_PRIO_WIDE, "four creatures, one a token");

    // a live Stairwell and one doomed Tombspawn of ours: casting it this main phase saves the wave
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..2]);
    let st = perm(&mut g, P0, STAIR);
    let t = token(&mut g, P0, 2);
    mark(&mut g, t, st);
    assert_eq!(prio(&g, P0, MONUMENT), mon::MON_PRIO_STAIR);
    assert_eq!(mon::MON_PRIO_STAIR, 80);
}

// ------------------------------------------------------------------ A3
/// a table where P0 faces plenty of untapped power: its danger reading is high
fn dangerous(seed: u64) -> Game {
    let mut g = table_with(&["gix", "sheoldred"], seed, 40);
    g.player_mut(P0).life = 6;
    for _ in 0..3 {
        perm(&mut g, P1, "Grave Titan");
    }
    g
}

#[test]
fn a3_fliers_attack_with_no_rng_draw_and_without_the_monument_the_draws_happen() {
    let mut drawn_without = 0;
    for seed in 0..40 {
        let mut g = dangerous(seed);
        perm(&mut g, P0, MONUMENT);
        let toks: Vec<PermId> = (0..3).map(|_| token(&mut g, P0, 2)).collect();
        let before = g.rng.clone();
        let out = sim_core::ai::brain::filter_attackers(&mut g, P0, toks.clone());
        assert_eq!(out, toks, "seed {seed}: every flier attacks");
        assert_eq!(g.rng, before, "seed {seed}: no random draw was made for a flier");

        let mut g = dangerous(seed);
        let toks: Vec<PermId> = (0..3).map(|_| token(&mut g, P0, 2)).collect();
        let before = g.rng.clone();
        sim_core::ai::brain::filter_attackers(&mut g, P0, toks);
        drawn_without += (g.rng != before) as usize;
    }
    assert!(
        drawn_without > 0,
        "without the Monument the same tokens are rolled for (the control: the gate is the cause)"
    );
}

#[test]
fn a3b_the_danger_reading_counts_the_opposing_monuments_fliers_as_reaching() {
    let danger = |monument: bool| {
        let mut g = two();
        for _ in 0..3 {
            if monument {
                token(&mut g, P1, 2); // 3/3 fliers under the Monument
            } else {
                token(&mut g, P1, 3); // the same 3/3 on the ground
            }
        }
        if monument {
            perm(&mut g, P1, MONUMENT);
        }
        sim_core::ai::brain::Situation::new(&g, P0).danger
    };
    assert!(danger(true) > danger(false), "{} vs {}", danger(true), danger(false));
}

// ------------------------------------------------------------------ A4
fn a4_board(monument: bool) -> (Game, PermId) {
    let mut g = two();
    let pc = perm(&mut g, P0, "Guttersnipe");
    if monument {
        perm(&mut g, P0, MONUMENT);
    }
    let bats = perm(&mut g, P1, "Mirkwood Bats");
    g.perm_mut(bats).eot_pt = (2, 2); // 4/5: kills a 3-toughness attacker and survives 4 damage
    (g, pc)
}

#[test]
fn a4_an_indestructible_flier_is_not_held_back_by_a_blocker() {
    let (mut g, pc) = a4_board(true);
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![pc], P1);
    assert_eq!(out, vec![pc], "it cannot die to the block");
    let (mut g, pc) = a4_board(false);
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![pc], P1);
    assert!(out.is_empty(), "the same board without the Monument holds it back: the gate is the cause");
}

// ------------------------------------------------------------------ A5 (D4: the safe block)
fn a5_board(monument: bool, seed: u64) -> (Game, PermId, PermId) {
    let mut g = table_with(&["gix", "sheoldred"], seed, 40);
    let atk = token(&mut g, P1, 5);
    if monument {
        perm(&mut g, P0, MONUMENT);
    }
    let blocker = token(&mut g, P0, 1); // a 2/2 under the Monument: indestructible and a flier
    (g, atk, blocker)
}

#[test]
fn a5_an_indestructible_blocker_is_a_safe_block_with_no_rng_draw() {
    let mut changed_without = 0;
    for seed in 0..20 {
        let (g, atk, blocker) = a5_board(true, seed);
        let mut rng = g.rng.clone();
        let before = rng.clone();
        let a = combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng);
        assert_eq!(a, vec![(atk, blocker)], "seed {seed}");
        assert_eq!(rng, before, "seed {seed}: no draw");

        let (g, atk, _) = a5_board(false, seed);
        let mut rng = g.rng.clone();
        let before = rng.clone();
        let a = combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng);
        assert!(a.is_empty() || rng != before, "seed {seed}: without the Monument a block is the chump draw's");
        changed_without += (rng != before) as usize;
    }
    assert!(changed_without > 0, "the chump draw happens without the Monument");
}

#[test]
fn a5c_an_indestructible_attacker_is_not_blocked_as_a_kill() {
    let build = |monument: bool| {
        let mut g = two();
        let atk = token(&mut g, P1, 2);
        if monument {
            perm(&mut g, P1, MONUMENT);
        }
        let bats = perm(&mut g, P0, "Mirkwood Bats");
        g.perm_mut(bats).eot_pt = (2, 2); // a 4/5 flier: kills a 2/2 or a 3/3 and survives either
        (g, atk, bats)
    };
    let (g, atk, bats) = build(false);
    let mut rng = g.rng.clone();
    let before = rng.clone();
    assert_eq!(combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng), vec![(atk, bats)]);
    assert_eq!(rng, before, "a good block: no draw");
    // under the attacker's Monument it is a 3/3 flier that cannot die: the 4/5 kills nothing
    let (g, atk, _) = build(true);
    let mut rng = g.rng.clone();
    let before = rng.clone();
    combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng);
    assert!(rng != before, "no good block and no trade: only the chump draw is left");
}

#[test]
fn a5d_an_indestructible_attacker_is_not_traded_with() {
    let build = |monument: bool| {
        let mut g = two();
        let atk = perm(&mut g, P1, "Grave Titan");
        if monument {
            perm(&mut g, P1, MONUMENT);
        }
        let bats = perm(&mut g, P0, "Mirkwood Bats");
        g.perm_mut(bats).eot_pt = (5, 0); // a 7/3 flier: kills a 6/6 or a 7/7, and dies to it
        (g, atk, bats)
    };
    let (g, atk, bats) = build(false);
    let mut rng = g.rng.clone();
    let before = rng.clone();
    assert_eq!(
        combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng),
        vec![(atk, bats)],
        "a trade for a bigger creature"
    );
    assert_eq!(rng, before);
    let (g, atk, _) = build(true);
    let mut rng = g.rng.clone();
    let before = rng.clone();
    combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng);
    assert!(rng != before, "the Monument's 7/7 cannot be killed: no trade, only the chump draw is left");
}

/// F3 of the adversarial review: -1/-1 counters (infect, wither) kill an indestructible creature, so the `good` filter must
/// not read an indestructible blocker as safe against such an attacker (a 7/2 Mirkwood Bats would "kill the attacker and
/// survive" and then die to two counters). The reviewer's table used a Grave Titan; its two Zombie tokens are indestructible
/// 3/3 blockers that really are good blocks, so a bare creature with no enters trigger is used here.
#[test]
fn a5e_good_block_against_infect_or_wither_costs_the_blocker() {
    for (attacker, wither) in [("Ichor Rats", false), ("Guttersnipe", true)] {
        let mut g = two();
        perm(&mut g, P1, MONUMENT);
        let b = perm(&mut g, P1, "Mirkwood Bats");
        g.perm_mut(b).eot_pt = (4, -2); // a 7/2 flier under the Monument: it kills a 2/1 and dies to two -1/-1 counters
        let a = perm(&mut g, P0, attacker); // Ichor Rats is a 2/1 infect
        if wither {
            g.perm_mut(a).eot_kw.push("wither");
        }
        g.perm_mut(a).sick = false;
        assert!(values::pval(&g, b) > values::pval(&g, a), "{attacker}: the control: the Bats are worth more");
        assert!(values::indestructible(&g, b) && values::etgh(&g, b) <= values::epow(&g, a));
        let mut rng = g.rng.clone();
        let before = rng.clone();
        let assign = combat::ai_blocks(&g, P0, &[a], P1, &[], &mut rng);
        assert!(rng != before, "{attacker}: no free block, only the chump draw is left ({assign:?})");
    }
}

/// the mirror: an infect blocker kills an indestructible attacker with counters, so it is a good block
#[test]
fn a5f_an_infect_blocker_kills_an_indestructible_attacker() {
    let mut g = two();
    let atk = token(&mut g, P1, 2);
    perm(&mut g, P1, MONUMENT); // a 3/3 flier that cannot die to damage
    let bats = perm(&mut g, P0, "Mirkwood Bats");
    g.perm_mut(bats).eot_pt = (2, 2); // 4/5
    g.perm_mut(bats).eot_kw.push("infect");
    let mut rng = g.rng.clone();
    let before = rng.clone();
    assert_eq!(combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng), vec![(atk, bats)]);
    assert_eq!(rng, before, "a good block: no draw");
}

#[test]
fn a5b_the_safe_block_is_not_made_against_infect() {
    let (mut g, atk, _) = a5_board(true, 1);
    g.perm_mut(atk).eot_kw.push("infect");
    let mut rng = g.rng.clone();
    let before = rng.clone();
    combat::ai_blocks(&g, P1, &[atk], P0, &[], &mut rng);
    assert!(rng != before, "-1/-1 counters would kill it: no free block, the chump draw is made");
}

// ------------------------------------------------------------------ A6
#[test]
fn a6_the_wipe_look_ahead_sees_the_shield() {
    let build = |monument: bool| {
        let mut g = two();
        if monument {
            perm(&mut g, P0, MONUMENT);
        }
        perm(&mut g, P0, "Guttersnipe");
        perm(&mut g, P0, "Llanowar Elves");
        token(&mut g, P0, 2);
        perm(&mut g, P1, "Llanowar Elves");
        perm(&mut g, P1, "Burglar Rat");
        g
    };
    let g = build(true);
    let (ol, ml, _) = decks::wipe_eval(&g, P0, "dmg13");
    assert_eq!(ml, 0.0, "Blasphemous Act does not hurt the shielded board");
    assert!(ol > 0.0);
    let (ol, ml, _) = decks::wipe_eval(&g, P1, "destroy");
    assert_eq!(ol, 0.0, "the opponents' Wrath does not hit P0's creatures");
    assert!(ml > 0.0);
    let (ol, _, _) = decks::wipe_eval(&g, P1, "minus");
    assert!(ol > 0.0, "-X/-X still counts them");
    let (_, ml, _) = decks::wipe_eval(&build(false), P0, "dmg13");
    assert!(ml > 0.0, "without the Monument they count");
    // the rule itself (wipe_loss reads it)
    assert_eq!(decks::wipe_loss(&g, P0, "dmg13", P1), 0.0);
    assert!(decks::wipe_loss(&g, P0, "minus", P1) > 0.0);
}

/// the control of the above: a deathtouch blocker does not kill an indestructible attacker, so it stays safe
#[test]
fn a4c_an_indestructible_attacker_stays_safe_against_a_deathtouch_blocker() {
    let (mut g, pc) = a4_board(true);
    let bats = named(&g, P1, "Mirkwood Bats")[0];
    g.perm_mut(bats).eot_kw.push("deathtouch");
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![pc], P1);
    assert_eq!(out, vec![pc], "deathtouch destroys, and it cannot be destroyed");
}

/// the guard is per blocker: an infect creature too small for its counters to kill the attacker is no risk
#[test]
fn a4d_an_infect_blocker_without_the_power_does_not_make_the_attacker_unsafe() {
    let (mut g, pc) = a4_board(true);
    let elves = perm(&mut g, P1, "Llanowar Elves"); // a 1/1: one counter does not kill a 3/3
    g.perm_mut(elves).eot_kw.push("infect");
    g.perm_mut(elves).eot_kw.push("flying"); // so that it can block the flier
    assert!(combat::can_block(&g, elves, pc));
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![pc], P1);
    assert_eq!(out, vec![pc], "only the 4/5 Bats can hurt it, and not by killing it");
}

/// S1 of the final review: Austere Command's mode choice does not count creatures the Monument shields
#[test]
fn a6b_austere_modes_do_not_count_shielded_creatures() {
    let build = |monument: bool| {
        let mut g = two();
        for n in ["Guttersnipe", "Llanowar Elves", "Burglar Rat", "Stinkweed Imp", "Festering Goblin"] {
            perm(&mut g, P1, n);
        }
        if monument {
            perm(&mut g, P1, MONUMENT);
        }
        g
    };
    let modes = decks::wipe_modes(&build(false), P0, "austere2");
    assert!(modes.contains(&"le3"), "the control: small creatures are worth a mode: {modes:?}");
    let modes = decks::wipe_modes(&build(true), P0, "austere2");
    assert!(!modes.contains(&"le3"), "shielded creatures are not hit: {modes:?}");
}

/// the infect and wither guard of `ai_blocks`, mirrored in the pool attack filter: a blocker with -1/-1 counters threatens an
/// indestructible attacker
#[test]
fn a4b_an_indestructible_attacker_is_held_back_by_an_infect_blocker() {
    let (mut g, pc) = a4_board(true);
    let bats = named(&g, P1, "Mirkwood Bats")[0];
    g.perm_mut(bats).eot_kw.push("infect");
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![pc], P1);
    assert!(out.is_empty(), "the 4/5 infect flier kills it with counters: held back like any attacker");
}

// ------------------------------------------------------------------ A7
#[test]
fn a7_doomed_and_sac_worth_with_the_monument() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    let m = perm(&mut g, P0, MONUMENT);
    let t = token(&mut g, P0, 2);
    mark(&mut g, t, st);
    assert!(!mon::doomed(&g, t), "an indestructible Tombspawn survives the destroy");
    let w = zones::sac_worth(&g, t);
    assert!((w - (values::pval(&g, t) + mon::MON_KEEP)).abs() < 1e-9, "{w}");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(mon::doomed(&g, t));
    let w = zones::sac_worth(&g, t);
    assert!((w - mon::STAIR_DOOMED * values::pval(&g, t)).abs() < 1e-9, "{w}");
}

// ------------------------------------------------------------------ A8
#[test]
fn a8_the_end_step_pass_leaves_your_tombspawn_alone() {
    for monument in [true, false] {
        let mut g = two();
        gy(&mut g, P0, &CREATURES[0..3]);
        let st = perm(&mut g, P0, STAIR);
        perm(&mut g, P0, "Goblin Bombardment");
        if monument {
            perm(&mut g, P0, MONUMENT);
        }
        upkeep(&mut g, P1);
        assert_eq!(tombspawn(&g, P0, st).len(), 3);
        let life = g.player(P1).life;
        end_step(&mut g, P1);
        if monument {
            assert_eq!(tombspawn(&g, P0, st).len(), 3, "all three stay");
            assert_eq!(g.player(P1).life, life, "Goblin Bombardment was not used");
        } else {
            assert!(tombspawn(&g, P0, st).is_empty());
            assert_eq!(life - g.player(P1).life, 3, "T-AI3: sacrificed to the Bombardment");
        }
    }
}

// ------------------------------------------------------------------ A9
#[test]
fn a9_the_stairwell_is_let_go_after_one_round_under_the_monument() {
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..4]);
    perm(&mut g, P0, "Blood Artist");
    lands(&mut g, P0, "Swamp", 4, false);
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, MONUMENT);
    upkeep(&mut g, P0);
    assert!(!g.perm(st).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)));
    let toks = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count();
    assert_eq!(toks, 3, "four were made, the Monument ate one, its leaving cannot destroy the rest");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "nothing was paid");
    // the same board without the Monument pays (the control)
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..4]);
    perm(&mut g, P0, "Blood Artist");
    lands(&mut g, P0, "Swamp", 4, false);
    let st = perm(&mut g, P0, STAIR);
    upkeep(&mut g, P0);
    assert!(g.perm(st).on_bf, "paid without the Monument");
}

// ------------------------------------------------------------------ A10
#[test]
fn a10_the_stairwell_cast_rule_under_the_monument() {
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..3]);
    assert_eq!(prio(&g, P0, STAIR), 0, "no payoff and no outlet: nothing to do with the Zombies");
    perm(&mut g, P0, MONUMENT);
    assert_eq!(prio(&g, P0, STAIR), mon::STAIR_PRIO_MON);
    assert_eq!(mon::STAIR_PRIO_MON, 70);
}

// ------------------------------------------------------------------ A11
#[test]
fn a11_opposing_removal_aims_at_the_monument() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    assert!((values::pval(&g, m) - mon::MON_PVAL).abs() < 1e-9, "{}", values::pval(&g, m));
    gy(&mut g, P0, &CREATURES[0..2]);
    let st = perm(&mut g, P0, STAIR);
    let skull = perm(&mut g, P0, "Skullclamp");
    let sol = perm(&mut g, P0, "Sol Ring");
    let t = token(&mut g, P0, 2);
    mark(&mut g, t, st);
    let v = values::pval(&g, m);
    assert!((v - (mon::MON_PVAL + mon::MON_PVAL_STAIR)).abs() < 1e-9, "{v}");
    assert!(v > values::pval(&g, skull) && v > values::pval(&g, sol));
    let targets = removal::legal_targets(&g, P1, "destroy", "p", false, None);
    assert!(targets.contains(&m));
    let best = sim_core::engine::zones::max_by(&targets, |x| values::pval(&g, x)).unwrap();
    assert_eq!(best, m, "Beast Within-type removal picks the Monument");
}

// ------------------------------------------------------------------ A12
#[test]
fn a12_skullclamp_is_not_offered_on_a_creature_the_monument_made_a_2_2() {
    for monument in [false, true] {
        let mut g = two();
        perm(&mut g, P0, "Skullclamp");
        perm(&mut g, P0, "Llanowar Elves");
        lands(&mut g, P0, "Swamp", 1, false);
        if monument {
            perm(&mut g, P0, MONUMENT);
        }
        let s = sim_core::ai::brain::Situation::new(&g, P0);
        let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
        assert_eq!(o.iter().any(|x| x.label == "Skullclamp"), !monument, "monument={monument}");
    }
    // and not a Tombspawn under it
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..2]);
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, MONUMENT);
    perm(&mut g, P0, "Skullclamp");
    lands(&mut g, P0, "Swamp", 1, false);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 2);
    let s = sim_core::ai::brain::Situation::new(&g, P0);
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
    assert!(!o.iter().any(|x| x.label == "Skullclamp"));
}

// ------------------------------------------------------------------ A13
#[test]
fn a13_line_1_does_not_fire_without_an_outlet_in_play() {
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let t = perm(&mut g, P0, "Triskelion");
    g.perm_mut(t).plus = 0;
    perm(&mut g, P0, MONUMENT);
    lands(&mut g, P0, "Swamp", 6, false);
    let o = sim_core::impls::combos::combo_options(&mut g, P0, 0.0, Some(false)).unwrap();
    assert!(
        !o.iter().any(|x| x.label.contains("Mikaeus + Triskelion")),
        "{:?}",
        o.iter().map(|x| &x.label).collect::<Vec<_>>()
    );
    turn::play_turn(&mut g, P0).unwrap();
    assert!(!g.over, "no win without an outlet");
}

// ------------------------------------------------------------------ A14
#[test]
fn a14_an_opposing_toxic_deluge_kills_the_shielded_board() {
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let pc = perm(&mut g, P0, "Guttersnipe");
    let t = token(&mut g, P0, 2);
    let life = g.player(P1).life;
    let c = take(&mut g, P1, "Toxic Deluge");
    g.player_mut(P1).hand.push(c);
    assert!(sim_core::engine::cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap().was_cast());
    assert!(!g.perm(pc).on_bf && !g.perm(t).on_bf);
    assert_eq!(life - g.player(P1).life, 3, "X is the biggest toughness on the table: the 3/3 token");
}

// ------------------------------------------------------------------ A15
#[test]
fn a15_three_rounds_on_the_deck_table() {
    let keys = ["gix", "korvold-jund-sacrifice", "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"];
    // seed 8, not 7: with seed 7 the Gix list draws Viscera Seer (a free outlet since 2026-12-06) and the AI sacrifices
    // the Tombspawn to it before the end step this test watches
    let mut g = table_with(&keys, 8, 40);
    g.log = Some(vec![]);
    gy(&mut g, P0, &CREATURES[0..4]);
    perm(&mut g, P0, "Blood Artist");
    lands(&mut g, P0, "Swamp", 6, false);
    let m = perm(&mut g, P0, MONUMENT);
    let st = perm(&mut g, P0, STAIR);
    let mut eaten = 0;
    for r in 1..=3 {
        g.round = r;
        for i in 0..4 {
            let p = PlayerId(i);
            if !g.player(p).alive || g.over {
                continue;
            }
            let was_live = g.perm(m).on_bf;
            let before = g.log.as_ref().map_or(0, |l| l.len());
            turn::play_turn(&mut g, p).unwrap();
            if p == P0 && was_live {
                let l = g.log.as_ref().unwrap();
                let hit = l[before..]
                    .iter()
                    .any(|x| x.contains("to Eldrazi Monument") || x.contains("Eldrazi Monument is sacrificed"));
                assert!(hit, "round {r}: the Monument's upkeep sacrificed a creature or itself");
                eaten += 1;
            }
            for q in 0..4 {
                for &t in &g.player(PlayerId(q)).perms {
                    if g.perm(t).data.get(DataKey::Tombspawn) == Some(&Val::Perm(st)) && q != 0 && g.perm(m).on_bf {
                        assert!(g.perm(t).phased || values::indestructible(&g, t) || !g.perm(t).on_bf);
                    }
                }
            }
            if p == P0 && r == 1 {
                assert!(!g.perm(st).on_bf, "the Stairwell is gone after P0's first upkeep");
                if g.perm(m).on_bf {
                    let mine = g
                        .player(P0)
                        .perms
                        .iter()
                        .filter(|&&x| g.perm(x).data.get(DataKey::Tombspawn).is_some())
                        .count();
                    assert!(mine >= 1, "P0's Tombspawn survived their own end step");
                }
            }
        }
    }
    assert!(eaten >= 1);
}
