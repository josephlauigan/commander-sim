//! fix-choices12: one Scion or Spawn is tapped for convoke or sacrificed for mana for a spell, never both.

use sim_core::engine::mana::{self, Shape, Source};
use sim_core::engine::reserve::{self, Later};
use sim_core::engine::zones;
use sim_core::human::mana::could_pay_card;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PlayerId};
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);

/// three Forests, one Scion and Chord of Calling ({X}{G}{G}{G}, convoke) in hand: four mana or helpers in all
fn board() -> (Game, CardId) {
    let mut g = table_with(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"], 1, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    let spec = zones::Tokens { sick: false, types: vec!["eldrazi", "scion"], ..zones::Tokens::new(1, 1) };
    zones::make_tokens(&mut g, P, spec).unwrap();
    lands(&mut g, P, "Forest", 3, false);
    let c = hand(&mut g, P, &["Chord of Calling"])[0];
    (g, c)
}

/// no payment the planner finds uses both the Scion's mana and its convoke
fn planner_takes_one_of_them(g: &Game, c: CardId) {
    let units = mana::mana_units(g, P, true);
    let scion = units.iter().position(|w| matches!(w.src, Source::Scion(_))).expect("the Scion's mana");
    let Source::Scion(m) = units[scion].src else { unreachable!() };
    let helper = units
        .iter()
        .position(|w| w.shape == Shape::Convoke && w.src == Source::Perm(m))
        .expect("the Scion as a convoke helper");
    let one = mana::cost_of_x(g, P, c, 1);
    let (used, _) = mana::plan_pay(g, &units, one.generic(), one.pips()).expect("X = 1 is payable");
    assert!(used[scion] == 0 || used[helper] == 0, "{used:?}");
    let two = mana::cost_of_x(g, P, c, 2);
    assert!(mana::plan_pay(g, &units, two.generic(), two.pips()).is_none(), "X = 2 takes the Scion twice");
}

#[test]
fn the_ai_does_not_convoke_and_sacrifice_one_scion() {
    let (mut g, c) = board();
    planner_takes_one_of_them(&g, c);
    let cost = |g: &Game, x| mana::cost_of_x(g, P, c, x);
    assert!(mana::can_pay_spell(&g, P, c, &cost(&g, 1), true));
    assert!(!mana::can_pay_spell(&g, P, c, &cost(&g, 2), true));
    let two = cost(&g, 2);
    assert!(!mana::pay_spell(&mut g, P, c, &two, true).unwrap().ok());
    assert!(g.player(P).lands.iter().all(|&l| !g.perm(l).tapped), "nothing is paid");
    // the same in a plan of several costs: what convokes the first is not there to make mana for the second
    let chord = |x| {
        let cost = cost(&g, x);
        Later::Cost { card: Some(c), generic: cost.generic(), pips: cost.pips().to_string(), convoke: true }
    };
    assert!(reserve::payable(&g, P, &[chord(0), Later::ability(1, "")]));
    assert!(!reserve::payable(&g, P, &[chord(1), Later::ability(1, "")]));
    let plan = [chord(0), Later::ability(1, "")];
    for k in 0..plan.len() {
        assert!(reserve::pay_part(&mut g, P, &plan[k], &plan[k + 1..]).unwrap().ok(), "part {k}");
    }
}

#[test]
fn a_person_is_not_offered_one_scion_twice() {
    let (mut g, c) = board();
    g.humans.add(P, Arc::new(ScriptHuman::new(vec![])));
    planner_takes_one_of_them(&g, c);
    let could = |x| {
        let cost = mana::cost_of_x(&g, P, c, x);
        could_pay_card(&g, P, c, cost.generic(), cost.pips())
    };
    assert!(could(1), "three Forests and the Scion");
    assert!(!could(2), "one Scion is not two of them");
}
