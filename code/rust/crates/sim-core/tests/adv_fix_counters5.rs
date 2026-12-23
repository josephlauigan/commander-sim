//! Independent fifth adversarial review. Open defects have executable, ignored regressions.
mod play_common;

use play_common::*;
use sim_core::ai::brain;
use sim_core::cards::Types;
use sim_core::engine::{cast, stack, turn, values, zones};
use sim_core::human::{alt, human};
use sim_core::ids::CardId;
use sim_core::state::{CastLock, Ctx, DataKey, LockEnd, LockKind, StackKind, Step, Val};
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    g
}

fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx, copy: bool) -> (u32, CardId) {
    let c = take(g, p, name);
    let mut it = stack::spell_item(g, p, c, ctx, 10.0);
    if copy {
        it.zone = "copy";
        it.name = format!("copy of {}", it.name);
    }
    let id = stack::push_item(g, it);
    (id, c)
}

fn person(g: &mut Game, p: PlayerId, act: Option<Value>, word: &str) -> Arc<Mutex<usize>> {
    let count = Arc::new(Mutex::new(0));
    let out = count.clone();
    let (mut act, word, mut n) = (act, word.to_string(), 0);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        n += 1;
        assert!(n < 250, "response loop: {r:?}");
        if r.kind == "priority" {
            *count.lock().unwrap() += 1;
            return Answer::Action(act.take().unwrap_or(json!({"do":"pass"})));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|s| !word.is_empty() && s.contains(&word)).unwrap_or(0))
    }));
    h.set_autopass("respond");
    g.humans.add(p, h);
    out
}

fn riches(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('W', 9), ('U', 9), ('B', 9), ('R', 9), ('G', 9), ('C', 9)]);
    for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(g, p, land, 4, false);
    }
}

#[test]
fn abeyance_stops_hand_hook_abilities_for_a_person() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Barren Moor"])[0];
    g.active = Some(P0);
    seat(&mut g, P0, vec![]);
    riches(&mut g, P0);
    assert!(!alt::hand_alts(&mut g, P0, c).unwrap().is_empty());
    let end = LockEnd::Turn(g.turn_stamp());
    g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::InstSorcAbilities, end });
    g.locks_used = true;
    assert!(alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "cycling offered under Abeyance");
}

#[test]
#[ignore = "adv5: hand abilities bypass split second, open"]
fn split_second_stops_hand_hook_abilities_for_a_person() {
    let mut g = game();
    g.active = Some(P0);
    let c = hand(&mut g, P0, &["Barren Moor"])[0];
    riches(&mut g, P0);
    seat(&mut g, P0, vec![]);
    push(&mut g, P1, "Krosan Grip", Ctx::default(), false);
    g.responding = 1;
    assert!(cast::split_second_up(&g));
    assert!(alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "cycling offered under split second");
}

#[test]
fn abeyance_stops_hand_hook_abilities_for_an_ai() {
    let mut g = game();
    g.active = Some(P0);
    hand(&mut g, P0, &["Barren Moor"]);
    riches(&mut g, P0);
    let end = LockEnd::Turn(g.turn_stamp());
    g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::InstSorcAbilities, end });
    g.locks_used = true;
    let s = brain::Situation::new(&g, P0);
    let opts = brain::hook_options(&mut g, P0, &s, Some(false)).unwrap();
    assert!(!opts.iter().any(|o| o.label.to_lowercase().contains("cycl")), "{opts:?}");
}

#[test]
#[ignore = "adv5: Flail suppresses ability priority, open"]
fn flail_does_not_remove_a_persons_channel_priority() {
    let mut g = game();
    let victim = perm(&mut g, P1, "Grave Titan");
    let flail = perm(&mut g, P1, "Conqueror's Flail");
    g.perm_mut(flail).attached = Some(victim);
    let c = hand(&mut g, P0, &["Otawara, Soaring City"])[0];
    pool(&mut g, P0, &[('U', 4)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Grave Titan");
    let spell = hand(&mut g, P1, &["Demonic Tutor"])[0];
    cast::cast_card(&mut g, P1, spell, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&c), "no priority to channel under Flail");
    assert!(!g.perm(victim).on_bf);
}

#[test]
#[ignore = "adv5: split second suppresses special actions, open"]
fn split_second_still_gives_priority_for_foretell() {
    let mut g = game();
    g.active = Some(P0);
    let target = perm(&mut g, P1, "Sol Ring");
    let c = hand(&mut g, P0, &["Delayed Blast Fireball"])[0];
    pool(&mut g, P0, &[('C', 2)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "foretell");
    let grip = hand(&mut g, P1, &["Krosan Grip"])[0];
    cast::cast_card(&mut g, P1, grip, "hand", Ctx { target: Some(target), ..Ctx::default() }).unwrap();
    // (a foretold card is in exile as far as the rules go; the engine holds it in `hand` with a mark, which
    // `hand_proper` reads as not in the hand)
    assert!(
        g.player(P0).impulse_long.iter().any(|x| x.0 == c) && !values::hand_proper(&g, P0).contains(&c),
        "foretell is a legal special action during split second"
    );
}

#[test]
#[ignore = "adv5: two people overwrite the batch pass, open"]
fn two_people_each_pass_only_once_for_thirty_identical_copies() {
    let mut g = game();
    for p in [P0, P2] {
        hand(&mut g, p, &["Counterspell"]);
        pool(&mut g, p, &[('U', 2)]);
    }
    let a = person(&mut g, P0, None, "");
    let b = person(&mut g, P2, None, "");
    for _ in 0..30 {
        push(&mut g, P1, "Demonic Tutor", Ctx::default(), true);
        human::stack_priority(&mut g, P0).unwrap();
        human::stack_priority(&mut g, P2).unwrap();
        g.stack.clear();
    }
    assert_eq!((*a.lock().unwrap(), *b.lock().unwrap()), (1, 1));
}

#[test]
#[ignore = "adv5: batch pass hides graveyard responses, open"]
fn copy_pass_is_invalidated_by_a_new_graveyard_response() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 4)]);
    let asked = person(&mut g, P0, None, "");
    push(&mut g, P1, "Demonic Tutor", Ctx::default(), true);
    human::stack_priority(&mut g, P0).unwrap();
    g.stack.clear();
    let c = take(&mut g, P0, "Negate");
    let pl = g.player_mut(P0);
    pl.gy.push(c);
    pl.yawg = true;
    pl.yawg_gy.push(c);
    push(&mut g, P1, "Demonic Tutor", Ctx::default(), true);
    assert!(human::can_respond(&g, P0));
    human::stack_priority(&mut g, P0).unwrap();
    assert_eq!(*asked.lock().unwrap(), 2, "a new legal graveyard response was hidden");
}

#[test]
#[ignore = "adv5: counterspell copies disappear, open"]
fn copying_a_counterspell_counters_its_chosen_spell() {
    let mut g = game();
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default(), false);
    let c = take(&mut g, P0, "Counterspell");
    cast::copy_spell(&mut g, P0, c, Some(&Ctx { counter: Some(id), ..Ctx::default() }), false).unwrap();
    assert!(g.stack.iter().find(|it| it.id == id).unwrap().countered, "copy of Counterspell silently vanished");
}

#[test]
#[ignore = "adv5: fizzled casts report true, open"]
fn a_fizzled_spell_does_not_report_successful_resolution() {
    let mut g = game();
    let target = perm(&mut g, P0, "Grave Titan");
    hand(&mut g, P0, &["Unsummon"]);
    pool(&mut g, P0, &[('U', 1)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Grave Titan");
    let c = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    let resolved = cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(target), ..Ctx::default() }).unwrap();
    assert!(!g.perm(target).on_bf && g.player(P0).hand.contains(&db().id("Grave Titan").unwrap()));
    assert!(g.player(P1).gy.contains(&c));
    assert!(!resolved, "Swords with no legal target reported that it resolved");
}

#[test]
fn return_answers_do_not_exile_nonflashback_graveyard_casts() {
    for answer in ["Reprieve", "Sink into Stupor // Soporific Springs", "Venser, Shaper Savant"] {
        let mut g = game();
        let c = take(&mut g, P1, "Demonic Tutor");
        g.player_mut(P1).gy.push(c);
        hand(&mut g, P0, &[answer]);
        pool(&mut g, P0, &[('W', 4), ('U', 4)]);
        person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Demonic Tutor");
        // mgy is a normal-cost graveyard cast, with no flashback replacement.
        assert!(!cast::cast_card(&mut g, P1, c, "mgy", Ctx::default()).unwrap());
        assert!(g.player(P1).hand.contains(&c), "{answer}: normal graveyard cast did not return to hand");
        assert!(!g.player(P1).exile.contains(&c));
    }
}

#[test]
fn a_returned_copy_ceases_to_exist_and_reprieve_draws() {
    let mut g = game();
    hand(&mut g, P0, &["Reprieve"]);
    pool(&mut g, P0, &[('W', 2)]);
    let c = take(&mut g, P1, "Supreme Verdict");
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Supreme Verdict");
    cast::copy_spell(&mut g, P1, c, None, false).unwrap();
    for p in &g.players {
        assert!(!p.hand.contains(&c) && !p.gy.contains(&c) && !p.exile.contains(&c));
    }
    assert_eq!(g.player(P0).hand.len(), 1, "Reprieve still draws");
}

#[test]
#[ignore = "adv5: Elk tokens retain artifact type, open"]
fn token_that_lost_artifact_type_is_no_longer_an_artifact() {
    let mut g = game();
    let t = zones::make_tokens(
        &mut g,
        P1,
        zones::Tokens { types: vec!["artifact", "construct"], ..zones::Tokens::new(1, 3) },
    )
    .unwrap()[0];
    sim_core::impls::rules::transform_away(&mut g, t, "elk").unwrap();
    assert!(!values::ptypes(&g, t).has(Types::ARTIFACT), "an Elk retained its old artifact type");
}

#[test]
#[ignore = "adv5: face-down cards expose printed types, open"]
fn face_down_artifact_is_not_an_artifact_removal_target() {
    let mut g = game();
    let m = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(m).data.set(DataKey::Facedown, Val::Bool(true));
    assert!(!values::is_artifact_perm(&g, m));
    assert!(!values::ptypes(&g, m).has(Types::ARTIFACT));
}

#[test]
fn intervention_protects_only_existing_permanents_until_the_next_turn() {
    let mut g = game();
    let creature = perm(&mut g, P0, "Grave Titan");
    let land = lands(&mut g, P0, "Island", 1, false)[0];
    let c = take(&mut g, P1, "Heroic Intervention");
    cast::resolve(&mut g, P0, c, &Ctx { owner: Some(P1), ..Ctx::default() }, "hand").unwrap();
    let later = perm(&mut g, P0, "Serra Angel");
    for (m, want) in [(creature, true), (land, true), (later, false)] {
        assert_eq!(values::indestructible(&g, m), want);
        assert_eq!(values::untargetable(&g, m), want);
    }
    turn::step_start(&mut g, P2).unwrap();
    for m in [creature, land] {
        assert!(!values::indestructible(&g, m) && !values::untargetable(&g, m));
    }
}

#[test]
#[ignore = "adv5: hand abilities bypass Abeyance, open"]
fn abeyance_stops_shark_typhoon_cycling_for_a_person() {
    let mut g = game();
    g.active = Some(P0);
    let c = hand(&mut g, P0, &["Shark Typhoon"])[0];
    seat(&mut g, P0, vec![]);
    riches(&mut g, P0);
    assert!(!alt::hand_alts(&mut g, P0, c).unwrap().is_empty());
    let end = LockEnd::Turn(g.turn_stamp());
    g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::InstSorcAbilities, end });
    g.locks_used = true;
    assert!(alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "Shark cycling offered under Abeyance");
}

#[test]
#[ignore = "adv5: AI abilities bypass Abeyance, open"]
fn abeyance_stops_shark_typhoon_cycling_for_an_ai() {
    let mut g = game();
    g.active = Some(P0);
    hand(&mut g, P0, &["Shark Typhoon"]);
    riches(&mut g, P0);
    let s = brain::Situation::new(&g, P0);
    assert!(brain::hook_options(&mut g, P0, &s, Some(true)).unwrap().iter().any(|o| o.label.contains("Shark")));
    let end = LockEnd::Turn(g.turn_stamp());
    g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::InstSorcAbilities, end });
    g.locks_used = true;
    let opts = brain::hook_options(&mut g, P0, &s, Some(true)).unwrap();
    assert!(!opts.iter().any(|o| o.label.contains("Shark")), "{opts:?}");
}

#[test]
#[ignore = "adv5: graveyard hook bypasses cast locks, open"]
fn graveyard_hook_casts_obey_cast_locks_for_a_person() {
    for lock in ["Drannith Magistrate", "Rule of Law"] {
        let mut g = game();
        g.active = Some(P0);
        perm(&mut g, P0, "Carrion Feeder");
        let c = take(&mut g, P0, "Gravecrawler");
        g.player_mut(P0).gy.push(c);
        seat(&mut g, P0, vec![]);
        pool(&mut g, P0, &[('B', 1)]);
        let prior = hand(&mut g, P0, &["Sol Ring"])[0];
        cast::cast_card(&mut g, P0, prior, "hand", Ctx::default()).unwrap();
        perm(&mut g, P1, lock);
        assert!(!cast::cast_allowed(&g, P0, c, "mgy"), "setup: {lock}");
        let why = human::apply(&mut g, P0, &json!({"do":"cast","zone":"gy","card":0})).unwrap();
        assert!(!has_perm(&g, P0, "Gravecrawler"), "{lock} was bypassed: {why:?}");
        assert!(g.player(P0).gy.contains(&c));
        assert_eq!(pool_total(&g, P0), 1);
    }
}

#[test]
fn graveyard_hook_casts_obey_cast_locks_for_an_ai() {
    for lock in ["Drannith Magistrate", "Rule of Law"] {
        let mut g = game();
        g.active = Some(P0);
        perm(&mut g, P0, "Carrion Feeder");
        let c = take(&mut g, P0, "Gravecrawler");
        g.player_mut(P0).gy.push(c);
        lands(&mut g, P0, "Swamp", 1, false);
        let prior = hand(&mut g, P0, &["Sol Ring"])[0];
        cast::cast_card(&mut g, P0, prior, "hand", Ctx::default()).unwrap();
        perm(&mut g, P1, lock);
        let s = brain::Situation::new(&g, P0);
        let opts = brain::hook_options(&mut g, P0, &s, Some(false)).unwrap();
        assert!(!opts.iter().any(|o| o.label.contains("Gravecrawler")), "{lock}: {opts:?}");
    }
}

#[test]
fn hand_channel_is_legal_under_teferi_abolisher_silence_and_rule_of_law() {
    for lock in ["Teferi, Time Raveler", "Grand Abolisher", "Rule of Law", "Silence"] {
        let mut g = game();
        let target = perm(&mut g, P1, "Grave Titan");
        if lock == "Silence" {
            let end = LockEnd::Turn(g.turn_stamp());
            g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::AllSpells, end });
            g.locks_used = true;
        } else {
            perm(&mut g, P1, lock);
        }
        g.player_mut(P0).spells_this_turn = 1;
        let c = hand(&mut g, P0, &["Otawara, Soaring City"])[0];
        pool(&mut g, P0, &[('U', 4)]);
        person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Grave Titan");
        let spell = hand(&mut g, P1, &["Demonic Tutor"])[0];
        cast::cast_card(&mut g, P1, spell, "hand", Ctx::default()).unwrap();
        assert!(g.player(P0).gy.contains(&c) && !g.perm(target).on_bf, "{lock}: channel was stopped");
        assert_eq!(g.player(P0).spells_this_turn, 1, "channel is not a cast");
    }
}

#[test]
#[ignore = "adv5: AI Boseiju omits legendary reduction, open"]
fn boseiju_ai_applies_legendary_cost_reduction() {
    let mut g = game();
    perm(&mut g, P0, "Rhystic Study");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    let c = hand(&mut g, P1, &["Boseiju, Who Endures"])[0];
    lands(&mut g, P1, "Forest", 1, false);
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let opts = f(&mut g, c, P1, Some(false)).unwrap();
    assert!(!opts.is_empty(), "Boseiju costs only G with one legendary creature");
}

#[test]
fn an_ai_channel_rechecks_hexproof_after_the_response() {
    for name in ["Otawara, Soaring City", "Boseiju, Who Endures"] {
        let mut g = game();
        let target = perm(&mut g, P0, "Rhystic Study");
        let c = hand(&mut g, P1, &[name])[0];
        lands(&mut g, P1, "Forest", 3, false);
        lands(&mut g, P1, "Island", 4, false);
        hand(&mut g, P0, &["Heroic Intervention"]);
        pool(&mut g, P0, &[('G', 2)]);
        person(&mut g, P0, Some(json!({"do":"cast","card":0})), "");
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let opt = f(&mut g, c, P1, Some(false)).unwrap().into_iter().next().unwrap();
        sim_core::ai::act::perform(&mut g, P1, opt.act.as_ref().unwrap()).unwrap();
        assert!(values::untargetable(&g, target), "the response resolved");
        assert!(g.perm(target).on_bf, "{name}: ignored newly gained hexproof");
    }
}

#[test]
fn one_person_passes_once_until_a_copy_changes_target() {
    let mut g = game();
    let a = perm(&mut g, P0, "Grave Titan");
    let b = perm(&mut g, P2, "Sun Titan");
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 2)]);
    let asked = person(&mut g, P0, None, "");
    for target in std::iter::repeat_n(a, 30).chain([b]) {
        push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(target), ..Ctx::default() }, true);
        human::stack_priority(&mut g, P0).unwrap();
        g.stack.clear();
    }
    assert_eq!(*asked.lock().unwrap(), 2);
}

#[test]
fn a_person_with_nothing_to_do_is_not_asked_on_any_copy() {
    let mut g = game();
    hand(&mut g, P0, &[]);
    let asked = person(&mut g, P0, None, "");
    for _ in 0..30 {
        cast::copy_spell(&mut g, P1, db().id("Demonic Tutor").unwrap(), None, false).unwrap();
    }
    assert_eq!(*asked.lock().unwrap(), 0);
}

#[test]
fn readiness_probes_do_not_change_the_game_or_contact_the_person() {
    for name in [
        "Emrakul, the Exigent Doom",
        "Shark Typhoon",
        "Boseiju, Who Endures",
        "Dismember",
        "Reprieve",
        "Flare of Duplication",
    ] {
        let mut g = game();
        perm(&mut g, P1, "Grave Titan");
        hand(&mut g, P0, &[name]);
        riches(&mut g, P0);
        push(&mut g, P1, "Demonic Tutor", Ctx::default(), false);
        let asked = person(&mut g, P0, None, "");
        let before = format!("{g:?}");
        let rng = g.rng.clone();
        for _ in 0..10 {
            let _ = human::can_respond(&g, P0);
        }
        assert_eq!(g.rng, rng, "{name}: random stream");
        assert_eq!(format!("{g:?}"), before, "{name}: state mutation");
        assert_eq!(*asked.lock().unwrap(), 0, "{name}: asked the real person");
    }
}

#[test]
fn a_stolen_spell_returned_by_reprieve_goes_to_its_owner() {
    let mut g = game();
    let c = take(&mut g, P2, "Demonic Tutor");
    g.player_mut(P1).hand.push(c);
    hand(&mut g, P0, &["Reprieve"]);
    pool(&mut g, P0, &[('W', 2)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Demonic Tutor");
    assert!(!cast::cast_card(&mut g, P1, c, "hand", Ctx { owner: Some(P2), ..Ctx::default() }).unwrap());
    assert!(g.player(P2).hand.contains(&c));
    assert!(!g.player(P1).hand.contains(&c));
}

#[test]
fn returning_a_flashback_spell_exiles_it_but_drawing_still_happens() {
    let mut g = game();
    let c = take(&mut g, P1, "Deep Analysis");
    g.player_mut(P1).gy.push(c);
    hand(&mut g, P0, &["Reprieve"]);
    pool(&mut g, P0, &[('W', 2)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Deep Analysis");
    assert!(!cast::cast_card(&mut g, P1, c, "gy", Ctx::default()).unwrap());
    assert!(g.player(P1).exile.contains(&c) && !g.player(P1).hand.contains(&c));
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn return_answers_handle_a_commander_and_a_card_cast_from_exile() {
    for answer in ["Reprieve", "Sink into Stupor // Soporific Springs", "Venser, Shaper Savant"] {
        for zone in ["cmd", "lib"] {
            let mut g = game();
            let c = if zone == "cmd" {
                set_commander(&mut g, P1, "Kinnan, Bonder Prodigy");
                db().id("Kinnan, Bonder Prodigy").unwrap()
            } else {
                // The exile permission removes the card before calling cast_card with zone lib.
                let c = take(&mut g, P1, "Demonic Tutor");
                g.player_mut(P1).exile.push(c);
                g.player_mut(P1).exile.pop();
                c
            };
            hand(&mut g, P0, &[answer]);
            pool(&mut g, P0, &[('W', 4), ('U', 4)]);
            person(&mut g, P0, Some(json!({"do":"cast","card":0})), "");
            assert!(!cast::cast_card(&mut g, P1, c, zone, Ctx::default()).unwrap(), "{answer}, {zone}");
            if zone == "cmd" {
                assert!(g.player(P1).cmd_zone_of(c), "{answer}: the AI keeps its commander in the command zone");
            } else {
                assert!(g.player(P1).hand.contains(&c), "{answer}: the exile permission does not replace the return");
            }
            assert!(!g.player(P1).gy.contains(&c) && !g.player(P1).exile.contains(&c));
        }
    }
}

#[test]
fn torque_adds_artifact_and_expires_without_changing_the_land_type() {
    let mut g = game();
    let m = lands(&mut g, P1, "Island", 1, false)[0];
    let stamp = g.turn_stamp();
    g.perm_mut(m).data.set(DataKey::Artifact, Val::Stamp(stamp));
    let t = values::ptypes(&g, m);
    assert!(t.has(Types::ARTIFACT) && t.has(Types::LAND));
    assert!(!g.is_creature(m));
    g.active = Some(P2);
    let t = values::ptypes(&g, m);
    assert!(!t.has(Types::ARTIFACT) && t.has(Types::LAND));
}

#[test]
#[ignore = "adv5: artifact counts disagree about Torque-marked lands, open"]
fn artifact_counts_include_torque_marked_lands() {
    let mut g = game();
    let m = lands(&mut g, P1, "Island", 1, false)[0];
    let stamp = g.turn_stamp();
    g.perm_mut(m).data.set(DataKey::Artifact, Val::Stamp(stamp));
    assert_eq!(sim_core::impls::mycosynth_golem::artifacts(&g, P1), 1, "affinity counts the mark");
    assert_eq!(sim_core::impls::karn::artifacts(&g, P1), 1, "Karn's count omits the marked land");
}

#[test]
fn sink_cannot_return_its_controllers_own_spell() {
    let mut g = game();
    push(&mut g, P0, "Demonic Tutor", Ctx::default(), false);
    let c = hand(&mut g, P0, &["Sink into Stupor // Soporific Springs"])[0];
    pool(&mut g, P0, &[('U', 3)]);
    seat(&mut g, P0, vec![]);
    g.responding = 1;
    let why = human::apply(&mut g, P0, &json!({"do":"cast","card":0})).unwrap();
    assert!(g.player(P0).hand.contains(&c), "Sink illegally returned its controller's spell: {why:?}");
    assert_eq!(pool_total(&g, P0), 3);
}

#[test]
#[ignore = "adv5: Venser bypasses Hushbringer, open"]
fn hushbringer_stops_vensers_spell_return_trigger() {
    let mut g = game();
    perm(&mut g, P1, "Hushbringer");
    let spell = hand(&mut g, P1, &["Demonic Tutor"])[0];
    hand(&mut g, P0, &["Venser, Shaper Savant"]);
    pool(&mut g, P0, &[('U', 4)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Demonic Tutor");
    let resolved = cast::cast_card(&mut g, P1, spell, "hand", Ctx::default()).unwrap();
    assert!(has_perm(&g, P0, "Venser, Shaper Savant"));
    assert!(resolved && g.player(P1).gy.contains(&spell), "Venser returned a spell despite Hushbringer");
}

#[test]
#[ignore = "adv5: Venser has no return trigger, open"]
fn a_person_can_stifle_vensers_spell_return_trigger() {
    let mut g = game();
    // P0 flashes Venser in; P2 waits for the ETB ability and counters it with Tidebinder.
    let spell = hand(&mut g, P1, &["Demonic Tutor"])[0];
    hand(&mut g, P0, &["Venser, Shaper Savant"]);
    pool(&mut g, P0, &[('U', 4)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Demonic Tutor");
    let binder = hand(&mut g, P2, &["Tishana's Tidebinder"])[0];
    pool(&mut g, P2, &[('U', 3)]);
    let mut acted = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let trigger = r.data["stack"].as_array().is_some_and(|s| s.iter().any(|x| x["kind"] == "trigger"));
            let cast = trigger && !acted;
            acted |= cast;
            return Answer::Action(if cast { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    h.set_autopass("all");
    g.humans.add(P2, h);
    let resolved = cast::cast_card(&mut g, P1, spell, "hand", Ctx::default()).unwrap();
    assert!(!g.player(P2).hand.contains(&binder), "Venser offered no ETB trigger to counter");
    assert!(resolved);
}

#[test]
#[ignore = "adv5: AI counter count omits Venser, open"]
fn an_ai_holding_only_venser_has_a_spell_return_response() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Venser, Shaper Savant"])[0];
    lands(&mut g, P0, "Island", 4, false);
    let (id, _) = push(&mut g, P1, "Supreme Verdict", Ctx::default(), false);
    perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P0, "Sun Titan");
    let mut used = false;
    for seed in 0..32 {
        let mut sim = g.clone();
        sim.rng = sim_core::rng::Rng::from_u64(seed);
        stack::ai_respond(&mut sim, P0).unwrap();
        used |= !sim.player(P0).hand.contains(&c) && sim.stack.iter().find(|it| it.id == id).unwrap().countered;
    }
    assert!(used, "Venser is absent from the AI's counter count");
}

#[test]
#[ignore = "adv5: permanent copies skip priority, open"]
fn a_copy_of_a_permanent_spell_has_a_counterspell_window() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 2)]);
    let asked = person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Sol Ring");
    let c = take(&mut g, P1, "Sol Ring");
    cast::copy_spell(&mut g, P1, c, None, false).unwrap();
    assert!(*asked.lock().unwrap() > 0, "permanent copy resolved with no priority");
    assert!(!has_perm(&g, P1, "Sol Ring"));
}

#[test]
fn copied_permanent_retains_artifact_type_and_is_a_token() {
    let mut g = game();
    let c = take(&mut g, P1, "Sol Ring");
    cast::copy_spell(&mut g, P1, c, None, false).unwrap();
    let m = perms_named(&g, P1, "Sol Ring")[0];
    assert!(g.perm(m).token);
    assert!(values::ptypes(&g, m).has(Types::ARTIFACT));
    assert!(!g.is_creature(m));
}

#[test]
#[ignore = "adv5: copying a departed spell, open"]
fn twincast_does_not_copy_a_spell_returned_in_response() {
    let mut g = game();
    let original_target = perm(&mut g, P0, "Grave Titan");
    let copy_target = perm(&mut g, P2, "Sun Titan");
    let spell = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    let twin = hand(&mut g, P0, &["Twincast"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Sun Titan");
    let reprieve = hand(&mut g, P2, &["Reprieve"])[0];
    pool(&mut g, P2, &[('W', 2)]);
    let mut done = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let top = r.data["stack"].as_array().and_then(|s| s.first());
            let act = !done && top.is_some_and(|it| it["name"] == "Twincast");
            done |= act;
            return Answer::Action(if act { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|x| x.contains("Swords to Plowshares")).unwrap_or(0))
    }));
    h.set_autopass("all");
    g.humans.add(P2, h);
    cast::cast_card(&mut g, P1, spell, "hand", Ctx { target: Some(original_target), ..Ctx::default() }).unwrap();
    assert!(!g.player(P0).hand.contains(&twin) && !g.player(P2).hand.contains(&reprieve), "both responses were cast");
    assert!(g.player(P1).hand.contains(&spell), "Reprieve returned the original");
    assert!(g.perm(original_target).on_bf && g.perm(copy_target).on_bf, "Twincast copied a departed spell");
}

#[test]
fn countered_taken_and_resolved_casts_return_the_right_boolean_and_owner_zone() {
    for answer in ["Counterspell", "Commandeer", "pass"] {
        let mut g = game();
        let c = hand(&mut g, P1, &["Demonic Tutor"])[0];
        if answer != "pass" {
            hand(&mut g, P0, &[answer]);
            pool(&mut g, P0, &[('U', 7)]);
            person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Demonic Tutor");
        }
        let resolved = cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
        assert_eq!(resolved, answer == "pass", "{answer}");
        assert!(g.player(P1).gy.contains(&c), "{answer}: owner");
        assert!(!g.player(P0).gy.contains(&c) && !g.player(P1).hand.contains(&c));
    }
}

#[test]
fn channel_cost_is_paid_once_and_the_card_is_discarded_before_priority() {
    struct Watch {
        card: CardId,
        windows: Mutex<usize>,
    }
    impl Human for Watch {
        fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
            if r.kind == "priority"
                && g.stack.last().is_some_and(|it| it.kind == StackKind::Ability && it.card == Some(self.card))
            {
                assert_eq!(g.player(P1).gy.iter().filter(|&&c| c == self.card).count(), 1);
                assert!(!g.player(P1).hand.contains(&self.card));
                assert_eq!(g.player(P1).spells_this_turn, 0);
                *self.windows.lock().unwrap() += 1;
            }
            Answer::Action(json!({"do":"pass"}))
        }
        fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
        fn autopass(&self) -> Option<&'static str> {
            Some("all")
        }
    }
    for (name, cost) in [("Boseiju, Who Endures", 2), ("Otawara, Soaring City", 4), ("Greater Tanuki", 3)] {
        let mut g = game();
        perm(&mut g, P0, "Rhystic Study");
        let c = hand(&mut g, P1, &[name])[0];
        lands(&mut g, P1, "Forest", if cost == 3 { 3 } else { 4 }, false);
        if cost != 3 {
            lands(&mut g, P1, "Island", 4, false);
        }
        let sources = g.player(P1).lands.clone();
        let h = Arc::new(Watch { card: c, windows: Mutex::new(0) });
        g.humans.add(P0, h.clone());
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let opt = f(&mut g, c, P1, Some(true)).unwrap().into_iter().next().unwrap();
        sim_core::ai::act::perform(&mut g, P1, opt.act.as_ref().unwrap()).unwrap();
        assert!(*h.windows.lock().unwrap() > 0, "{name}: no ability window");
        let paid = sources.iter().filter(|&&m| g.perm(m).tapped).count();
        assert_eq!(paid, cost, "{name}: payment counted more than once");
    }
}

const OWNED: [&str; 9] =
    ["arzakon", "captain_sisay", "jin_gitaxias", "lurrus", "mikaeus", "molecule_man", "noctis", "tymna_esior", "zirda"];

/// Same decks/seeds, with the already reported trigger-path difference normalized on both sides. The person is
/// seated at an eliminated seat: they take no turns or actions, so every actual play is still the same AI's.
#[test]
fn inactive_person_does_not_change_ai_games_with_the_same_trigger_path() {
    use sim_core::settings::{AiMode, Profile, Settings};
    let settings = Arc::new(Settings::new(Profile::Loose, AiMode::Adaptive, 1.0));
    let mut differences = vec![];
    let mut games = 0;
    for deck in decks().iter().filter(|d| OWNED.contains(&&*d.key) || d.tier.as_deref() == Some("t6")) {
        let tier_key = deck.tiers.first().map(String::as_str).or(deck.tier.as_deref()).unwrap();
        let mut keys = vec!["seph", &deck.key];
        keys.extend(tier(tier_key).into_iter().filter(|k| *k != &*deck.key).take(2));
        let seats: Vec<_> = keys.into_iter().map(seat_spec).collect();
        for seed in 1..=12 {
            let mut a = turn::setup_game(db(), registry(), settings.clone(), seed, &seats, true);
            a.player_mut(P0).alive = false;
            a.ttgt_full = true;
            a.force_stack_path = true;
            let mut b = a.clone();
            person(&mut b, P0, None, "");
            turn::run_rounds(&mut a, 25);
            turn::run_rounds(&mut b, 25);
            assert!(!a.stopped && !b.stopped, "{} seed {seed}: stopped", deck.key);
            if (a.rng.clone(), &a.players, &a.perms, a.winner) != (b.rng.clone(), &b.players, &b.perms, b.winner) {
                let al = a.log.as_ref().unwrap();
                let bl = b.log.as_ref().unwrap();
                let i = al.iter().zip(bl).position(|(x, y)| x != y).unwrap_or(al.len().min(bl.len()));
                differences.push(format!("{} seed {seed}, line {i}: {:?} / {:?}", deck.key, al.get(i), bl.get(i)));
            }
            games += 1;
        }
    }
    println!("AI parity: {games} paired games; {} differences", differences.len());
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

// ================================================================== second reviewer
/// the zones the real card c is in, one entry for each copy ("P1.gy")
fn zones_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for p in &g.players {
        let n = |zone: &[CardId]| zone.iter().filter(|&&x| x == c).count();
        let is_c = |m: PermId| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c);
        let bf = p.perms.iter().chain(&p.lands).filter(|&&m| is_c(m)).count();
        let exile = p.exile.iter().filter(|&&x| x == c).count();
        for (zone, n) in [("hand", n(&p.hand)), ("gy", n(&p.gy)), ("lib", n(&p.library)), ("exile", exile), ("bf", bf)]
        {
            v.extend((0..n).map(|_| format!("P{}.{zone}", p.id.0)));
        }
    }
    v
}

/// every nonland card of the nine owned decks and the cEDH decks
fn deck_spells() -> Vec<CardId> {
    let mut v: Vec<CardId> = vec![];
    for d in decks().iter().filter(|d| OWNED.contains(&&*d.key) || d.tier.as_deref() == Some("t6")) {
        v.extend(d.cards.iter().map(|n| &**n).chain([&*d.commander]).filter_map(|n| db().id(n)));
    }
    v.sort();
    v.dedup();
    v.retain(|&c| !db().get(c).land);
    v
}

/// a person at p who does `act` at the first priority where `on` is on top of the stack, and passes otherwise
fn person_on(g: &mut Game, p: PlayerId, act: Value, on: &str, words: &'static [&'static str]) -> Arc<ScriptHuman> {
    let (mut act, on, mut n) = (Some(act), on.to_string(), 0);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        n += 1;
        assert!(n < 400, "loop: {r:?}");
        if r.kind == "priority" {
            let top = r.data["stack"].as_array().and_then(|s| s.first());
            let now = top.is_some_and(|x| x["name"] == on.as_str());
            return Answer::Action(if now { act.take() } else { None }.unwrap_or(json!({"do":"pass"})));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|x| words.iter().any(|w| x.contains(w))).unwrap_or(0))
    }));
    h.set_autopass("respond");
    g.humans.add(p, h.clone());
    h
}

#[test]
#[ignore = "adv5: no stop on their own spell for Twincast or Flare of Duplication, open"]
fn a_persons_own_sorcery_stops_for_their_twincast() {
    for (name, mana) in [("Return the Favor", ('R', 4)), ("Twincast", ('U', 2)), ("Flare of Duplication", ('R', 3))] {
        let mut g = game();
        g.active = Some(P0);
        let c = hand(&mut g, P0, &["Demonic Tutor", name])[0];
        pool(&mut g, P0, &[mana]);
        let asked = person(&mut g, P0, None, "");
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
        assert!(*asked.lock().unwrap() > 0, "{name}: no priority on their own Demonic Tutor");
    }
}

#[test]
#[ignore = "adv5: Twincast and Flare reach only the top of the stack, open"]
fn twincast_copies_a_spell_below_a_trigger() {
    let mut g = game();
    let theirs = perm(&mut g, P1, "Sun Titan");
    let mine = perm(&mut g, P0, "Grave Titan");
    push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() }, false);
    // a trigger of P1's above it
    push(&mut g, P1, "Rhystic Study", Ctx::default(), false);
    let it = g.stack.last_mut().unwrap();
    (it.kind, it.generic) = (StackKind::Trigger, false);
    hand(&mut g, P0, &["Twincast"]);
    pool(&mut g, P0, &[('U', 2)]);
    let stop = human::can_respond(&g, P0);
    person(&mut g, P0, Some(json!({"do":"cast","card":0})), "Sun Titan");
    human::stack_priority(&mut g, P0).unwrap();
    assert_eq!(stop, !g.perm(theirs).on_bf, "stopped, and then the cast was refused");
    assert!(!g.perm(theirs).on_bf, "the spell below the trigger is a legal target");
}

#[test]
#[ignore = "adv5: Twincast and Flare are spent with nothing to copy, open"]
fn twincast_with_nothing_to_copy_is_refused_and_costs_nothing() {
    for name in ["Twincast", "Flare of Duplication"] {
        let mut g = game();
        g.active = Some(P0);
        let c = hand(&mut g, P0, &[name])[0];
        riches(&mut g, P0);
        let before = pool_total(&g, P0);
        seat(&mut g, P0, vec![]);
        let why = human::apply(&mut g, P0, &json!({"do":"cast","card":0})).unwrap();
        let after = (g.player(P0).hand.contains(&c), pool_total(&g, P0));
        assert_eq!(after, (true, before), "{name}: (in hand, mana): {why:?}");
    }
}

#[test]
#[ignore = "adv5: Abeyance does not stop an AI hand or graveyard ability, open"]
fn needle_and_abeyance_stop_every_use_that_is_an_ability_for_an_ai() {
    let mut bad = vec![];
    for (lock, name, zone) in [
        ("needle", "Boseiju, Who Endures", "hand"),
        ("needle", "Otawara, Soaring City", "hand"),
        ("needle", "Shark Typhoon", "hand"),
        ("needle", "Reassembling Skeleton", "gy"),
        ("abeyance", "Boseiju, Who Endures", "hand"),
        ("abeyance", "Otawara, Soaring City", "hand"),
        ("abeyance", "Reassembling Skeleton", "gy"),
    ] {
        let offered = |on: bool| {
            let mut g = game();
            g.active = Some(P0);
            perm(&mut g, P1, "Grave Titan");
            perm(&mut g, P1, "Rhystic Study");
            perm(&mut g, P0, "Carrion Feeder");
            let c = take(&mut g, P0, name);
            if zone == "gy" {
                g.player_mut(P0).gy.push(c)
            } else {
                g.player_mut(P0).hand.push(c)
            }
            riches(&mut g, P0);
            g.player_mut(P0).pool = Default::default();
            if on && lock == "needle" {
                let m = perm(&mut g, P1, "Pithing Needle");
                g.perm_mut(m).data.set(DataKey::Imprint, Val::Card(c));
            } else if on {
                let end = LockEnd::Turn(g.turn_stamp());
                g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::InstSorcAbilities, end });
                g.locks_used = true;
            }
            let s = brain::Situation::new(&g, P0);
            [Some(false), Some(true), None].into_iter().any(|post| {
                let o = brain::hook_options(&mut g, P0, &s, post).unwrap();
                o.iter().any(|x| x.label.contains(name.split([',', ' ']).next().unwrap()))
            })
        };
        assert!(offered(false), "{name}: setup");
        if offered(true) {
            bad.push(format!("{name} ({zone}) under {lock}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn a_needle_stops_the_ai_eiganjo_in_combat() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Eiganjo, Seat of the Empire"])[0];
    lands(&mut g, P0, "Plains", 3, false);
    let a = perm(&mut g, P1, "Serra Angel");
    let m = perm(&mut g, P1, "Pithing Needle");
    g.perm_mut(m).data.set(DataKey::Imprint, Val::Card(c));
    g.in_combat = vec![a];
    let f = g.registry.get(c).unwrap().hand_defend.unwrap();
    let (mut atk, mut assign) = (vec![a], vec![]);
    f(&mut g, c, P0, P1, &mut atk, &mut assign).unwrap();
    assert!(g.player(P0).hand.contains(&c), "Eiganjo was channelled though Pithing Needle names it");
}

#[test]
fn unearth_stays_at_sorcery_speed_when_the_card_could_be_cast_at_instant_speed() {
    let mut g = game();
    let c = take(&mut g, P0, "Reconstructed Thopter");
    g.player_mut(P0).gy.push(c);
    let q = perm(&mut g, P0, "High Fae Trickster");
    riches(&mut g, P0);
    seat(&mut g, P0, vec![]);
    assert!(g.perm(q).on_bf && alt::gy_alts(&mut g, P0, c).unwrap().is_empty(), "unearth in another player's turn");
    g.active = Some(P0);
    assert!(!alt::gy_alts(&mut g, P0, c).unwrap().is_empty(), "setup: offered in their own main phase");
}

#[test]
#[ignore = "adv5: card-type reads that miss artifact tokens, open"]
fn affinity_counts_artifact_creature_tokens_for_emry() {
    let price = |types: Vec<&'static str>| {
        let mut g = game();
        zones::make_tokens(&mut g, P0, zones::Tokens { types, ..zones::Tokens::new(2, 1) }).unwrap();
        let c = take(&mut g, P0, "Emry, Lurker of the Loch");
        sim_core::engine::mana::cost_of(&g, P0, c).0
    };
    assert_eq!((price(vec!["thopter"]), price(vec!["artifact", "thopter"])), (2, 0));
}

#[test]
#[ignore = "adv5: the batch pass ignores Treasures, open"]
fn a_new_treasure_between_two_copies_asks_again() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell", "Brainstorm"]);
    lands(&mut g, P0, "Island", 1, false);
    let asked = person(&mut g, P0, None, "");
    push(&mut g, P1, "Demonic Tutor", Ctx::default(), true);
    human::stack_priority(&mut g, P0).unwrap(); // passes on the Brainstorm they could cast
    g.stack.clear();
    g.player_mut(P0).treasures += 1;
    push(&mut g, P1, "Demonic Tutor", Ctx::default(), true);
    human::stack_priority(&mut g, P0).unwrap();
    assert_eq!(*asked.lock().unwrap(), 2, "Counterspell became castable and there was no stop");
}

#[test]
#[ignore = "adv5: Elk and Insect permanents keep their old card types, open"]
fn a_card_that_became_an_elk_or_insect_loses_its_other_types() {
    let mut g = game();
    let ring = perm(&mut g, P1, "Sol Ring");
    sim_core::impls::rules::transform_away(&mut g, ring, "elk").unwrap();
    // Darksteel Mutation: "is an Insect artifact creature", and loses all other card types
    let trawler = perm(&mut g, P1, "Grave Titan");
    sim_core::impls::rules::transform_away(&mut g, trawler, "mutate").unwrap();
    let art = |m| values::ptypes(&g, m).has(Types::ARTIFACT);
    assert_eq!((art(ring), art(trawler)), (false, true), "(Sol Ring as an Elk, a creature as an Insect)");
}

#[test]
#[ignore = "adv5: taken Victimize chooses its targets at resolution, open"]
fn a_person_who_commandeers_victimize_chooses_its_targets_once_and_before_the_next_priority() {
    let mut g = game();
    perm(&mut g, P0, "Goblin Guide");
    let mut original = vec![];
    for (p, names) in [(P1, ["Grave Titan", "Serra Angel"]), (P0, ["Sun Titan", "Inferno Titan"])] {
        for name in names {
            let c = take(&mut g, p, name);
            g.player_mut(p).gy.push(c);
            if p == P1 {
                original.push(c);
            }
        }
    }
    let c = hand(&mut g, P1, &["Victimize"])[0];
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    let h = person_on(&mut g, P0, json!({"do":"cast","card":0}), "Victimize", &["Sun Titan", "Inferno Titan"]);
    h.set_autopass("all");
    cast::cast_card(&mut g, P1, c, "hand", Ctx { cards: original, ..Ctx::default() }).unwrap();
    let asked: Vec<String> = h.asked().iter().map(|r| format!("{}: {}", r.kind, r.prompt)).collect();
    let last = asked.iter().rposition(|x| x.starts_with("priority") && x.contains("Victimize"));
    let late: Vec<&String> = asked.iter().skip(last.unwrap() + 1).filter(|x| x.contains("return which")).collect();
    assert!(late.is_empty(), "asked for targets as it resolves: {asked:#?}");
}

#[test]
#[ignore = "adv5: a free-cast permission outlives the cast, open"]
fn a_card_recast_from_exile_after_dissipate_needs_a_new_permission() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Grave Titan");
    let c = take(&mut g, P0, "Misdirection");
    g.player_mut(P0).exile.push(c);
    g.player_mut(P0).free_play.push(c);
    perm(&mut g, P1, "Sun Titan");
    person_on(&mut g, P0, json!({"do":"cast","zone":"ex","card":c.0}), "Swords to Plowshares", &["Sun Titan"]);
    hand(&mut g, P2, &["Dissipate"]);
    pool(&mut g, P2, &[('U', 3)]);
    person_on(&mut g, P2, json!({"do":"cast","card":0}), "Misdirection", &["Misdirection"]);
    let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    cast::cast_card(&mut g, P1, swords, "hand", Ctx { target: Some(mine), ..Ctx::default() }).unwrap();
    assert_eq!(zones_of(&g, c), ["P0.exile"], "Dissipate exiled it");
    assert!(sim_core::human::gaps_c::exile_permits(&g, P0, c).is_none(), "a new object: Urza's permission is gone");
}

#[test]
#[ignore = "adv5: a creature cast from another exile changes owner, open"]
fn another_players_creature_cast_free_from_exile_keeps_its_owner() {
    for name in ["Venser, Shaper Savant", "Dualcaster Mage"] {
        let mut g = game();
        let c = take(&mut g, P2, name);
        g.player_mut(P2).exile.push(c);
        g.player_mut(P0).free_play.push(c);
        person_on(
            &mut g,
            P0,
            json!({"do":"cast","zone":"ex","card":c.0}),
            "Demonic Tutor",
            &["Demonic Tutor", "spell"],
        );
        let t = hand(&mut g, P1, &["Demonic Tutor"])[0];
        cast::cast_card(&mut g, P1, t, "hand", Ctx::default()).unwrap();
        let m = perms_named(&g, P0, name);
        assert_eq!(m.len(), 1, "{name} entered: {:?}", zones_of(&g, c));
        zones::die(&mut g, m[0], "destroy").unwrap();
        assert_eq!(zones_of(&g, c), ["P2.gy"], "{name}: its owner's graveyard");
    }
}

/// every spell of the owned and cEDH decks, cast by an AI from hand: returned by a person, taken by a person, taken by
/// an AI. It ends in one zone, its owner's (or on the taker's side of the battlefield)
#[test]
fn every_deck_spell_returned_or_taken_ends_in_one_right_zone() {
    let (mut n, mut bad) = (0, vec![]);
    for c in deck_spells() {
        let name = db().get(c).name.to_string();
        // split second: nobody may answer; Mox Diamond: a test of its own
        if matches!(&*name, "Angel's Grace" | "Legolas's Quick Reflexes" | "Mox Diamond") {
            continue;
        }
        for answer in ["Reprieve", "Sink into Stupor // Soporific Springs", "Venser, Shaper Savant", "Commandeer", "ai"]
        {
            if db().id(answer) == Some(c) || (matches!(answer, "Commandeer" | "ai") && db().get(c).creature) {
                continue;
            }
            let mut g = game();
            let t = perm(&mut g, P1, "Serra Angel");
            perm(&mut g, P0, "Sun Titan");
            for p in &mut g.players {
                p.library.retain(|&x| x != c);
                p.hand.clear();
            }
            g.player_mut(P1).hand.push(c);
            if answer == "ai" {
                // an AI that takes it: the stack item changes hands as Commandeer resolves
                let it = stack::spell_item(&mut g, P1, c, Ctx { target: Some(t), ..Ctx::default() }, 5.0);
                let id = stack::push_item(&mut g, it);
                g.player_mut(P1).hand.clear();
                sim_core::impls::t6_counters::commandeer(&mut g, P2, id).unwrap();
                let it = g.stack.pop().unwrap();
                cast::resolve(&mut g, it.controller, c, &it.ctx, "hand").unwrap();
            } else {
                hand(&mut g, P0, &[answer]);
                pool(&mut g, P0, &[('W', 4), ('U', 9)]);
                person_on(&mut g, P0, json!({"do":"cast","card":0}), &name, &["spell", "return"]);
                cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
            }
            n += 1;
            let z = zones_of(&g, c);
            let perm_card = db().get(c).perm;
            let ok = match answer {
                "Commandeer" | "ai" => {
                    let taker = if answer == "ai" { "P2.bf" } else { "P0.bf" };
                    z.len() == 1 && (z[0].starts_with("P1.") && !z[0].ends_with("bf") || perm_card && z[0] == taker)
                }
                _ => z == ["P1.hand"],
            };
            if !ok {
                bad.push(format!("{name} / {answer}: {z:?}"));
            }
        }
    }
    assert!(n > 2500 && bad.is_empty(), "{} of {n}: {bad:#?}", bad.len());
}

/// asking what a person could do changes nothing, for every card of the decks in hand, graveyard and free exile
#[test]
fn no_readiness_probe_changes_the_game() {
    let mut bad = vec![];
    let mut n = 0;
    for c in deck_spells() {
        for zone in ["hand", "gy", "ex"] {
            let mut g = game();
            perm(&mut g, P1, "Grave Titan");
            perm(&mut g, P0, "Sun Titan");
            for p in &mut g.players {
                p.library.retain(|&x| x != c);
            }
            let pl = g.player_mut(P0);
            match zone {
                "hand" => pl.hand.push(c),
                "gy" => pl.gy.push(c),
                _ => {
                    pl.exile.push(c);
                    pl.free_play.push(c);
                }
            }
            riches(&mut g, P0);
            let t = perms_named(&g, P0, "Sun Titan")[0];
            push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(t), ..Ctx::default() }, false);
            let asked = person(&mut g, P0, None, "");
            let before = format!("{g:?}");
            human::can_act(&mut g, P0).unwrap();
            n += 1;
            if format!("{g:?}") != before || *asked.lock().unwrap() > 0 {
                bad.push(format!("{} ({zone})", db().get(c).name));
            }
        }
    }
    assert!(n > 1900 && bad.is_empty(), "of {n}: {bad:?}");
}

#[test]
#[ignore = "adv5: a taken Mox Diamond goes to the wrong graveyard, open"]
fn a_taken_mox_diamond_with_no_land_goes_to_its_owners_graveyard() {
    let mut g = game();
    g.player_mut(P2).hand.clear();
    let c = take(&mut g, P1, "Mox Diamond");
    cast::resolve(&mut g, P2, c, &Ctx { owner: Some(P1), ..Ctx::default() }, "hand").unwrap();
    assert_eq!(zones_of(&g, c), ["P1.gy"]);
}

/// one storm: the AI P0 and the person P2 both hold an answer
#[test]
fn an_ai_and_a_person_both_answer_a_batch_of_copies() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    lands(&mut g, P0, "Island", 2, false);
    hand(&mut g, P2, &["Counterspell"]);
    pool(&mut g, P2, &[('U', 2)]);
    let asked = person(&mut g, P2, None, "");
    for _ in 0..20 {
        let c = card(&g, "Grapeshot");
        cast::copy_spell(&mut g, P1, c, Some(&Ctx { face: Some(P0), ..Ctx::default() }), false).unwrap();
    }
    // the first copy, the AI's Counterspell, and the next copy (the stack changed in between)
    let n = *asked.lock().unwrap();
    assert!(g.player(P0).hand.is_empty() && g.player(P0).life == 40 - 19, "the AI countered one copy");
    assert!((1..=3).contains(&n), "asked {n} times for 20 equal copies");
}

/// Grapeshot copies take a person from 3 to 0: they are asked again before the copy that kills them
#[test]
#[ignore = "adv5: the batch pass ignores their life, open"]
fn a_person_is_asked_again_before_the_copy_that_kills_them() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 2)]);
    g.player_mut(P0).life = 3;
    let asked = person(&mut g, P0, None, "");
    let c = card(&g, "Grapeshot");
    let mut at = vec![];
    for _ in 0..3 {
        let life = g.player(P0).life;
        let before = *asked.lock().unwrap();
        cast::copy_spell(&mut g, P1, c, Some(&Ctx { face: Some(P0), ..Ctx::default() }), false).unwrap();
        at.push((life, *asked.lock().unwrap() - before));
    }
    assert!(at.last().is_some_and(|x| x.1 == 1), "(life, asked) per copy: {at:?}");
}

#[test]
fn a_person_counters_an_ai_channel_and_the_card_stays_discarded() {
    for (name, answer, mana) in [
        ("Otawara, Soaring City", "Louisoix's Sacrifice", 3),
        ("Boseiju, Who Endures", "Louisoix's Sacrifice", 3),
        ("Otawara, Soaring City", "Tishana's Tidebinder", 3),
        ("Boseiju, Who Endures", "Tishana's Tidebinder", 3),
    ] {
        let mut g = game();
        let target = perm(&mut g, P0, "Rhystic Study");
        let c = hand(&mut g, P1, &[name])[0];
        lands(&mut g, P1, "Forest", 3, false);
        lands(&mut g, P1, "Island", 4, false);
        hand(&mut g, P0, &[answer]);
        pool(&mut g, P0, &[('U', mana)]);
        person(&mut g, P0, Some(json!({"do":"cast","card":0})), name);
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let opt = f(&mut g, c, P1, Some(false)).unwrap().into_iter().next().unwrap();
        sim_core::ai::act::perform(&mut g, P1, opt.act.as_ref().unwrap()).unwrap();
        assert!(g.perm(target).on_bf, "{name} was countered by {answer}");
        let gy = |p: PlayerId| g.player(p).gy.iter().filter(|&&x| x == c).count();
        assert_eq!((gy(P1), g.player(P1).hand.contains(&c)), (1, false), "{name}: the discard was a cost");
    }
}
