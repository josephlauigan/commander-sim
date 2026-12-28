//! Independent adversarial review of 8726213bd..1d2f1c3b1. Open defects remain executable with --ignored.
use sim_core::ai::{guards, search};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{combat, life, turn, zones};
use sim_core::human::{human, legal};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
fn board() -> Game {
    let mut g = table(&["mikaeus", "cloud", "yshtola"]);
    g.round = 6;
    (g.active, g.step) = (Some(P), Step::Main1);
    g.log = Some(vec![]);
    let w = card(&g, "Wastes");
    for p in [P, Q, R] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).library = vec![w; 100];
    }
    g
}
#[derive(Default)]
struct Pick {
    words: Vec<&'static str>,
    seen: Mutex<Vec<(String, Vec<String>)>>,
}
impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        self.seen.lock().unwrap().push((r.prompt.clone(), labels.clone()));
        if labels.is_empty() {
            return Answer::No;
        }
        Answer::Pick(self.words.iter().find_map(|w| labels.iter().position(|s| s.contains(w))).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}
fn person(g: &mut Game, words: Vec<&'static str>) -> Arc<Pick> {
    let h = Arc::new(Pick { words, ..Default::default() });
    g.humans.add(P, h.clone());
    h
}
fn body(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    m
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn probe_with_trinisphere_paying_mana_costs_three_mana() {
    // Oracle: a spell that would cost less than three mana costs three mana.
    let mut g = board();
    perm(&mut g, Q, "Trinisphere");
    let c = card(&g, "Gitaxian Probe");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["{U}"]);
    g.player_mut(P).mana.add(Kind::C, 2);
    g.player_mut(P).mana.add(Kind::U, 1);
    assert_eq!(legal::base_cost(&g, P, c), (2, "U".into()));
    assert!(legal::check_cast(&mut g, P, c, "hand").is_none());
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).mana.total() + g.player(P).pool.total(), 0);
    assert_eq!(g.player(P).life, 40);
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn dismember_with_trinisphere_paying_life_still_costs_three_mana() {
    // Choosing life for both symbols leaves one mana before Trinisphere sets the minimum to three.
    let mut g = board();
    perm(&mut g, Q, "Trinisphere");
    body(&mut g, Q, 8, 8);
    let c = card(&g, "Dismember");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["4 life"]);
    g.player_mut(P).mana.add(Kind::C, 3);
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).life, 36);
    assert_eq!(
        g.player(P).mana.total() + g.player(P).pool.total(),
        0,
        "Trinisphere's minimum counts mana actually paid"
    );
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn defiler_with_trinisphere_discount_leaves_three_mana_due() {
    // Defiler is a reduction before Trinisphere, not a Phyrexian symbol in the fixed total.
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, Q, "Trinisphere");
    let c = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["2 life"]);
    g.player_mut(P).mana.add(Kind::C, 2);
    g.player_mut(P).mana.add(Kind::U, 1);
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).life, 38);
    assert_eq!(g.player(P).mana.total() + g.player(P).pool.total(), 0);
}
#[test]
fn cancel_phyrexian_payment_preserves_game_and_rng() {
    let mut g = board();
    body(&mut g, Q, 8, 8);
    let c = card(&g, "Dismember");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["cancel"]);
    g.player_mut(P).mana.add(Kind::C, 1);
    let before = g.clone();
    human::cast(&mut g, P, c, "hand").unwrap();
    assert_eq!(g.log, before.log);
    assert_eq!(g.player(P).hand, before.player(P).hand);
    assert_eq!(g.player(P).life, before.player(P).life);
    assert_eq!(g.player(P).mana.total(), before.player(P).mana.total());
    assert_eq!(format!("{:?}", g.rng), format!("{:?}", before.rng));
    assert!(g.stack.is_empty());
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn locked_life_total_forbids_defiler_discount_for_ai() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    g.player_mut(P).life_locked = true;
    let c = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::U, 1);
    assert!(!sim_core::impls::blue_cards::defiler_discount(&g, P, c));
}

#[test]
fn jaxis_blitz_and_its_copies_have_a_forced_draw_flag() {
    let g = board();
    let d = g.db.get(card(&g, "Jaxis, the Troublemaker"));
    assert!(d.takes_own, "Blitz grants a mandatory dies draw; copies draw when sacrificed at the end step");
}
#[test]
fn jaxis_copies_cannot_bypass_the_draw_reserve_shortcut() {
    use sim_core::state::{DataKey, Val};
    let mut g = board();
    let j = perm(&mut g, P, "Jaxis, the Troublemaker");
    g.perm_mut(j).data.set(DataKey::Blitz, Val::Bool(true));
    for _ in 0..20 {
        let m = body(&mut g, P, 1, 1);
        g.perm_mut(m).data.set(DataKey::JaxisCopy, Val::Bool(true));
    }
    let w = card(&g, "Wastes");
    g.player_mut(P).library = vec![w; 22];
    assert_eq!(guards::library_reserve(&g, P), 22, "twenty copies, Jaxis, next draw step");
    assert!(!guards::may_draw(&g, P, 1), "taking one more decks the player");
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn defiler_discount_is_off_when_defiler_loses_abilities() {
    let mut g = board();
    let m = perm(&mut g, P, "Defiler of Dreams");
    g.perm_mut(m).neutered = true;
    let c = card(&g, "Thassa's Oracle");
    assert!(!sim_core::impls::blue_cards::defiler_discount(&g, P, c));
    person(&mut g, vec![]);
    assert_eq!(legal::life_symbols(&g, P, c, "UU"), "");
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn a_neutered_breach_has_no_end_step_sacrifice_trigger() {
    let mut g = board();
    let m = perm(&mut g, P, "Underworld Breach");
    g.perm_mut(m).neutered = true;
    g.step = Step::End;
    turn::end_step(&mut g, P).unwrap();
    assert!(g.perm(m).on_bf);
}
#[test]
fn lost_deathtouch_does_not_kill_but_a_later_grant_does() {
    for granted in [false, true] {
        let mut g = board();
        let a = body(&mut g, P, 5, 5);
        let b = perm(&mut g, Q, "Vampire Nighthawk");
        let x = g.perm_mut(b);
        x.neutered = true;
        x.dt = false;
        x.lifelink = false;
        x.pow = 1;
        x.tgh = 3;
        if granted {
            g.perm_mut(b).eot_kw.push("deathtouch");
        }
        g.step = Step::Combat;
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        assert_eq!(g.perm(a).on_bf, !granted);
    }
}
#[test]
fn reserve_lookahead_changes_no_real_game_state() {
    let mut g = board();
    perm(&mut g, P, "Phyrexian Arena");
    perm(&mut g, Q, "Tombstone Stairwell");
    perm(&mut g, P, "Liliana, Dreadhorde General");
    let c = card(&g, "Vampire Nighthawk");
    g.player_mut(P).gy = vec![c; 4];
    lands(&mut g, Q, "Swamp", 10, false);
    let before = search::copy_of(&g);
    let logs = g.log.clone();
    let rng = g.rng.clone();
    guards::library_reserve(&g, P);
    guards::library_reserve(&g, P);
    assert_eq!(g.players, before.players);
    assert_eq!(g.perms, before.perms);
    assert_eq!((g.active, g.step, g.round, g.work), (before.active, before.step, before.round, before.work));
    assert_eq!(g.log, logs);
    assert_eq!(g.rng, rng);
}

#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn abilityless_chromatic_star_has_no_self_dies_trigger() {
    let mut g = board();
    let m = perm(&mut g, P, "Chromatic Star");
    g.perm_mut(m).neutered = true;
    let before = g.player(P).library.len();
    zones::die(&mut g, m, "sac").unwrap();
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P).library.len(), before);
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn cancelling_after_choosing_x_preserves_previous_mana_spent() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Torment of Hailfire");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::C, 3);
    g.mana_spent = 7;
    g.mana_colored = true;
    person(&mut g, vec!["X = 2", "cancel"]);
    human::cast(&mut g, P, c, "hand").unwrap();
    assert_eq!((g.mana_spent, g.mana_colored), (7, true));
    assert!(g.player(P).hand.contains(&c));
}

#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn mixed_defiler_krrik_symbols_offer_each_independent_payment() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::U, 1);
    let h = person(&mut g, vec!["2 life"]);
    let (gn, pips) = legal::base_cost(&g, P, c);
    let ways = legal::payment_ways(&g, P, c, gn, &pips, 0);
    assert!(ways.contains(&(2, "U".into())), "pay U and 2 life for B; got {ways:?}");
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none(), "{:?}", h.seen.lock().unwrap());
    assert_eq!(g.player(P).life, 38);
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn defiler_pay_life_options_use_the_same_floor_as_trinisphere() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, Q, "Trinisphere");
    let c = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec![]);
    g.player_mut(P).mana.add(Kind::C, 1);
    g.player_mut(P).mana.add(Kind::U, 1);
    let (gn, pips) = legal::base_cost(&g, P, c);
    assert!(
        legal::payment_ways(&g, P, c, gn, &pips, 0).is_empty(),
        "two mana cannot pay Trinisphere even with Defiler"
    );
}
