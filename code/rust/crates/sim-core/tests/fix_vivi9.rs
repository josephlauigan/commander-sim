//! Regression tests for the ninth repair round.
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
fn ai_and_person_life_symbols_obey_the_mana_floor() {
    for human_seat in [false, true] {
        for name in ["Dismember", "Gitaxian Probe", "Thassa's Oracle"] {
            let mut g = board();
            perm(&mut g, Q, "Trinisphere");
            body(&mut g, Q, 8, 8);
            if name == "Thassa's Oracle" {
                perm(&mut g, P, "Defiler of Dreams");
            }
            let c = card(&g, name);
            g.player_mut(P).hand.push(c);
            g.player_mut(P).mana.add(Kind::C, 3);
            let expected = if name == "Dismember" { 4 } else { 2 };
            if name == "Thassa's Oracle" {
                g.player_mut(P).mana.add(Kind::U, 1);
            }
            if human_seat {
                person(&mut g, vec![if expected == 4 { "4 life" } else { "2 life" }]);
                assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
            } else {
                assert!(sim_core::ai::brain::pay_x(&mut g, P, c, 0, 1, false).unwrap(), "{name}");
            }
            assert_eq!(g.player(P).life, 40 - expected, "{name}, person={human_seat}");
            assert_eq!(
                g.player(P).mana.total() + g.player(P).pool.total(),
                if name == "Thassa's Oracle" { 1 } else { 0 },
                "{name}, person={human_seat}"
            );
        }
    }
}

#[test]
fn mixed_symbols_have_every_distinct_payment_and_accurate_labels() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::U, 1);
    g.player_mut(P).mana.add(Kind::B, 1);
    let h = person(&mut g, vec!["{U} and 2 life"]);
    let (gn, pips) = legal::base_cost(&g, P, c);
    let ways = legal::payment_ways(&g, P, c, gn, &pips, 0);
    for way in [(0, "UB"), (2, "U"), (2, "B"), (4, "")] {
        assert!(ways.iter().any(|w| w.0 == way.0 && w.1 == way.1), "{ways:?} lacks {way:?}");
    }
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).life, 38, "{:?}", h.seen.lock().unwrap());
    assert_eq!(g.player(P).pool.total() + g.player(P).mana.total(), 1);
}

#[test]
fn all_symbol_life_and_other_life_are_checked_together() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    person(&mut g, vec![]);
    g.player_mut(P).life = 4;
    let (gn, pips) = legal::base_cost(&g, P, c);
    assert!(legal::payment_ways(&g, P, c, gn, &pips, 1).is_empty());
    assert_eq!(legal::payment_ways(&g, P, c, gn, &pips, 0), vec![(4, String::new())]);
    g.player_mut(P).life_locked = true;
    assert!(legal::payment_ways(&g, P, c, gn, &pips, 0).is_empty());
}
