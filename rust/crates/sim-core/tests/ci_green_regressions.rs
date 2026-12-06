//! Engine defects exposed by the December 5 owned-deck changes.
mod play_common;
use play_common::*;
use sim_core::human::{alt, human};
use std::sync::Arc;

fn person(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains("cycling")).unwrap_or(0))
    }));
    g.humans.add(P0, h.clone());
    h
}

fn cycle_unearth(via_hook: bool) {
    let mut g = table(&["emet_selch", "seph"]);
    g.active = Some(P0);
    perm(&mut g, P0, "Rings of Brighthearth");
    let c = hand(&mut g, P0, &["Unearth"])[0];
    g.player_mut(P0).gy.clear();
    pool(&mut g, P0, &[('C', 4)]);
    let h = person(&mut g);
    let before = g.player(P0).library.len();
    if via_hook {
        let ways = alt::hand_alts(&mut g, P0, c).unwrap();
        assert_eq!(ways.len(), 1);
        assert_eq!(alt::run(&mut g, P0, c, &ways[0].1).unwrap(), None);
    } else {
        assert_eq!(human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap(), None);
    }
    assert!(h.asked().iter().any(|r| r.prompt.starts_with("Rings of Brighthearth: pay {2} to copy")));
    assert_eq!(g.player(P0).library.len(), before - 2, "the original and copy each draw one card");
    assert_eq!(g.player(P0).pool.total(), 0, "cycling and copying each cost two, paid once");
    assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1, "discarded once as a cost");
    assert!(g.trig_copies.is_empty());
}

#[test]
fn cycling_from_the_persons_hand_menu_offers_and_resolves_the_rings_copy() {
    cycle_unearth(false);
}

#[test]
fn cycling_from_the_option_hook_offers_and_resolves_the_rings_copy() {
    cycle_unearth(true);
}

