//! Fixes for the review of 764a820e7..dfecd67e0 (the items adv_fix_shared10c.rs does not already cover).

use sim_core::ai::brain::{self, Situation};
use sim_core::control::{Answer, Request};
use sim_core::engine::{combat, removal, stack, ward, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{bulk_blue, galadriel, partials, rules};
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Step, Val};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);

fn four() -> Game {
    let mut g = table(&[
        "arzakon",
        "kraum-tymna-blue-breach-midrange",
        "krenko-mono-red-goblins",
        "edgar-markov-mardu-vampires",
    ]);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

/// seat p as a person who answers each prompt with the first choice containing what `want` returns for it ("yes" when it
/// returns None)
fn person(g: &mut Game, p: PlayerId, want: impl Fn(&Request) -> Option<String> + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        let w = want(r).unwrap_or_else(|| "yes".into());
        Answer::Pick(r.choices.iter().position(|s| s.contains(&w)).unwrap_or(0))
    }));
    g.humans.add(p, h.clone());
    h
}

fn prompts(h: &ScriptHuman) -> Vec<String> {
    h.asked().into_iter().map(|r| r.prompt).collect()
}

fn enters(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    stack::settle_stack(g).unwrap();
    m
}

fn mutate(g: &mut Game, m: PermId) {
    rules::transform_away(g, m, intern("mutate")).unwrap();
}

// ------------------------------------------------------------------ item 4: a Class level gives no new timestamp
/// CR 613.7a: the level's ability is granted by the Class's own static ability, so a creature that lost all abilities
/// after the Class entered does not get the ward the Class reaches later.
#[test]
fn a_class_level_gives_no_new_timestamp() {
    let mut g = four();
    let talent = enters(&mut g, Q, "Innkeeper's Talent");
    let m = token(&mut g, Q, 2);
    mutate(&mut g, m);
    g.perm_mut(m).plus = 1; // a counter put on it after the mutation
    g.active = Some(Q);
    lands(&mut g, Q, "Forest", 3, false);
    let c = g.perm(talent).cd.unwrap();
    let options = g.registry.get(c).and_then(|i| i.options).unwrap();
    let up = options(&mut g, talent, Q, Some(false)).unwrap().into_iter().next().expect("level 2 is offered");
    assert!(sim_core::ai::act::perform(&mut g, Q, up.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.perm(talent).data.get(DataKey::Level), Some(&Val::Int(2)));
    assert!(!ward::has_ward(&g, m));
    let later = token(&mut g, Q, 2);
    g.perm_mut(later).plus = 1;
    assert!(ward::has_ward(&g, later), "control: the level grants ward");
}
