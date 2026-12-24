//! Adversarial tests of `card_text_challenge.rs` and `card_text_owned.rs`, by a reviewer who wrote neither: witnesses that
//! fail for another reason than the fault they name, names that promise more than the test looks at, and controls.
//! An open fault is ignored with its reason and fails when it is run.
use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{mana, stack, turn, values, zones};
use sim_core::human::{human, mana as human_mana, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::{Arc, OnceLock};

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

fn oracle(name: &str) -> &'static str {
    static CACHE: OnceLock<serde_json::Value> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    });
    cache[name.to_lowercase()]["oracle_text"].as_str().unwrap()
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

fn in_gy(g: &Game, name: &str) -> bool {
    g.player(P).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

// ================================================================== mystic_remora_is_sacrificed
/// The witness puts Korvold onto the battlefield after Mystic Remora: Korvold's own enters trigger ("sacrifice another
/// permanent") takes the Remora, so no cumulative upkeep is ever run and the witness fails with any engine.
#[test]
fn the_remora_witness_loses_its_remora_before_the_upkeep() {
    assert!(
        oracle("Korvold, Fae-Cursed King").contains("Whenever Korvold enters or attacks, sacrifice another permanent")
    );
    let mut g = game();
    perm(&mut g, P, "Mystic Remora");
    perm(&mut g, P, "Korvold, Fae-Cursed King");
    assert!(in_gy(&g, "Mystic Remora"), "gone before `turn::upkeep`");
}

/// the same fault (F14), seen: Korvold is there first
fn remora(human: bool) {
    let mut g = game();
    let k = perm(&mut g, P, "Korvold, Fae-Cursed King");
    if human {
        person(&mut g, "");
    }
    perm(&mut g, P, "Mystic Remora");
    let (n, h) = (g.perm(k).plus, g.player(P).hand.len());
    turn::upkeep(&mut g, P).unwrap(); // no mana: the upkeep is not paid
    stack::settle_stack(&mut g).unwrap();
    assert!(in_gy(&g, "Mystic Remora"), "control: it left in this upkeep");
    assert_eq!((g.perm(k).plus, g.player(P).hand.len()), (n + 1, h + 1), "Korvold sees the sacrifice");
}

#[test]
#[ignore = "advt: Mystic Remora leaves without being sacrificed (AI), and its witness can't see it, open"]
fn remora_is_sacrificed_in_the_upkeep_ai() {
    remora(false);
}

#[test]
#[ignore = "advt: Mystic Remora leaves without being sacrificed (a person), no witness, open"]
fn remora_is_sacrificed_in_the_upkeep_person() {
    remora(true);
}

// ================================================================== karn_counts_an_incubator_token
/// The witness first asserts `total_mana == 0` ("artifact mana does not pay for everything"). `total_mana` counts Karn's
/// mana, which pays for abilities, so that line fails with Karn alone and the Incubator is never looked at.
#[test]
fn the_karn_witness_stops_at_a_line_that_is_wrong_without_an_incubator() {
    let mut g = game();
    perm(&mut g, P, "Karn, Legacy Reforged");
    turn::upkeep(&mut g, P).unwrap();
    assert_eq!(mana::total_mana(&g, P, false), 1, "one artifact, Karn: not 0");
    let (artifact, other) = (card(&g, "Mind Stone"), card(&g, "Ponder"));
    assert!(mana::can_pay_spell(&g, P, artifact, 1, "", false) && !mana::can_pay_spell(&g, P, other, 1, "", false));
}

/// the same fault (F10), reached
#[test]
#[ignore = "advt: Karn misses an Incubator token, and his witness can't see it, open"]
fn karn_and_an_incubator_make_two() {
    let mut g = game();
    g.player_mut(P).incubator = 2; // one token with two counters
    perm(&mut g, P, "Karn, Legacy Reforged");
    turn::upkeep(&mut g, P).unwrap();
    let c = card(&g, "Mind Stone");
    assert!(mana::can_pay_spell(&g, P, c, 1, "", false) && !mana::can_pay_spell(&g, P, c, 3, "", false), "control");
    assert!(mana::can_pay_spell(&g, P, c, 2, "", false), "Karn and the Incubator: {{C}}{{C}}");
}

// ================================================================== a_person_may_use_every_planeswalker
/// The witness passes as soon as one ability is offered; each printed one must be.
#[test]
#[ignore = "advt: three walkers offer a person none of their printed abilities, their witness accepts one, open"]
fn a_person_is_offered_every_printed_loyalty_ability() {
    let mut bad = vec![];
    for name in ["Elspeth Tirel", "Elspeth, Storm Slayer", "Sarkhan, Dragonsoul"] {
        let printed = oracle(name)
            .lines()
            .filter(|l| l.split(':').next().unwrap().trim_start_matches(['+', '−']).parse::<u32>().is_ok());
        let printed = printed.count();
        assert_eq!(printed, 3, "{name}");
        let mut g = game();
        person(&mut g, "");
        perm(&mut g, Q, "Wurmcoil Engine"); // a target for each ability that needs one
        token(&mut g, P, 1);
        let m = perm(&mut g, P, name);
        g.perm_mut(m).loyalty = Some(20);
        let offered = human::abilities_of(&mut g, P, m).unwrap().len();
        if offered != printed {
            bad.push((name, offered));
        }
    }
    assert!(bad.is_empty(), "offered instead of 3: {bad:?}");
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

// ================================================================== passing tests whose names promise more
/// `swords_gains_life_for_the_controller_of_a_token_or_own_creature` uses no token and no opponent
#[test]
fn swords_gives_a_tokens_controller_its_power() {
    assert!(oracle("Swords to Plowshares").contains("Its controller gains life equal to its power"));
    for owner in [P, Q] {
        let mut g = game();
        let t: PermId = token(&mut g, owner, 3);
        g.perm_mut(t).plus = 2;
        assert_eq!(values::epow(&g, t), 5);
        let before = [P, Q].map(|p| g.player(p).life);
        lands(&mut g, P, "Plains", 1, false);
        let c = hand(&mut g, P, &["Swords to Plowshares"])[0];
        assert!(brain::cast_removal(&mut g, P, c, &[t], 0, None).unwrap());
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(t).on_bf);
        let gained = [P, Q].map(|p| if p == owner { 5 } else { 0 });
        assert_eq!([P, Q].map(|p| g.player(p).life), [before[0] + gained[0], before[1] + gained[1]]);
    }
}

/// `guardian_project_reads_tokens_and_graveyard` puts no card in a graveyard
#[test]
fn guardian_project_reads_your_graveyard_and_not_an_opponents() {
    assert!(oracle("Guardian Project").contains("a creature card in your graveyard"));
    for (gy, draws) in [(Some(P), 0), (Some(Q), 1), (None, 1)] {
        let mut g = game();
        perm(&mut g, P, "Guardian Project");
        let c = card(&g, "Llanowar Elves");
        if let Some(p) = gy {
            g.player_mut(p).gy.push(c);
        }
        perm(&mut g, Q, "Llanowar Elves");
        let n = g.player(P).hand.len();
        perm(&mut g, P, "Llanowar Elves");
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.player(P).hand.len(), n + draws, "graveyard of {gy:?}");
    }
}

/// `enters_scry_surveil_and_life_lands` plays only the life land
#[test]
fn a_played_scry_or_surveil_land_asks_its_person() {
    for (name, word) in [("Temple of Silence", "scry"), ("Zhalfirin Void", "scry"), ("Undercity Sewers", "surveil")] {
        assert!(oracle(name).to_lowercase().contains(word), "{name}");
        let mut g = game();
        let h = person(&mut g, "");
        let c = hand(&mut g, P, &[name])[0];
        turn::play_land_card(&mut g, P, c, "hand").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(h.asked().iter().any(|r| r.prompt.to_lowercase().contains(word)), "{name}: {:?}", h.asked());
    }
}
