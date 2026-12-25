//! Adversarial tests, fifth pass over the Vivi set (casting locks, death punishers, the library reserve, removal aim
//! and modes, X removal). Written by a reviewer, not by the author. An `#[ignore]`d test proves an open defect and
//! fails when it is run; the others are attacks that hold.
use sim_core::ai::{act, brain, guards, lethal};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, combat, life, mana, removal, turn, zones};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::tag::Tag;
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

/// P's first main phase at a three-player table: no hands, libraries of Wastes
fn seat(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
        fill(&mut g, q, 40);
    }
    g
}

/// q's library is n Wastes
fn fill(g: &mut Game, q: PlayerId, n: usize) {
    let w = card(g, "Wastes");
    g.player_mut(q).library = vec![w; n];
}

fn left(g: &Game, q: PlayerId) -> usize {
    g.player(q).library.len()
}

fn untapped(g: &Game) -> usize {
    g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

/// answers each question with the choice that holds `0` (else the first), and passes priority
struct Aim(&'static str, Mutex<Vec<String>>);
impl Human for Aim {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let choices: Vec<String> = r.choices.iter().map(|c| c.to_string()).collect();
        self.1.lock().unwrap().push(format!("{}: {choices:?}", r.prompt));
        if choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(choices.iter().position(|c| c.contains(self.0)).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

fn person(g: &mut Game, aim: &'static str) {
    g.humans.add(P, Arc::new(Aim(aim, Mutex::new(vec![]))));
}

/// the fewest cards P's library can hold for P to live from its end step until it acts again: both opponents' turn
/// starts and its own are played by the engine
fn needed(g: &Game) -> usize {
    let lives = |n: usize| {
        let mut h = g.clone();
        fill(&mut h, P, n);
        h.step = Step::End;
        for q in [Q, R, P] {
            if h.over || !h.player(P).alive {
                break;
            }
            turn::step_start(&mut h, q).unwrap();
            life::check_state(&mut h).unwrap();
        }
        h.player(P).alive
    };
    (0..20).find(|&n| lives(n)).expect("twenty cards are enough")
}

/// the boards (deck, P's permanents) on which the AI keeps fewer cards than `needed`
fn short_of(boards: &[(&'static str, &[&str])]) -> Vec<String> {
    let mut short = vec![];
    for (key, mine) in boards {
        let mut g = seat(key);
        for n in *mine {
            perm(&mut g, P, n);
        }
        let (kept, need) = (guards::library_reserve(&g, P), needed(&g));
        if kept < need {
            short.push(format!("{key} {mine:?}: {kept} kept, {need} needed"));
        }
    }
    short
}

// ------------------------------------------------------------------ the library reserve
#[test]
#[ignore = "advv5: the reserve leaves out The Theorist's draws in the opponents' draw steps, open"]
fn the_reserve_counts_the_theorists_draws() {
    let short = short_of(&[
        ("noctis", &["The Theorist, Jace Beleren"]),
        ("noctis", &["The Theorist, Jace Beleren", "Necropotence"]),
    ]);
    assert!(short.is_empty(), "{short:#?}");
}

#[test]
#[ignore = "advv5: the reserve stops at the draw step, before Summon: Bahamut's chapter III, open"]
fn the_reserve_counts_bahamuts_third_chapter() {
    let mut g = seat("zirda");
    let b = perm(&mut g, P, "Summon: Bahamut");
    turn::step_start(&mut g, P).unwrap(); // chapter II
    (g.step, g.active) = (Step::Main1, Some(P));
    assert!(g.perm(b).on_bf, "{:?}", g.log);
    let (kept, need) = (guards::library_reserve(&g, P), needed(&g));
    assert!(kept >= need, "{kept} kept, {need} needed");
}

#[test]
#[ignore = "advv5: the reserve leaves out what p's own end step draws (Rakdos, Patron of Chaos), open"]
fn the_reserve_counts_the_draws_of_ps_own_end_step() {
    let mut g = seat("kaalia-mardu-creature-cheat");
    perm(&mut g, P, "Rakdos, Patron of Chaos");
    let kept = guards::library_reserve(&g, P);
    fill(&mut g, P, kept);
    turn::end_step(&mut g, P).unwrap();
    g.step = Step::End;
    turn::step_start(&mut g, P).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive, "{kept} kept: P drew from an empty library");
}

/// boards of the owned decks (and the pool) whose next draws the reserve does count
#[test]
fn the_reserve_covers_the_draws_of_the_next_upkeep_and_draw_step() {
    let short = short_of(&[
        ("cloud", &[]),
        ("cloud", &["Phyrexian Arena"]),
        ("cloud", &["Howling Mine"]),
        ("cloud", &["Phyrexian Arena", "Howling Mine", "Sylvan Library"]),
        ("cloud", &["Necropotence"]),
        ("mikaeus", &["Phyrexian Arena", "Necropotence"]),
        ("cloud", &["Solitary Confinement"]),
    ]);
    assert!(short.is_empty(), "{short:#?}");
}

#[test]
#[ignore = "advv5: Staff of Domination stops at 3 cards though the next draws take more, open"]
fn staff_of_domination_leaves_what_the_next_draws_take() {
    let mut g = seat("jin_gitaxias");
    perm(&mut g, P, "Phyrexian Arena");
    g.player_mut(P).delayed_draws = 3; // ("draw a card at the beginning of the next turn's upkeep")
    let need = guards::library_reserve(&g, P);
    assert!(need > sim_core::impls::karn_engines::SAFE_LIBRARY, "{need}");
    fill(&mut g, P, 12);
    sim_core::impls::karn_engines::staff_draw_down(&mut g, P).unwrap();
    assert!(left(&g, P) >= need, "{} left, {need} needed", left(&g, P));
}

/// the draws a triggered ability makes without "may" are made, however small the library
#[test]
#[ignore = "advv5: Bloodgift Demon, Korvold and The Gitrog Monster skip a mandatory draw at a small library, open"]
fn a_draw_that_is_no_choice_is_made() {
    let mut skipped = vec![];
    // Bloodgift Demon: "target player draws a card and loses 1 life" (an opponent may be the target, nobody may not)
    let mut g = seat("tergrid-mono-black-disruption");
    perm(&mut g, P, "Bloodgift Demon");
    fill(&mut g, P, 1);
    let all = |g: &Game| [P, Q, R].iter().map(|&q| left(g, q)).sum::<usize>();
    let before = all(&g);
    turn::step_start(&mut g, P).unwrap();
    if before - all(&g) != 2 {
        skipped.push("Bloodgift Demon: nobody drew".to_string());
    }
    let mut g = seat("korvold-jund-sacrifice");
    perm(&mut g, P, "Korvold, Fae-Cursed King");
    let t = token(&mut g, P, 1);
    fill(&mut g, P, 8);
    zones::die(&mut g, t, "sac").unwrap();
    if left(&g, P) != 7 {
        skipped.push("Korvold: no card for a sacrifice".into());
    }
    let mut g = seat("lord-windgrace-jund-lands");
    perm(&mut g, P, "The Gitrog Monster");
    let c = hand(&mut g, P, &["Wastes"]);
    fill(&mut g, P, 6);
    zones::discard_cards(&mut g, P, &c).unwrap();
    if left(&g, P) != 5 {
        skipped.push(format!("The Gitrog Monster: {} of 6 left after a land is discarded", left(&g, P)));
    }
    assert!(skipped.is_empty(), "{skipped:#?}");
}

/// JD's rule at the margin: with the draw step skipped or an empty library no loss, the last card may be taken
#[test]
fn the_last_card_is_kept_only_for_a_draw_that_has_to_be_made() {
    for (with, free) in [
        (None, false),
        (Some("Necropotence"), true),
        (Some("Laboratory Maniac"), true),
        (Some("Jace, Wielder of Mysteries"), true),
        (Some("Platinum Angel"), true),
        (Some("Phyrexian Arena"), false),
    ] {
        let mut g = seat("cloud");
        if let Some(n) = with {
            perm(&mut g, P, n);
        }
        fill(&mut g, P, 1);
        assert_eq!(guards::may_draw(&g, P, 1), free, "{with:?}");
        assert_eq!(guards::may_draw_keeping(&g, P, 1, 9), free, "{with:?}, with a margin");
    }
    // Necropotence does not turn off an upkeep draw
    let mut g = seat("cloud");
    perm(&mut g, P, "Necropotence");
    perm(&mut g, P, "Phyrexian Arena");
    fill(&mut g, P, 1);
    assert!(!guards::may_draw(&g, P, 1));
}

// ------------------------------------------------------------------ X removal
/// what card c costs P aimed at m by the rules: the {X} is part of the mana cost, then the increases, the reductions
/// and Trinisphere (CR 601.2f)
fn right_price(g: &Game, c: CardId, m: PermId) -> usize {
    let mv = g.perm(m).cd.map_or(0, |t| g.db.get(t).cmc);
    let d = g.db.get(c);
    let (gn, pips) = mana::cost_of_with(g, P, c, (d.generic + mv) as i32, &d.pips.clone());
    gn as usize + pips.len()
}

/// (what P pays for `spell` at `at`, the right price, was it cast), with `n` Plains (a person: `n` white mana) and
/// `mine` on P's battlefield
fn x_price(spell: &str, mine: &str, at: &'static str, n: usize, by_hand: bool) -> (usize, usize, bool) {
    let mut g = seat("dack-fayden-white-stax");
    if !mine.is_empty() {
        perm(&mut g, P, mine);
    }
    let m = perm(&mut g, Q, at);
    let c = hand(&mut g, P, &[spell])[0];
    let right = right_price(&g, c, m);
    if by_hand {
        // the least mana it is cast for
        for k in 0..=n {
            let mut h = g.clone();
            person(&mut h, at);
            h.player_mut(P).mana.add(Kind::W, k as u32);
            sim_core::human::human::cast(&mut h, P, c, "hand").unwrap();
            if !h.perm(m).on_bf {
                return (k, right, true);
            }
        }
        return (n + 1, right, false);
    }
    lands(&mut g, P, "Plains", n, false);
    brain::cast_removal(&mut g, P, c, &[m], 0, None).unwrap();
    (n - untapped(&g), right, !g.perm(m).on_bf)
}

#[test]
fn an_x_removal_spell_pays_its_x_and_a_tax() {
    for mine in ["", "Thalia, Guardian of Thraben", "Sphere of Resistance"] {
        for at in ["Sol Ring", "Serra Angel"] {
            for by_hand in [false, true] {
                let (paid, right, gone) = x_price("March of Otherworldly Light", mine, at, 12, by_hand);
                assert!(gone && paid == right, "{mine} at {at}, by hand {by_hand}: paid {paid}, costs {right}");
            }
        }
    }
}

#[test]
#[ignore = "advv5: X removal is overpaid under Trinisphere or a cost reducer (X is added after them), open"]
fn an_x_removal_spell_is_not_overpaid() {
    let mut wrong = vec![];
    for mine in ["Trinisphere", "Pearl Medallion"] {
        for at in ["Sol Ring", "Serra Angel"] {
            for by_hand in [false, true] {
                let (paid, right, _) = x_price("March of Otherworldly Light", mine, at, 12, by_hand);
                if paid != right {
                    wrong.push(format!("{mine}, {at}, by hand {by_hand}: paid {paid}, costs {right}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "advv5: X removal that the lands do pay for is offered and then not cast (Trinisphere, a reducer), open"]
fn an_x_removal_spell_offered_can_be_cast() {
    let mut refused = vec![];
    for (mine, at, n) in [("Trinisphere", "Sol Ring", 3), ("Pearl Medallion", "Sol Ring", 1)] {
        for by_hand in [false, true] {
            let mut g = seat("dack-fayden-white-stax");
            lands(&mut g, P, "Plains", n, false);
            perm(&mut g, P, mine);
            let m = perm(&mut g, Q, at);
            let c = card(&g, "March of Otherworldly Light");
            let t = &g.db.get(c).tags;
            let rem = t.str(Tag::Rem).unwrap();
            let offered = removal::legal_targets(&g, P, rem, t.str(Tag::Tgt).unwrap(), false, Some(c));
            assert!(offered.contains(&m), "{mine}: the target is offered");
            let (_, _, gone) = x_price("March of Otherworldly Light", mine, at, n, by_hand);
            if !gone {
                refused.push(format!("{mine}, {n} lands, by hand {by_hand}"));
            }
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

// ------------------------------------------------------------------ burn
#[test]
fn burn_takes_the_player_it_kills_before_a_planeswalker() {
    for spell in ["Lightning Bolt", "Lava Axe"] {
        let mut g = seat("krenko-mono-red-goblins");
        lands(&mut g, P, "Mountain", 6, false);
        g.player_mut(Q).life = 3;
        let j = perm(&mut g, Q, "Jace, the Mind Sculptor");
        g.perm_mut(j).loyalty = Some(3);
        hand(&mut g, P, &[spell]);
        let opts = brain::main_options(&mut g, P, false).unwrap();
        let best = opts.iter().max_by(|a, b| a.utility.total_cmp(&b.utility)).unwrap();
        assert!(best.label.contains("face"), "{spell}: {}", best.label);
        assert!(act::perform(&mut g, P, best.act.as_ref().unwrap()).unwrap());
        assert!(!g.player(Q).alive, "{spell}: {:?}", g.log);
    }
}

// ------------------------------------------------------------------ death punishers
/// P at `life` with Damnation beside Q's `beside` (as token copies when `copy`) and enough tokens of Q's to make eleven
/// creatures: P's life after its main-phase choice (0: it killed itself)
fn after_its_wipe(beside: &[&str], copy: bool, life: i32) -> i32 {
    let mut g = seat("noctis");
    lands(&mut g, P, "Swamp", 8, false);
    // (the tokens first: see `every_punisher_sees_the_deaths_it_shares`)
    for _ in beside.len()..11 {
        token(&mut g, Q, 3);
    }
    for n in beside {
        let m = perm(&mut g, Q, n);
        if copy {
            let c = g.perm(m).cd.unwrap();
            zones::enter_token_copy(&mut g, Q, c).unwrap();
            zones::bounce(&mut g, m).unwrap();
        }
    }
    g.player_mut(P).life = life;
    hand(&mut g, P, &["Damnation"]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    if let Some(o) = opts.iter().find(|o| o.act.is_some() && o.label.contains("Damnation")) {
        act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        life::check_state(&mut g).unwrap();
    }
    if g.player(P).alive { g.player(P).life } else { 0 }
}

const ZULAPORT: &str = "Zulaport Cutthroat";

#[test]
fn a_wipe_is_not_cast_into_a_copied_or_doubled_death_punisher() {
    // the wipe is cast, and costs a life for each death, where P can afford it
    assert_eq!(after_its_wipe(&[ZULAPORT], false, 60), 49);
    assert_eq!(after_its_wipe(&[ZULAPORT], true, 60), 49);
    assert!(after_its_wipe(&[ZULAPORT, "Teysa Karlov"], false, 60) < 49, "doubled");
    for life in 1..=30 {
        assert!(after_its_wipe(&[ZULAPORT], false, life) > 0, "at {life}");
        assert!(after_its_wipe(&[ZULAPORT], true, life) > 0, "a token copy, at {life}");
        assert!(after_its_wipe(&[ZULAPORT, "Teysa Karlov"], false, life) > 0, "with Teysa Karlov, at {life}");
    }
}

#[test]
#[ignore = "advv5: two trigger doublers take three times a punisher's bound, the trial is asked at twice it, open"]
fn a_wipe_is_not_cast_into_a_punisher_doubled_twice() {
    let beside = [ZULAPORT, "Teysa Karlov", "Drivnod, Carnage Dominus"];
    let dead: Vec<i32> = (1..=40).filter(|&life| after_its_wipe(&beside, false, life) == 0).collect();
    assert!(dead.is_empty(), "P's own Damnation killed it at {dead:?} life");
}

/// creatures destroyed at the same time see each other die (CR 603.10a), in whatever order they lie on the table
#[test]
#[ignore = "advv5: a punisher listed before the creatures that die with it misses their deaths (older), open"]
fn every_punisher_sees_the_deaths_it_shares() {
    let mut missed = vec![];
    for (who, takes) in [
        ("Zulaport Cutthroat", 6),
        ("Blood Artist", 6),
        ("Falkenrath Noble", 6),
        ("Cruel Celebrant", 5),
        ("Syr Konrad, the Grim", 5),
        ("Vindictive Vampire", 5),
    ] {
        for first in [true, false] {
            let mut g = table(&["mikaeus", "yshtola"]);
            g.active = Some(P);
            g.step = Step::Main1;
            if first {
                perm(&mut g, Q, who);
            }
            for _ in 0..5 {
                token(&mut g, Q, 1);
            }
            if !first {
                perm(&mut g, Q, who);
            }
            let before = g.player(P).life;
            let c = card(&g, "Damnation");
            cast::resolve(&mut g, P, c, &Ctx::default(), "hand").unwrap();
            life::check_state(&mut g).unwrap();
            let took = before - g.player(P).life;
            if took != takes {
                missed.push(format!("{who}, listed first {first}: took {took} of {takes}"));
            }
        }
    }
    assert!(missed.is_empty(), "{missed:#?}");
}

// ------------------------------------------------------------------ a kill through Phyrexian Unlife
#[test]
fn infect_is_still_a_claimed_kill_through_phyrexian_unlife() {
    // one blocker stops one attacker: the other Blightsteel's eleven poison is enough, a second Angel's damage is not
    for (attacker, kills) in [("Blightsteel Colossus", true), ("Serra Angel", false)] {
        let mut g = seat("arzakon");
        perm(&mut g, Q, "Phyrexian Unlife");
        token(&mut g, Q, 1);
        let atk = [perm(&mut g, P, attacker), perm(&mut g, P, attacker)];
        for a in atk {
            g.perm_mut(a).sick = false;
        }
        g.step = Step::Combat;
        assert_eq!(lethal::finishes_through(&g, P, Q, &atk, None), kills, "{attacker}");
    }
}

#[test]
#[ignore = "advv5: a kill by trample over a blocker (Blightsteel Colossus) is not claimed (older), open"]
fn a_trampling_infect_kill_over_a_blocker_is_claimed() {
    let mut g = seat("arzakon");
    let b = token(&mut g, Q, 1);
    let a = perm(&mut g, P, "Blightsteel Colossus");
    g.perm_mut(a).sick = false;
    g.step = Step::Combat;
    let mut h = g.clone();
    combat::resolve_blocks(&mut h, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut h).unwrap();
    assert!(!h.player(Q).alive, "blocked, it still kills");
    assert!(lethal::finishes_through(&g, P, Q, &[a], None), "and the kill is claimed");
}

// ------------------------------------------------------------------ returning a spell
fn on_stack(g: &Game, who: PlayerId, id: u32, name: &str) -> StackItem {
    StackItem {
        id,
        controller: who,
        card: Some(card(g, name)),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    }
}

#[test]
fn a_spell_that_cant_be_countered_can_be_returned_and_not_countered() {
    for (ctr, back) in [("Reprieve", true), ("Bilbo's Gambit", true), ("Counterspell", false)] {
        let mut g = seat("dack-fayden-white-stax");
        let it = on_stack(&g, Q, 77, "Supreme Verdict");
        g.stack.push(it);
        let r = card(&g, ctr);
        assert_eq!(sim_core::human::human::counter_cands(&g, P, r).len(), usize::from(back), "{ctr}");
    }
}

/// "target spell or nonland permanent an opponent controls"
#[test]
#[ignore = "advv5: a person may return their own spell with Sink into Stupor (an opponent's only), open"]
fn sink_into_stupor_takes_only_an_opponents_spell() {
    let mut g = seat("kinnan-bonder-mana-combo");
    for (who, id, name) in [(P, 77, "Grave Titan"), (Q, 78, "Counterspell")] {
        let it = on_stack(&g, who, id, name);
        g.stack.push(it);
    }
    let c = card(&g, "Sink into Stupor // Soporific Springs");
    let at: Vec<u32> = sim_core::human::human::counter_cands(&g, P, c).iter().map(|x| x.id).collect();
    assert_eq!(at, [78]);
}

// ------------------------------------------------------------------ life paid for a land
/// a fetch land costs 1 life to use: at 1 life the AI does not use it, and nobody acts at 0 life
#[test]
#[ignore = "advv5: at 1 life the AI cracks a fetch land and dies (older), open"]
fn the_ai_does_not_pay_its_last_life_for_a_land() {
    for key in ["arzakon", "sisay-legends-toolbox"] {
        let mut g = seat(key);
        g.player_mut(P).life = 1;
        lands(&mut g, P, "Swamp", 3, false);
        let i = card(&g, "Island");
        g.player_mut(P).library = vec![i; 30];
        hand(&mut g, P, &["Polluted Delta"]);
        turn::play_land(&mut g, P).unwrap();
        life::check_state(&mut g).unwrap();
        assert!(g.player(P).alive, "{key}: {:?}", g.log);
    }
}
