//! A ward on a permanent that was never targeted cannot counter damage aimed at a player.
use sim_core::control::Answer;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::{dsl, testkit::*};
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn check(human: bool) {
    let mut g = table(&["arzakon", "krenko-mono-red-goblins"]);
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
