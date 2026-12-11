//! Oracle checks for the 15 Full-auto cards in the 2026-12-11 reshuffle.
//! Source-blocked Oracle regressions are explicitly ignored, never counted as verified.
//! Run `cargo test --release -p sim-core --test cards_fullauto_verify -- --ignored`
//! to reproduce them. Ignoring a regression does not waive the defect.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::dsl;
use sim_core::engine::{pool::Kind, stack, ward, zones};
use sim_core::state::Ctx;
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["thraximundar", "mikaeus", "ulamog"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn fund(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('U', 20), ('B', 20), ('C', 20)]);
    for kind in [Kind::U, Kind::B, Kind::C] {
        g.player_mut(p).mana.add(kind, 20);
    }
}

fn ai_cast(g: &mut Game, p: PlayerId, name: &str) {
    let c = hand(g, p, &[name])[0];
    assert!(brain::do_cast(g, p, c, None).unwrap(), "AI casts {name}");
    stack::settle_stack(g).unwrap();
}

fn person(g: &mut Game, p: PlayerId, choose: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(choose));
    g.humans.add(p, h.clone());
    h
}

fn first(r: &Request) -> Answer {
    if r.kind == "priority" || r.kind == "respond" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
}

fn human_cast(g: &mut Game, p: PlayerId, name: &str, zone: &str) {
    let c = if zone == "gy" { card(g, name) } else { hand(g, p, &[name])[0] };
    assert_eq!(sim_core::human::human::cast(g, p, c, zone).unwrap(), None, "person casts {name}");
    stack::settle_stack(g).unwrap();
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

fn gy(g: &mut Game, p: PlayerId, name: &str) -> sim_core::ids::CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

#[test]
fn baleful_strix_flying_deathtouch_and_exactly_one_etb_draw() {
    let mut g = game();
    fund(&mut g, P0);
    ai_cast(&mut g, P0, "Baleful Strix");
    let m = perms_named(&g, P0, "Baleful Strix")[0];
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (1, 1));
    assert!(sim_core::engine::values::is_artifact_perm(&g, m) && g.is_creature(m), "artifact creature");
    assert!(g.db.get(g.perm(m).cd.unwrap()).has_subtype("bird"), "Bird");
    assert!(dsl::has_kw(&g, m, "flying") && dsl::has_kw(&g, m, "deathtouch"));
    assert_eq!(g.player(P0).hand.len(), 1, "one draw, with the cast card gone");
    zones::bounce(&mut g, m).unwrap();
    let n = g.player(P0).hand.len();
    let c = card(&g, "Baleful Strix");
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(g.player(P0).hand.len(), n, "another entry draws exactly once");
}

fn death_edict(name: &str) {
    let mut g = game();
    fund(&mut g, P0);
    ai_cast(&mut g, P0, name);
    let mine = token(&mut g, P0, 1);
    let a = token(&mut g, P1, 1);
    let b = token(&mut g, P2, 1);
    zones::die(&mut g, mine, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "each opponent sacrifices once");
    // Negative check that can fail: another player's creature dying must not make anyone sacrifice.
    let mine = token(&mut g, P0, 1);
    let theirs = token(&mut g, P1, 1);
    let bystander = token(&mut g, P2, 1);
    zones::die(&mut g, theirs, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(mine).on_bf, "opponent's death does not trigger your edict");
    assert!(g.perm(bystander).on_bf, "a third player's creature is not sacrificed by an opponent's death");

    let mut g = game();
    perm(&mut g, P0, name);
    let mine = token(&mut g, P0, 1);
    let keep = token(&mut g, P1, 1);
    let chosen = perm(&mut g, P1, "Ulamog's Dreadsire");
    let h = person(&mut g, P1, |r| {
        if r.prompt.contains("sacrifice which") {
            Answer::Pick(r.choices.iter().position(|s| s.contains("Ulamog's Dreadsire")).unwrap())
        } else {
            first(r)
        }
    });
    zones::die(&mut g, mine, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(chosen).on_bf && g.perm(keep).on_bf, "person chooses the sacrifice, even the expensive one");
    assert!(h.asked().iter().any(|r| r.prompt.contains("sacrifice which")));
}

#[test]
#[ignore = "source defect: misses other creatures dying simultaneously after Butcher leaves"]
fn butcher_of_malakir_flying_and_self_or_another_death() {
    death_edict("Butcher of Malakir");
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    assert!(dsl::has_kw(&g, butcher, "flying"));
    let a = token(&mut g, P1, 1);
    let b = token(&mut g, P2, 1);
    zones::die(&mut g, butcher, "sac").unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "Butcher's own death triggers");
    // Dies triggers use the battlefield immediately before simultaneous deaths.
    let mut g = game();
    perm(&mut g, P0, "Butcher of Malakir");
    token(&mut g, P0, 1);
    for _ in 0..3 {
        perm(&mut g, P1, "Darksteel Colossus");
    }
    sim_core::engine::removal::apply_wipe(&mut g, P2, "destroy", None, &Ctx::default()).unwrap();
    assert_eq!(creatures(&g, P1), 1, "Butcher sees itself AND the other creature die simultaneously");
}

fn targeted_edict(name: &str, flashback: bool) {
    let mut g = game();
    fund(&mut g, P0);
    let mine = token(&mut g, P0, 1);
    token(&mut g, P1, 1);
    token(&mut g, P2, 1);
    ai_cast(&mut g, P0, name);
    assert_eq!(creatures(&g, P1) + creatures(&g, P2), 1, "only the targeted player sacrifices");
    assert!(g.perm(mine).on_bf);
    if flashback {
        let c = card(&g, name);
        assert!(g.player(P0).gy.contains(&c));
        // Exactly {5}{B}{B}, with the original mana cost unable to stand in for flashback.
        g.player_mut(P0).mana.clear();
        g.player_mut(P0).mana.add(Kind::B, 2);
        g.player_mut(P0).mana.add(Kind::C, 4);
        assert!(!brain::do_cast(&mut g, P0, c, Some("gy")).unwrap());
        g.player_mut(P0).mana.add(Kind::C, 1);
        assert!(brain::do_cast(&mut g, P0, c, Some("gy")).unwrap());
        assert!(g.player(P0).exile.contains(&c) && !g.player(P0).gy.contains(&c));
    }

    let mut g = table(&["thraximundar", "ulamog"]);
    fund(&mut g, P0);
    let keep = token(&mut g, P1, 1);
    let chosen = perm(&mut g, P1, "Ulamog's Dreadsire");
    let h = person(&mut g, P1, |r| {
        if r.prompt.contains("sacrifice which") {
            Answer::Pick(r.choices.iter().position(|s| s.contains("Ulamog's Dreadsire")).unwrap())
        } else {
            first(r)
        }
    });
    ai_cast(&mut g, P0, name);
    assert!(!g.perm(chosen).on_bf && g.perm(keep).on_bf);
    assert!(h.asked().iter().any(|r| r.prompt.contains("sacrifice which")));

    let mut failures = vec![];
    for from_gy in [false, true].into_iter().filter(|&x| !x || flashback) {
        let mut g = game();
        fund(&mut g, P0);
        let mine = token(&mut g, P0, 1);
        let theirs = token(&mut g, P1, 1);
        if from_gy {
            gy(&mut g, P0, name);
        }
        let h = person(&mut g, P0, |r| {
            if r.kind == "target" {
                Answer::Pick(r.choices.iter().position(|s| s.contains("(you)")).unwrap_or(0))
            } else {
                first(r)
            }
        });
        human_cast(&mut g, P0, name, if from_gy { "gy" } else { "hand" });
        if !h.asked_kind("target").iter().any(|r| r.choices.len() >= 3) {
            failures.push(format!("{name}, flashback={from_gy}: no choice of all target players"));
        }
        if g.perm(mine).on_bf || !g.perm(theirs).on_bf {
            failures.push(format!("{name}, flashback={from_gy}: person cannot target themselves"));
        }
        if from_gy {
            assert!(g.player(P0).exile.contains(&card(&g, name)), "person's flashback exiles it");
        }
    }
    assert!(failures.is_empty(), "Oracle target player failures: {failures:?}");
}

#[test]
#[ignore = "source defect: person cannot choose target player, from hand or flashback"]
fn chainers_edict_target_player_and_five_bb_flashback() {
    targeted_edict("Chainer's Edict", true);
}

#[test]
fn damnation_destroys_all_creatures_without_regeneration() {
    for human in [false, true] {
        let mut g = game();
        fund(&mut g, P0);
        let mine = token(&mut g, P0, 1);
        let theirs = perm(&mut g, P1, "Knight of the Holy Nimbus");
        let indestructible = perm(&mut g, P2, "Darksteel Colossus");
        let artifact = perm(&mut g, P1, "Sol Ring");
        // A pre-existing shield must not save any creature either.
        g.player_mut(P0).regen_turn = Some(g.turn_stamp());
        if human {
            person(&mut g, P0, first);
            human_cast(&mut g, P0, "Damnation", "hand");
        } else {
            let c = hand(&mut g, P0, &["Damnation"])[0];
            assert!(brain::cast_wipe(&mut g, P0, c, None).unwrap());
        }
        assert!(!g.perm(mine).on_bf && !g.perm(theirs).on_bf, "can't regenerate (human={human})");
        assert!(g.perm(indestructible).on_bf && g.perm(artifact).on_bf);
    }
}

#[test]
#[ignore = "source defect: person cannot choose target player"]
fn diabolic_edict_target_player_and_victims_choice() {
    targeted_edict("Diabolic Edict", false);
}

#[test]
fn dictate_of_erebos_flash_and_each_opponents_sacrifice_choice() {
    death_edict("Dictate of Erebos");
    let mut g = game();
    fund(&mut g, P0);
    let c = hand(&mut g, P0, &["Dictate of Erebos"])[0];
    g.active = Some(P1);
    g.step = sim_core::state::Step::Combat;
    assert!(
        sim_core::human::legal::check_cast(&mut g, P0, c, "hand").is_none(),
        "flash during another player's combat"
    );
    person(&mut g, P0, first);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(has_perm(&g, P0, "Dictate of Erebos"));
}

#[test]
fn fleshbag_marauder_each_player_can_choose_including_itself() {
    let mut g = game();
    fund(&mut g, P0);
    for p in [P1, P2] {
        token(&mut g, p, 1);
    }
    ai_cast(&mut g, P0, "Fleshbag Marauder");
    assert!([P0, P1, P2].iter().all(|&p| creatures(&g, p) == 0), "can sacrifice itself");

    for who in [P0, P1, P2] {
        let mut g = game();
        fund(&mut g, P0);
        let keep = token(&mut g, who, 1);
        let chosen = perm(&mut g, who, "Ulamog's Dreadsire");
        let h = person(&mut g, who, move |r| {
            if r.prompt.contains("sacrifice which") {
                if who == P0 {
                    assert!(
                        r.choices.iter().any(|s| s.contains("Fleshbag Marauder")),
                        "person may sacrifice Fleshbag itself"
                    );
                }
                Answer::Pick(r.choices.iter().position(|s| s.contains("Ulamog's Dreadsire")).unwrap())
            } else {
                first(r)
            }
        });
        ai_cast(&mut g, P0, "Fleshbag Marauder");
        assert!(!g.perm(chosen).on_bf && g.perm(keep).on_bf);
        assert!(h.asked().iter().any(|r| r.prompt.contains("sacrifice which")));
    }
}

#[test]
fn grave_pact_each_other_player_sacrifices_by_their_choice() {
    death_edict("Grave Pact");
}

/// An Austere Command-style wipe (enchantments and creatures) destroys the edict enchantment and the controller's
/// creatures together. `enchantment_last` puts the enchantment after the creatures in the battlefield order, the case the
/// engine already handles; with the enchantment first its listener is gone before the creatures die.
fn edict_enchantment_in_a_wipe(name: &str, enchantment_last: bool) {
    let mut g = game();
    let enchantment = if enchantment_last { None } else { Some(perm(&mut g, P0, name)) };
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    let enchantment = enchantment.unwrap_or_else(|| perm(&mut g, P0, name));
    // Indestructible bodies survive the wipe, so only the edict triggers can remove them.
    for p in [P1, P2] {
        for _ in 0..3 {
            perm(&mut g, p, "Darksteel Colossus");
        }
    }
    g.batch += 1;
    let prev = g.cur_batch.replace(g.batch);
    g.resolving += 1;
    sim_core::engine::removal::wipe_victim(&mut g, P2, "austere2", P0, None, &["ench", "cre"], None).unwrap();
    g.cur_batch = prev;
    g.resolving -= 1;
    stack::flush_triggers(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(enchantment).on_bf && creatures(&g, P0) == 0, "the wipe destroys {name} and the creatures");
    // CR 603.10a: leaves-the-battlefield triggers look back, so both creatures dying with {name} each trigger it.
    for p in [P1, P2] {
        assert_eq!(creatures(&g, p), 1, "{name}: two creatures died with it, so player {p:?} sacrifices two of three");
    }
}

#[test]
fn grave_pact_triggers_when_a_wipe_destroys_the_creatures_before_it() {
    edict_enchantment_in_a_wipe("Grave Pact", true);
}

#[test]
#[ignore = "source defect T2-10: a wipe that destroys the enchantment before the creatures drops their Grave Pact triggers (fire_inner listeners; shares T2-1/T2-8)"]
fn grave_pact_triggers_when_a_wipe_destroys_it_together_with_the_creatures() {
    edict_enchantment_in_a_wipe("Grave Pact", false);
}

#[test]
fn dictate_of_erebos_triggers_when_a_wipe_destroys_the_creatures_before_it() {
    edict_enchantment_in_a_wipe("Dictate of Erebos", true);
}

#[test]
#[ignore = "source defect T2-10: a wipe that destroys the enchantment before the creatures drops their Dictate triggers (fire_inner listeners; shares T2-1/T2-8)"]
fn dictate_of_erebos_triggers_when_a_wipe_destroys_it_together_with_the_creatures() {
    edict_enchantment_in_a_wipe("Dictate of Erebos", false);
}

#[test]
#[ignore = "source defect: graveyard target is chosen after the response window"]
fn raise_dead_returns_only_a_chosen_creature_from_your_graveyard() {
    for human in [false, true] {
        let mut g = game();
        fund(&mut g, P0);
        let small = gy(&mut g, P0, "Llanowar Elves");
        let big = gy(&mut g, P0, "Ulamog's Dreadsire");
        let artifact = gy(&mut g, P0, "Sol Ring");
        let other = gy(&mut g, P1, "Grave Titan");
        let h = human.then(|| {
            person(&mut g, P0, |r| {
                if r.kind == "target" {
                    assert!(r.choices.iter().all(|s| !s.contains("Sol Ring") && !s.contains("Grave Titan")));
                    Answer::Pick(r.choices.iter().position(|s| s.contains("Llanowar Elves")).unwrap())
                } else {
                    first(r)
                }
            })
        });
        if human {
            human_cast(&mut g, P0, "Raise Dead", "hand");
        } else {
            ai_cast(&mut g, P0, "Raise Dead");
        }
        // Oracle: a creature card from your own graveyard; which one the AI picks is its own preference.
        let hand = g.player(P0).hand.clone();
        assert_eq!(hand.len(), 1);
        assert!(
            if human { hand[0] == small } else { hand[0] == small || hand[0] == big },
            "own creature card (human={human})"
        );
        assert!(g.player(P0).gy.contains(&artifact) && g.player(P1).gy.contains(&other));
        if let Some(h) = h {
            assert_eq!(h.asked_kind("target").len(), 1);
        }
    }
    let mut g = game();
    fund(&mut g, P0);
    gy(&mut g, P0, "Llanowar Elves");
    gy(&mut g, P0, "Ulamog's Dreadsire");
    let events = Arc::new(Mutex::new(Vec::new()));
    let caster_events = events.clone();
    person(&mut g, P0, move |r| {
        if r.kind == "target" {
            caster_events.lock().unwrap().push("target");
        }
        first(r)
    });
    let opponent_events = events.clone();
    person(&mut g, P1, move |r| {
        if r.kind == "priority" {
            opponent_events.lock().unwrap().push("response");
        }
        first(r)
    });
    human_cast(&mut g, P0, "Raise Dead", "hand");
    let order = events.lock().unwrap();
    let target = order.iter().position(|s| *s == "target").expect("creature target is chosen");
    let response = order.iter().position(|s| *s == "response").expect("opponent gets priority");
    assert!(target < response, "target creature card must be chosen before responses, got {order:?}");
}

#[test]
#[ignore = "source defect: person cannot order both cards sent to the bottom by scry 2"]
fn read_the_bones_scry_two_then_draw_two_and_lose_two() {
    let mut g = game();
    fund(&mut g, P0);
    ai_cast(&mut g, P0, "Read the Bones");
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(g.player(P0).life, 38);
    // All four keep/bottom combinations and both orders when both are kept.
    for (bottom_a, bottom_b, reverse) in
        [(false, false, false), (false, false, true), (true, false, false), (false, true, false), (true, true, false)]
    {
        let mut g = game();
        fund(&mut g, P0);
        let a = card(&g, "Island");
        let b = card(&g, "Swamp");
        let c = card(&g, "Forest");
        let d = card(&g, "Mountain");
        g.player_mut(P0).library = vec![d, c, b, a];
        let mut seen = 0;
        let h = person(&mut g, P0, move |r| {
            if r.prompt.starts_with("Scry:") {
                let bottom = if seen == 0 { bottom_a } else { bottom_b };
                seen += 1;
                Answer::Pick(usize::from(bottom))
            } else if r.prompt.starts_with("Order the cards kept") {
                Answer::Pick(usize::from(reverse))
            } else {
                first(r)
            }
        });
        human_cast(&mut g, P0, "Read the Bones", "hand");
        let expected = match (bottom_a, bottom_b, reverse) {
            (false, false, false) => vec![a, b],
            (false, false, true) => vec![b, a],
            (true, false, _) => vec![b, c],
            (false, true, _) => vec![a, c],
            _ => vec![c, d],
        };
        assert_eq!(g.player(P0).hand, expected);
        assert_eq!(g.player(P0).life, 38);
        assert_eq!(h.asked().iter().filter(|r| r.prompt.starts_with("Scry:")).count(), 2);
    }
    let mut bottoms = Vec::new();
    for reverse in [false, true] {
        let mut g = game();
        fund(&mut g, P0);
        let lib = ["Mountain", "Forest", "Swamp", "Island"].map(|n| card(&g, n)).to_vec();
        g.player_mut(P0).library = lib;
        person(&mut g, P0, move |r| {
            if r.prompt.starts_with("Scry:") {
                Answer::Pick(1)
            } else if r.prompt.to_lowercase().contains("order") {
                Answer::Pick(usize::from(reverse))
            } else {
                first(r)
            }
        });
        human_cast(&mut g, P0, "Read the Bones", "hand");
        bottoms.push(g.player(P0).library.clone());
    }
    assert_ne!(bottoms[0], bottoms[1], "scry 2 must let the person order BOTH cards sent to the bottom");
}

#[test]
#[ignore = "source defects: token-only filter missing, indistinguishable mode labels, AI always chooses first mode"]
fn sheoldreds_edict_all_three_modes_respect_token_and_type_filters() {
    let mut failures = vec![];
    for human in [true, false] {
        for mode in 0..3 {
            let mut g = game();
            fund(&mut g, P0);
            let mine = token(&mut g, P0, 1);
            let mut victims = vec![];
            for p in [P1, P2] {
                let creature = perm(&mut g, p, "Ulamog's Dreadsire");
                let tok = token(&mut g, p, 20);
                let walker = perm(&mut g, p, "Karn, the Great Creator");
                victims.push([creature, tok, walker]);
            }
            let h = human.then(|| {
                person(
                    &mut g,
                    P0,
                    move |r| {
                        if r.prompt.contains("choose a mode") { Answer::Pick(mode) } else { first(r) }
                    },
                )
            });
            if human {
                // A person must never be offered a nontoken creature for the token-only mode.
                person(&mut g, P1, first);
                human_cast(&mut g, P0, "Sheoldred's Edict", "hand");
            } else {
                // Only this mode can affect anything. The AI must not choose an inapplicable mode.
                for vs in &victims {
                    for (i, &m) in vs.iter().enumerate() {
                        if i != mode {
                            zones::exile_perm(&mut g, m).unwrap();
                        }
                    }
                }
                ai_cast(&mut g, P0, "Sheoldred's Edict");
            }
            for (i, vs) in victims.into_iter().enumerate() {
                if g.perm(vs[mode]).on_bf {
                    failures
                        .push(format!("human={human}, mode={mode}, opponent={i}: required sacrifice did not happen"));
                }
                if human && vs.into_iter().enumerate().any(|(i, m)| i != mode && !g.perm(m).on_bf) {
                    failures.push(format!("human={human}, mode={mode}, opponent={i}: sacrificed the wrong kind"));
                }
            }
            if let Some(h) = h {
                let asked = h.asked();
                let mode_ask = asked.iter().find(|r| r.prompt.contains("choose a mode")).expect("mode choice");
                let labels: std::collections::BTreeSet<_> = mode_ask.choices.iter().collect();
                if labels.len() != 3 {
                    failures.push("person cannot distinguish the three identically labelled modes".into());
                }
            }
            assert!(g.perm(mine).on_bf, "opponents only");
        }
    }
    assert!(failures.is_empty(), "Oracle mode failures: {failures:?}");
}

#[test]
#[ignore = "source defects: no player choice, AI does not pay X, X=0 draws three"]
fn stroke_of_genius_target_player_draws_exactly_paid_x_including_zero() {
    let mut failures = vec![];
    let mut g = game();
    g.player_mut(P0).mana.add(Kind::U, 1);
    g.player_mut(P0).mana.add(Kind::C, 5);
    ai_cast(&mut g, P0, "Stroke of Genius");
    if g.player(P0).hand.len() != 3 || g.player(P1).hand.len() + g.player(P2).hand.len() != 0 {
        failures.push(format!(
            "AI draw spell: hands {:?}, expected [3, 0, 0]",
            g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>()
        ));
    }
    if g.player(P0).mana.total() != 0 {
        failures.push(format!("AI left {} mana unspent instead of paying X=3", g.player(P0).mana.total()));
    }
    for target in [P0, P1, P2] {
        for x in [0, 1, 3] {
            let mut g = game();
            pool(&mut g, P0, &[('U', 1), ('C', 5)]);
            let target_name = g.player(target).name.to_string();
            let h = person(&mut g, P0, move |r| {
                if r.prompt.contains("choose X") {
                    Answer::Pick(x)
                } else if r.kind == "target" {
                    Answer::Pick(
                        r.choices.iter().position(|s| s.contains(&target_name)).expect("chosen player offered"),
                    )
                } else {
                    first(r)
                }
            });
            human_cast(&mut g, P0, "Stroke of Genius", "hand");
            if h.asked_kind("target").is_empty() {
                failures.push(format!("person, X={x}, target={target:?}: no target choice"));
            }
            let hands = g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>();
            let expected = g.players.iter().map(|p| if p.id == target { x } else { 0 }).collect::<Vec<_>>();
            if hands != expected {
                failures.push(format!("person, X={x}, target={target:?}: hands {hands:?}, expected {expected:?}"));
            }
            assert_eq!(g.player(P0).pool.total(), 3 - x as u32, "base cost plus chosen X is paid");
        }
    }
    assert!(failures.is_empty(), "Oracle X draw failures: {failures:?}");
}

#[test]
fn dark_ritual_costs_b_and_adds_exactly_bbb() {
    for human in [false, true] {
        let mut g = game();
        pool(&mut g, P0, &[('B', 1)]);
        if human {
            person(&mut g, P0, first);
            human_cast(&mut g, P0, "Dark Ritual", "hand");
        } else {
            g.player_mut(P0).mana.add(Kind::B, 1);
            ai_cast(&mut g, P0, "Dark Ritual");
        }
        assert_eq!(g.player(P0).mana.get(Kind::B), 3);
        assert_eq!(g.player(P0).mana.total(), 3, "no any-colour mana");
    }
}

#[test]
#[ignore = "source defect: misses other creatures dying simultaneously after Plunderer leaves"]
fn pitiless_plunderer_another_owned_creature_including_tokens_makes_one_treasure() {
    let mut g = game();
    fund(&mut g, P0);
    ai_cast(&mut g, P0, "Pitiless Plunderer");
    let plunderer = perms_named(&g, P0, "Pitiless Plunderer")[0];
    for is_token in [true, false] {
        let m = if is_token { token(&mut g, P0, 1) } else { perm(&mut g, P0, "Llanowar Elves") };
        let before = g.player(P0).treasures;
        zones::die(&mut g, m, "sac").unwrap();
        assert_eq!(g.player(P0).treasures, before + 1);
    }
    let before = g.player(P0).treasures;
    let theirs = token(&mut g, P1, 1);
    zones::die(&mut g, theirs, "sac").unwrap();
    zones::die(&mut g, plunderer, "sac").unwrap();
    assert_eq!(g.player(P0).treasures, before, "neither opponent's death nor its own death triggers");
    let mut g = game();
    perm(&mut g, P0, "Pitiless Plunderer");
    token(&mut g, P0, 1);
    perm(&mut g, P0, "Llanowar Elves");
    sim_core::engine::removal::apply_wipe(&mut g, P2, "destroy", None, &Ctx::default()).unwrap();
    assert_eq!(g.player(P0).treasures, 2, "Plunderer sees the other creatures dying with it");
}

#[test]
#[ignore = "source defect: MV>=1 sacrifice ward is entirely absent for AI and person"]
fn ulamogs_dreadsire_vigilance_tap_token_and_nonzero_mana_value_ward() {
    let mut g = game();
    fund(&mut g, P0);
    ai_cast(&mut g, P0, "Ulamog's Dreadsire");
    let m = perms_named(&g, P0, "Ulamog's Dreadsire")[0];
    assert!(dsl::has_kw(&g, m, "vigilance"));
    assert!(!dsl::activate(&mut g, P0, m, 0).unwrap(), "summoning sickness prevents tap activation");
    g.perm_mut(m).sick = false;
    assert!(
        dsl::ability_options(&mut g, P0, true)
            .unwrap()
            .iter()
            .any(|o| matches!(o.act,Some(sim_core::hooks::Action::Dsl {src,..}) if src==m))
    );
    assert!(dsl::activate(&mut g, P0, m, 0).unwrap());
    assert!(g.perm(m).tapped);
    let tok = g.player(P0).perms.iter().copied().find(|&x| g.perm(x).token).unwrap();
    assert_eq!((g.perm(tok).pow, g.perm(tok).tgh), (10, 10));
    assert!(g.perm(tok).ttypes.contains(&"eldrazi"));
    assert_eq!(g.perm(tok).colors, sim_core::cards::Colors::NONE);
    assert!(!dsl::activate(&mut g, P0, m, 0).unwrap(), "already tapped");
    let mut human_g = game();
    let human_m = perm(&mut human_g, P0, "Ulamog's Dreadsire");
    person(&mut human_g, P0, first);
    assert!(!dsl::human_abilities(&human_g, P0, human_m).is_empty(), "person can activate it");
    assert!(dsl::activate(&mut human_g, P0, human_m, 0).unwrap());
    assert_eq!(creatures(&human_g, P0), 2);
    let mut failures = vec![];
    if !ward::has_ward(&g, m) {
        failures.push("Dreadsire's sacrifice ward is not recognized".to_string());
    }
    for human in [false, true] {
        for fodder in ["none", "token", "land", "Sol Ring"] {
            for decline in [false, true].into_iter().filter(|&d| !d || human && fodder == "Sol Ring") {
                let mut g = game();
                let dreadsire = perm(&mut g, P0, "Ulamog's Dreadsire");
                let ring = match fodder {
                    "Sol Ring" => Some(perm(&mut g, P1, "Sol Ring")),
                    "token" => {
                        token(&mut g, P1, 1);
                        None
                    }
                    "land" => {
                        lands(&mut g, P1, "Wastes", 1, false);
                        None
                    }
                    _ => None,
                };
                let h = human.then(|| {
                    person(&mut g, P1, move |r| {
                        if r.prompt.to_lowercase().contains("ward") {
                            if decline {
                                Answer::Decline
                            } else {
                                Answer::Pick(
                                    r.choices
                                        .iter()
                                        .position(|s| s.contains("Sol Ring"))
                                        .expect("can sacrifice any MV>=1 permanent"),
                                )
                            }
                        } else {
                            first(r)
                        }
                    })
                });
                let paid = ward::pay_ward(&mut g, P1, dreadsire).unwrap();
                if paid != (fodder == "Sol Ring" && !decline) {
                    failures
                        .push(format!("human={human}, fodder={fodder}, decline={decline}: ward payment result {paid}"));
                }
                if let Some(ring) = ring {
                    if g.perm(ring).on_bf != decline {
                        failures.push(format!(
                            "human={human}, decline={decline}: eligible permanent was not sacrificed correctly"
                        ));
                    }
                }
                if let Some(h) = h {
                    if fodder == "Sol Ring" && !h.asked().iter().any(|r| r.prompt.to_lowercase().contains("ward")) {
                        failures.push("person is never asked to pay or decline ward".into());
                    }
                }
                assert!(ward::pay_ward(&mut g, P0, dreadsire).unwrap(), "own spells never pay ward");
            }
        }
    }
    assert!(failures.is_empty(), "Oracle sacrifice ward failures: {failures:?}");
}
