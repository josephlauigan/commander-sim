//! Tombstone Stairwell: the AI's rules (impls/marchesa.rs, impls/common.rs `sac_doomed`, engine/zones.rs `sac_worth`,
//! ai/brain.rs `filter_attackers`, ai/pool.rs `attack_filter` and the Skullclamp option): the cast rule, the payment,
//! the end-step sacrifice pass, the doomed-token value, the attack gates, and a play test on the deck table
//! (T-AI1..T-AI8). Every number the rules use is PROVISIONAL (named consts in `impls/marchesa.rs`).

use sim_core::ai::act::perform;
use sim_core::engine::{combat, turn, values, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const STAIR: &str = "Tombstone Stairwell";

const CREATURES: [&str; 12] = [
    "Llanowar Elves",
    "Burglar Rat",
    "Stinkweed Imp",
    "Festering Goblin",
    "Guttersnipe",
    "Hellkite Tyrant",
    "Accursed Marauder",
    "Notion Thief",
    "Deepglow Skate",
    "Triskelion",
    "Walking Ballista",
    "Carrion Feeder",
];

fn two() -> Game {
    table(&["emet_selch_retired", "sheoldred"])
}

fn gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

fn gy_creatures(g: &mut Game, p: PlayerId, from: usize, n: usize) {
    gy(g, p, &CREATURES[from..from + n]);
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

fn sacrificed(g: &Game, p: PlayerId) -> i64 {
    g.player(p).stats.get("creatures_sacrificed").copied().unwrap_or(0) as i64
}

/// the cast priority the card's own rule gives p
fn prio(g: &Game, p: PlayerId) -> i32 {
    let c = card(g, STAIR);
    g.registry.get(c).unwrap().prio.expect("a prio slot")(g, p, c)
}

// ------------------------------------------------------------------ T-AI1
#[test]
fn ai1_cast_rule() {
    // below three creature cards in the graveyard: no
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 2);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Viscera Seer");
    assert_eq!(prio(&g, P0), 0);

    // four creature cards but no death payoff and no outlet: no
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 4);
    assert_eq!(prio(&g, P0), 0);

    // four creature cards, Blood Artist and Viscera Seer: 60
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 4);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Viscera Seer");
    assert_eq!(prio(&g, P0), 60);

    // Rest in Peace on the table: its graveyard is no resource
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 4);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P1, "Rest in Peace");
    assert_eq!(prio(&g, P0), 0);

    // Gravecrawler, Phyrexian Altar and a payoff, no other Zombie: the Gravecrawler branch (72)
    let mut g = two();
    gy(&mut g, P0, &["Gravecrawler"]);
    gy_creatures(&mut g, P0, 0, 3);
    perm(&mut g, P0, "Phyrexian Altar");
    perm(&mut g, P0, "Blood Artist");
    assert_eq!(prio(&g, P0), 72);
    // another Zombie out: the ordinary 60
    perm(&mut g, P0, "Grave Titan"); // not a Zombie itself
    let z = token(&mut g, P0, 2);
    g.perm_mut(z).ttypes = vec!["zombie"];
    assert_eq!(prio(&g, P0), 60);

    // the opposing Zombies cost more than ours are worth: eleven creature cards against one, an outlet but no payoff
    // (one round is worth 6.6 against the 1.0 the opposing Zombie costs: under the 6.0 gate)
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 11);
    gy_creatures(&mut g, P1, 11, 1);
    perm(&mut g, P0, "Viscera Seer");
    assert_eq!(prio(&g, P0), 0);
    // Propaganda taxes those attackers: the threat is a third of that, and it is cast
    perm(&mut g, P0, "Propaganda");
    assert_eq!(prio(&g, P0), 60);
    // with nothing against it the same graveyard is cast
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 11);
    perm(&mut g, P0, "Viscera Seer");
    assert_eq!(prio(&g, P0), 60);
}

// ------------------------------------------------------------------ T-AI2
#[test]
fn ai2_pay_rule() {
    // lets go with an empty graveyard (nothing to make)
    let mut g = two();
    perm(&mut g, P0, "Blood Artist");
    lands(&mut g, P0, "Swamp", 6, false);
    let st = perm(&mut g, P0, STAIR);
    upkeep(&mut g, P0);
    assert!(!g.perm(st).on_bf);

    // lets go at age 4 (the cap is three counters)
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 5);
    perm(&mut g, P0, "Blood Artist");
    lands(&mut g, P0, "Swamp", 8, false);
    let st = perm(&mut g, P0, STAIR);
    g.perm_mut(st).data.set(DataKey::Age, Val::Int(3));
    upkeep(&mut g, P0);
    assert!(!g.perm(st).on_bf);
    assert_eq!(g.perm(st).data.int(DataKey::Age), 4);
}

#[test]
fn ai2b_pays_at_age_two_with_one_black_land_by_sacrificing_tombspawn_to_phyrexian_altar() {
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 4);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Phyrexian Altar");
    lands(&mut g, P0, "Swamp", 1, false);
    lands(&mut g, P0, "Wastes", 2, false); // three mana, one of them black: {2}{B}{B} is one short
    let st = perm(&mut g, P0, STAIR);
    g.perm_mut(st).data.set(DataKey::Age, Val::Int(1));
    let before = sacrificed(&g, P0);
    upkeep(&mut g, P0);
    assert!(g.perm(st).on_bf, "paid with mana from a Tombspawn");
    assert_eq!(g.perm(st).data.int(DataKey::Age), 2);
    assert_eq!(sacrificed(&g, P0) - before, 1, "one Tombspawn went to the Altar");
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
}

#[test]
fn ai2c_pays_with_ashnods_altar_generic_mana() {
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 4);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Ashnod's Altar");
    lands(&mut g, P0, "Swamp", 2, false); // {B}{B}; the generic {2} is one Tombspawn's {C}{C}
    let st = perm(&mut g, P0, STAIR);
    g.perm_mut(st).data.set(DataKey::Age, Val::Int(1));
    let before = sacrificed(&g, P0);
    upkeep(&mut g, P0);
    assert!(g.perm(st).on_bf);
    assert_eq!(sacrificed(&g, P0) - before, 1);
}

#[test]
fn ai2d_with_no_altar_and_no_mana_it_is_let_go_without_sacrificing_tokens() {
    let mut g = two();
    gy_creatures(&mut g, P0, 0, 4);
    perm(&mut g, P0, "Blood Artist");
    lands(&mut g, P0, "Swamp", 1, false);
    let st = perm(&mut g, P0, STAIR);
    g.perm_mut(st).data.set(DataKey::Age, Val::Int(1)); // {2}{B}{B}: not payable
    upkeep(&mut g, P0);
    assert!(!g.perm(st).on_bf);
}

// ------------------------------------------------------------------ T-AI3
#[test]
fn ai3_end_step_pass_sacrifices_to_a_pinging_outlet_unless_an_edict_would_be_fed() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Goblin Bombardment");
    gy_creatures(&mut g, P0, 0, 3);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    let (life, before) = (g.player(P1).life, sacrificed(&g, P0));
    end_step(&mut g, P1);
    assert_eq!(life - g.player(P1).life, 3, "each Tombspawn was sacrificed to Goblin Bombardment first");
    assert_eq!(sacrificed(&g, P0) - before, 3);
    assert!(tombspawn(&g, P0, st).is_empty());

    // with Grave Pact and an opposing Tombspawn on the battlefield (and a real creature for the edict to find) it does not
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Goblin Bombardment");
    perm(&mut g, P0, "Grave Pact");
    gy_creatures(&mut g, P0, 0, 3);
    gy_creatures(&mut g, P1, 3, 1);
    perm(&mut g, P1, "Guttersnipe");
    upkeep(&mut g, P1);
    let (life, before) = (g.player(P1).life, sacrificed(&g, P0));
    end_step(&mut g, P1);
    assert_eq!(g.player(P1).life, life, "no pings");
    assert_eq!(sacrificed(&g, P0), before);
    assert!(tombspawn(&g, P0, st).is_empty());
}

// ------------------------------------------------------------------ T-AI4
#[test]
fn ai4_a_doomed_tombspawn_is_the_cheapest_thing_to_sacrifice() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 1);
    let bear = perm(&mut g, P1, "Guttersnipe"); // a 2/2 nontoken
    upkeep(&mut g, P1);
    let t = tombspawn(&g, P1, st)[0];
    assert!(zones::sac_worth(&g, t) < zones::sac_worth(&g, bear));
    assert!((zones::sac_worth(&g, t) - 0.1 * values::pval(&g, t)).abs() < 1e-9);
    zones::edict(&mut g, P1, false).unwrap(); // an edict on P1
    assert!(!g.perm(t).on_bf, "the Tombspawn took it");
    assert!(g.perm(bear).on_bf);

    // a Tombspawn whose Stairwell has left (it survived: indestructible) is worth its ordinary value again
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 1);
    upkeep(&mut g, P1);
    let t = tombspawn(&g, P1, st)[0];
    let doomed = zones::sac_worth(&g, t);
    g.perm_mut(t).eot_kw.push("indestructible");
    // (it is no longer doomed once it cannot be destroyed: its value is the ordinary one while the Stairwell is out, too)
    assert!((zones::sac_worth(&g, t) - values::pval(&g, t)).abs() < 1e-9);
    zones::die(&mut g, st, "destroy").unwrap();
    assert!(g.perm(t).on_bf);
    assert!(zones::sac_worth(&g, t) > doomed);
    assert!((zones::sac_worth(&g, t) - values::pval(&g, t)).abs() < 1e-9);
}

// ------------------------------------------------------------------ T-AI5
/// a table where P0 faces plenty of untapped power: its danger reading is high
fn dangerous(seed: u64) -> Game {
    let mut g = table_with(&["emet_selch_retired", "sheoldred"], seed, 40);
    g.player_mut(P0).life = 6;
    for _ in 0..3 {
        // distinct cards are not needed for permanents: three Grave Titans' worth of power
        perm(&mut g, P1, "Grave Titan");
    }
    g
}

fn mark(g: &mut Game, t: PermId, st: PermId) {
    g.perm_mut(t).data.set(DataKey::Tombspawn, Val::Perm(st));
}

#[test]
fn ai5_marked_tokens_always_attack_through_filter_attackers_with_no_rng_draw() {
    let mut held_unmarked = 0;
    for seed in 0..40 {
        let mut g = dangerous(seed);
        let st = perm(&mut g, P0, STAIR);
        let marked: Vec<PermId> = (0..3)
            .map(|_| {
                let t = token(&mut g, P0, 2);
                mark(&mut g, t, st);
                t
            })
            .collect();
        let before = g.rng.clone();
        let out = sim_core::ai::brain::filter_attackers(&mut g, P0, marked.clone());
        assert_eq!(out, marked, "seed {seed}: every marked token attacks");
        assert_eq!(g.rng, before, "seed {seed}: no random draw was made for a marked token");

        let plain: Vec<PermId> = (0..3).map(|_| token(&mut g, P0, 2)).collect();
        let out = sim_core::ai::brain::filter_attackers(&mut g, P0, plain.clone());
        held_unmarked += plain.len() - out.len();
    }
    assert!(held_unmarked > 0, "the position is dangerous enough that unmarked tokens are sometimes kept home");
}

#[test]
fn ai5b_marked_tokens_are_never_risky_in_the_pool_attack_filter() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P1, "Grave Titan"); // a blocker that kills a 2/2 and survives
    let m = token(&mut g, P0, 2);
    mark(&mut g, m, st);
    let u = token(&mut g, P0, 2);
    let out = sim_core::ai::attack_filter(&mut g, P0, vec![m, u], P1);
    assert!(out.contains(&m), "the Tombspawn attacks");
    assert!(!out.contains(&u), "the plain token is held back (the control: the filter does act here)");
    // and through the pool filter itself
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![m, u], P1);
    assert!(out.contains(&m) && !out.contains(&u));
}

// ------------------------------------------------------------------ T-AI6
#[test]
fn ai6_priest_of_forgotten_gods_sacrifices_tombspawn_before_real_creatures() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P0, 0, 2);
    let priest = perm(&mut g, P0, "Priest of Forgotten Gods");
    let a = perm(&mut g, P0, "Llanowar Elves");
    let b = perm(&mut g, P0, "Burglar Rat");
    upkeep(&mut g, P1);
    let toks = tombspawn(&g, P0, st);
    assert_eq!(toks.len(), 2);
    let f = g.registry.get(card(&g, "Priest of Forgotten Gods")).unwrap().options.unwrap();
    let opts = f(&mut g, priest, P0, Some(true)).unwrap();
    let act = opts.into_iter().next().and_then(|o| o.act).expect("Priest's ability is offered");
    assert!(perform(&mut g, P0, &act).unwrap());
    assert!(toks.iter().all(|&t| !g.perm(t).on_bf), "the two Tombspawn went");
    assert!(g.perm(a).on_bf && g.perm(b).on_bf, "the real creatures stayed");
}

// ------------------------------------------------------------------ T-AI7
#[test]
fn ai7_an_opponents_tombspawn_attacks_in_its_combat() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 3);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, st).len(), 3);
    let life = g.player(P0).life;
    combat::combat(&mut g, P1).unwrap();
    assert!(life - g.player(P0).life >= 2, "the hasty Zombies attacked P0");
    assert!(tombspawn(&g, P1, st).iter().any(|&t| g.perm(t).tapped));
}

// ------------------------------------------------------------------ Skullclamp (L7 built)
#[test]
fn ai_skullclamp_goes_on_a_doomed_tombspawn_in_the_second_main_phase() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Skullclamp");
    gy_creatures(&mut g, P0, 0, 2);
    lands(&mut g, P0, "Swamp", 2, false);
    upkeep(&mut g, P1);
    let toks = tombspawn(&g, P0, st);
    assert_eq!(toks.len(), 2);
    let s = sim_core::ai::brain::Situation::new(&g, P0);
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(false)).unwrap();
    assert!(!o.iter().any(|x| x.label == "Skullclamp"), "not before combat (first main phase)");
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
    let opt = o.into_iter().find(|x| x.label == "Skullclamp").expect("the clamp is offered on a doomed token");
    let hand = g.player(P0).hand.len();
    assert!(perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.player(P0).hand.len(), hand + 2, "two cards");
    assert_eq!(tombspawn(&g, P0, st).len(), 1);
}

// ------------------------------------------------------------------ T-AI8
#[test]
fn ai8_three_rounds_on_the_deck_table() {
    let keys =
        ["emet_selch_retired", "korvold-jund-sacrifice", "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"];
    let mut g = table_with(&keys, 7, 40);
    g.log = Some(vec![]);
    gy_creatures(&mut g, P0, 0, 5);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Zulaport Cutthroat");
    lands(&mut g, P0, "Swamp", 8, false);
    let st = perm(&mut g, P0, STAIR);
    let mut max_age = 0;
    for r in 1..=3 {
        g.round = r;
        for i in 0..4 {
            let p = PlayerId(i);
            if !g.player(p).alive || g.over {
                continue;
            }
            turn::play_turn(&mut g, p).unwrap();
            max_age = max_age.max(g.perm(st).data.int(DataKey::Age));
            // the game can end in the middle of a turn (Emet-Selch's list has Sheoldred, the Apocalypse, whose draw trigger
            // eliminates the last opponent in his own draw step): no end step follows, so the tokens are not destroyed
            if g.over {
                break;
            }
            // a Tombspawn lives from an upkeep to the next end step: none is left after a turn
            for q in 0..4 {
                for &m in &g.player(PlayerId(q)).perms {
                    if g.perm(m).data.get(DataKey::Tombspawn) == Some(&Val::Perm(st)) {
                        assert!(
                            g.perm(m).phased || values::indestructible(&g, m),
                            "a marked token survived a turn: {}",
                            g.perm(m).name
                        );
                    }
                }
            }
        }
    }
    let log = g.log.take().unwrap();
    let made = log.iter().filter(|l| l.contains("Tombstone Stairwell:") && l.contains("creates")).count();
    assert!(made >= 4, "tokens were created at several upkeeps ({made})");
    assert!(log.iter().any(|l| l.contains("Tombspawn are destroyed")));
    assert!(max_age >= 1, "the cumulative upkeep advanced");
}

// ------------------------------------------------------------------ follow-up fixes (adversarial review F1-F3)
/// F1: the clamp's death is not simultaneous with the end-step destroy, so with Grave Pact and an opponent's doomed
/// Tombspawn on the table the edict would take that token instead of a real creature: the AI does not clamp then.
/// P0 owns the Stairwell, Grave Pact and Skullclamp with three Tombspawn; P1 has one Tombspawn and three real creatures.
#[test]
fn skullclamp_does_not_feed_grave_pact_the_opponents_doomed_token() {
    fn run(clamp: bool) -> usize {
        let mut g = two();
        let st = perm(&mut g, P0, STAIR);
        perm(&mut g, P0, "Grave Pact");
        perm(&mut g, P0, "Skullclamp");
        lands(&mut g, P0, "Swamp", 2, false);
        gy_creatures(&mut g, P0, 0, 3);
        gy_creatures(&mut g, P1, 3, 1);
        let real: Vec<PermId> =
            ["Guttersnipe", "Burglar Rat", "Triskelion"].iter().map(|n| perm(&mut g, P1, n)).collect();
        upkeep(&mut g, P1);
        assert_eq!(tombspawn(&g, P0, st).len(), 3);
        assert_eq!(tombspawn(&g, P1, st).len(), 1);
        if clamp {
            let s = sim_core::ai::brain::Situation::new(&g, P0);
            let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
            if let Some(opt) = o.into_iter().find(|x| x.label == "Skullclamp") {
                assert!(perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
            }
        }
        end_step(&mut g, P1);
        real.iter().filter(|&&m| !g.perm(m).on_bf).count()
    }
    assert_eq!(run(false), 3, "control: the simultaneous batch makes P1 sacrifice all three real creatures");
    assert_eq!(run(true), 3, "with the clamp offered (and not used) the result is the same");
    // the option is not offered at all in that position
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Grave Pact");
    perm(&mut g, P0, "Skullclamp");
    lands(&mut g, P0, "Swamp", 2, false);
    gy_creatures(&mut g, P0, 0, 3);
    gy_creatures(&mut g, P1, 3, 1);
    perm(&mut g, P1, "Guttersnipe");
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, st).len(), 1);
    let s = sim_core::ai::brain::Situation::new(&g, P0);
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
    assert!(!o.iter().any(|x| x.label == "Skullclamp"));
}

/// F2: a marked token whose Stairwell has left (it survived: indestructible) is an ordinary token and goes through the
/// ordinary attack reading, so in a dangerous position it is sometimes kept home
#[test]
fn survivor_of_a_departed_stairwell_is_not_forced_to_attack_like_a_doomed_one() {
    let mut held = 0;
    for seed in 0..40 {
        let mut g = dangerous(seed);
        let st = perm(&mut g, P0, STAIR);
        let toks: Vec<PermId> = (0..3)
            .map(|_| {
                let t = token(&mut g, P0, 2);
                mark(&mut g, t, st);
                g.perm_mut(t).eot_kw.push("indestructible");
                t
            })
            .collect();
        zones::die(&mut g, st, "destroy").unwrap();
        assert!(toks.iter().all(|&t| g.perm(t).on_bf));
        let out = sim_core::ai::brain::filter_attackers(&mut g, P0, toks.clone());
        held += toks.len() - out.len();
    }
    assert!(held > 0, "never held back in 40 dangerous positions");
    // and the pool filter: a survivor is risky against a blocker that kills it, like any plain token
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P1, "Grave Titan");
    let m = token(&mut g, P0, 2);
    mark(&mut g, m, st);
    g.perm_mut(m).eot_kw.push("indestructible");
    let u = token(&mut g, P0, 2);
    zones::die(&mut g, st, "destroy").unwrap();
    let out = sim_core::ai::pool::attack_filter(&mut g, P0, vec![m, u], P1);
    assert!(!out.contains(&m) && !out.contains(&u), "both plain tokens are held back");
}

/// F3: a phased-out Stairwell has no end-step trigger, so its tokens stay and are not doomed
#[test]
fn tombspawn_of_a_phased_out_stairwell_are_not_doomed() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 3);
    upkeep(&mut g, P1);
    let toks = tombspawn(&g, P1, st);
    assert_eq!(toks.len(), 3);
    assert!(sim_core::impls::marchesa::doomed(&g, toks[0]), "doomed while the Stairwell is live");
    g.perm_mut(st).phased = true;
    end_step(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, st).len(), 3, "a phased-out Stairwell's trigger does not happen: they stay");
    assert!(!sim_core::impls::marchesa::doomed(&g, toks[0]), "so they are not doomed");
    assert!((zones::sac_worth(&g, toks[0]) - values::pval(&g, toks[0])).abs() < 1e-9, "ordinary sacrifice value");
}

// ------------------------------------------------------------------ B1: one Skullclamp draws once per turn
#[test]
fn skullclamp_on_doomed_tombspawn_is_once_per_skullclamp_per_turn() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Skullclamp");
    lands(&mut g, P0, "Swamp", 3, false);
    gy_creatures(&mut g, P0, 0, 3);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    let hand = g.player(P0).hand.len();
    let mut performed = 0;
    for _ in 0..3 {
        let s = sim_core::ai::brain::Situation::new(&g, P0);
        let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
        if let Some(opt) = o.into_iter().find(|x| x.label == "Skullclamp") {
            assert!(perform(&mut g, P0, opt.act.as_ref().unwrap()).unwrap());
            performed += 1;
        }
    }
    assert_eq!(performed, 1, "offered once");
    assert_eq!(g.player(P0).hand.len(), hand + 2, "two cards, not six");
    assert_eq!(tombspawn(&g, P0, st).len(), 2, "one token gone");
}

#[test]
fn skullclamp_is_not_offered_on_an_indestructible_tombspawn() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Skullclamp");
    lands(&mut g, P0, "Swamp", 3, false);
    gy_creatures(&mut g, P0, 0, 3);
    upkeep(&mut g, P1);
    for t in tombspawn(&g, P0, st) {
        g.perm_mut(t).eot_kw.push("indestructible"); // Heroic Intervention: it would survive the destroy
    }
    let s = sim_core::ai::brain::Situation::new(&g, P0);
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(true)).unwrap();
    assert!(!o.iter().any(|x| x.label == "Skullclamp"));
}
