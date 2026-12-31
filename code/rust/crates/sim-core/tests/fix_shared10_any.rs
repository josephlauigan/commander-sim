//! A ward on a permanent that was never targeted cannot counter damage aimed at a player.
use sim_core::control::Answer;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::{dsl, testkit::*};
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn check(human: bool) {
    let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins"]);
    g.player_mut(P).hand.clear();
    g.player_mut(Q).hand.clear();
    let src = perm(&mut g, P, "Niv-Mizzet, the Firemind");
    perm(&mut g, Q, "Kappa Cannoneer");
    if human {
        g.humans.add(
            P,
            Arc::new(ScriptHuman::from_fn(|r| {
                Answer::Pick(
                    r.choices
                        .iter()
                        .position(|s| s.contains("(player,") && !s.contains("(you)") && !s.contains("every"))
                        .unwrap_or(0),
                )
            })),
        );
    }
    let e = serde_json::from_value(serde_json::json!({"do":"damage","n":1,"to":{"sel":"any_target"}})).unwrap();
    dsl::execute(&mut g, P, &[e], Some(src), &mut Default::default(), None, 0).unwrap();
    assert_eq!(g.player(Q).life, 39);
}
#[test]
fn ai_face_damage_does_not_pay_an_untargeted_creatures_ward() {
    check(false);
}
#[test]
fn human_face_damage_does_not_pay_an_untargeted_creatures_ward() {
    check(true);
}

#[test]
fn modal_removal_honors_the_target_chosen_as_cast() {
    for human in [false, true] {
        let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins"]);
        if human {
            g.humans.add(
                P,
                Arc::new(ScriptHuman::from_fn(|r| {
                    assert_eq!(r.choices.len(), 1, "the target already fixes the mode");
                    Answer::Pick(0)
                })),
            );
        }
        let t = token(&mut g, Q, 4);
        let e = perm(&mut g, Q, "Yawgmoth's Bargain");
        let c = card(&g, "Destroy Evil");
        sim_core::engine::cast::resolve(
            &mut g,
            P,
            c,
            &sim_core::state::Ctx { target: Some(t), ..Default::default() },
            "hand",
        )
        .unwrap();
        assert!(!g.perm(t).on_bf, "the creature mode was chosen with this target");
        assert!(g.perm(e).on_bf, "the spell cannot switch modes to an unchosen target");
    }
}
#[test]
fn every_chosen_modes_ward_is_settled_before_any_mode_resolves() {
    for human in [false, true] {
        let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins"]);
        g.player_mut(P).hand.clear();
        perm(&mut g, Q, "Kappa Cannoneer");
        if human {
            g.humans.add(P, Arc::new(ScriptHuman::from_fn(|_| Answer::Pick(0))));
        }
        let e = serde_json::from_value(serde_json::json!({"do":"modal","choose":2,"modes":[
            [{"do":"draw","n":1}],
            [{"do":"tap","what":{"sel":"target","filter":{"type":"creature","controller":"opp"}}}]
        ]}))
        .unwrap();
        dsl::execute(&mut g, P, &[e], None, &mut Default::default(), None, 0).unwrap();
        assert!(g.player(P).hand.is_empty(), "an unpaid ward counters the draw mode too (human={human})");
    }
}
