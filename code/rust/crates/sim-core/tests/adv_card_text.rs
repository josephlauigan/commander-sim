//! Controls for witnesses of `card_text_challenge.rs` and `card_text_owned.rs` that could fail by their setup, by a
//! reviewer who wrote neither. (The review's other tests are now in those files.)
use sim_core::control::Answer;
use sim_core::engine::{mana, turn, zones};
use sim_core::human::{mana as human_mana, script::ScriptHuman};
use sim_core::ids::PlayerId;
use sim_core::settings::Profile;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    for p in [P, Q] {
        let c = card(&g, "Island");
        g.player_mut(p).library = vec![c; 30];
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P);
    g
}

/// a person who passes priority, says yes and picks the first choice holding `want` (else the first)
fn person(g: &mut Game, want: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(P, h.clone());
    h
}

// ================================================================== controls for witnesses that could fail by their setup
/// `any_colour_outside_the_identity_*`: the same six sources do make blue in a deck that is blue
#[test]
fn the_any_colour_sources_work_inside_the_identity() {
    for name in ["Birds of Paradise", "Mox Diamond", "Mox Opal", "Paradise Druid", "Vivid Meadow", "Treasure"] {
        for human in [false, true] {
            let mut g = game();
            if human {
                person(&mut g, "");
            }
            hand(&mut g, P, &["Mountain"]);
            match name {
                "Vivid Meadow" => drop(lands(&mut g, P, name, 1, false)),
                "Treasure" => zones::add_treasure(&mut g, P, 1).unwrap(),
                _ => drop(perm(&mut g, P, name)),
            }
            if name == "Mox Opal" {
                for _ in 0..2 {
                    let m = perm(&mut g, P, "Endless Atlas");
                    g.perm_mut(m).tapped = true;
                }
            }
            let blue = if human {
                human_mana::sources(&g, P).iter().any(|s| s.colours.contains('U'))
            } else {
                mana::can_pay(&g, P, 0, "U", false)
            };
            assert!(blue, "{name}, person: {human}");
        }
    }
}

/// `karn_counts_as_the_trigger_resolves`: with no response he makes one for each of the two artifacts, no more
#[test]
fn karn_with_no_response_makes_two() {
    let mut g = game();
    perm(&mut g, Q, "Karn, Legacy Reforged");
    zones::make_tokens(&mut g, Q, zones::Tokens { types: vec!["artifact"], ..zones::Tokens::new(1, 1) }).unwrap();
    g.active = Some(Q);
    turn::upkeep(&mut g, Q).unwrap();
    let c = card(&g, "Mind Stone");
    assert!(mana::can_pay_spell(&g, Q, c, 2, "", false) && !mana::can_pay_spell(&g, Q, c, 3, "", false));
}
