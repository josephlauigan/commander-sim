//! Independent adversarial review of the last repair round (4eb597627..1c032b46a). Each test states the rule it wants;
//! an `ok_` test is a control or a suspicion that proved wrong.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, stack, tutors, values, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::rules;
use sim_core::state::{Ctx, Game, Step};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn seats(first: &str) -> Game {
    let mut g =
        table(&[first, "kraum-tymna-blue-breach-midrange", "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}

fn spell(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    stack::settle_stack(g).unwrap();
}

// ================================================================== Decimate, a target gone in response
/// Decimate is cast with its four targets; Q saves the creature with Unsummon. The three targets left are destroyed all
/// the same (CR 608.2b: a spell does as much as it can to the targets that are still legal).
#[test]
fn decimate_destroys_the_other_targets_when_one_left_in_response() {
    let mut g = seats("arzakon_retired");
    let ring = perm(&mut g, R, "Sol Ring");
    let study = perm(&mut g, R, "Rhystic Study");
    let titan = perm(&mut g, Q, "Inferno Titan");
    stack::settle_stack(&mut g).unwrap();
    let tomb = lands(&mut g, R, "Ancient Tomb", 1, false)[0];
    hand(&mut g, Q, &["Unsummon"]);
    g.player_mut(Q).pool.add('U', 1);
    let done = AtomicBool::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            if !done.swap(true, Ordering::SeqCst) {
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(r.choices.iter().position(|s| s.contains("Inferno Titan")).unwrap_or(0))
    }));
    g.humans.add(Q, h);
    spell(&mut g, P, "Decimate", Ctx::default());
    assert!(!on(&g, titan), "the setup: Unsummon was not cast\n{}", log(&g));
    assert!(
        !on(&g, ring) && !on(&g, study) && !g.player(R).lands.contains(&tomb),
        "the targets still there were spared\n{}",
        log(&g)
    );
}

// ================================================================== Razia inside another player's spell
/// Q's Pyrokinesis hits P's 2/2 and R's Hexing Squelcher (Q pays its ward). P's Razia answers. The ward Q paid is not
/// paid for P, who cannot pay it (2 life), so Razia aims at Q's own 1/1 and the 2/2 lives.
#[test]
fn razia_does_not_count_another_players_ward_payment_as_hers() {
    let mut g = seats("arzakon_retired");
    perm(&mut g, P, "Razia, Boros Archangel");
    let mine = token(&mut g, P, 2);
    let squelcher = perm(&mut g, R, "Hexing Squelcher"); // 2/2, ward: pay 2 life
    let open = token(&mut g, Q, 1);
    stack::settle_stack(&mut g).unwrap();
    g.player_mut(P).life = 2;
    g.active = Some(Q);
    spell(&mut g, Q, "Pyrokinesis", Ctx { target: Some(mine), ..Ctx::default() });
    assert!(!on(&g, squelcher), "the setup: both were to be hit\n{}", log(&g));
    assert!(on(&g, mine), "Razia named a ward she could not pay and saved nothing\n{}", log(&g));
    assert!(!on(&g, open), "redirected to the ward she cannot pay\n{}", log(&g));
}

/// control: Q's spell hits only P's 2/2, and Razia finds the 1/1
#[test]
fn ok_razia_alone_names_what_she_can_pay_for() {
    let mut g = seats("arzakon_retired");
    perm(&mut g, P, "Razia, Boros Archangel");
    let mine = token(&mut g, P, 2);
    let squelcher = perm(&mut g, R, "Hexing Squelcher");
    let open = token(&mut g, Q, 1);
    stack::settle_stack(&mut g).unwrap();
    g.player_mut(P).life = 2;
    sim_core::engine::removal::apply_removal(&mut g, Some(Q), mine, "dmg2", None).unwrap();
    assert!(on(&g, mine) && on(&g, squelcher) && !on(&g, open), "{}", log(&g));
}

// ================================================================== the worth of a card while tapped out
/// what the card is worth to a player with no mana left, with and without a ward somewhere on the table
fn worths(deck: &str, name: &str) -> (f64, f64) {
    let v = [false, true].map(|ward| {
        let mut g = seats(deck);
        perm(&mut g, R, "Sol Ring");
        perm(&mut g, R, "Rhystic Study");
        perm(&mut g, Q, "Inferno Titan");
        perm(&mut g, R, "Grave Titan");
        lands(&mut g, R, "Ancient Tomb", 1, false);
        if ward {
            perm(&mut g, Q, "Kappa Cannoneer");
        }
        stack::settle_stack(&mut g).unwrap();
        lands(&mut g, P, "Command Tower", 7, true);
        let c = hand(&mut g, P, &[name])[0];
        tutors::card_worth(&g, P, c, false)
    });
    (v[0], v[1])
}

/// One more opposing creature, with a ward nobody has to aim at, does not make the card worthless to a player who is
/// tapped out for now
#[test]
fn a_ward_on_the_table_does_not_make_a_card_worthless_while_tapped_out() {
    let mut bad = vec![];
    for (deck, name) in [
        ("lathril-golgari-elves", "Casualties of War"),
        ("stella-lee-quick-draw", "Baral's Expertise"),
        ("lathril-golgari-elves", "Decimate"),
        ("zurgo-mardu-surge", "Will of the Mardu"),
    ] {
        let (without, with) = worths(deck, name);
        if with < 0.75 * without {
            bad.push(format!("{name}: {without} without the ward, {with} with it"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Lathril has seven lands and casts Demonic Tutor. Casualties of War is worth the most of the two cards in the library,
/// and a warded creature it need not aim at changes nothing
#[test]
fn a_tutor_still_finds_casualties_of_war_with_a_ward_on_the_table() {
    for ward in [false, true] {
        let mut g = seats("lathril-golgari-elves");
        perm(&mut g, R, "Sol Ring");
        perm(&mut g, R, "Rhystic Study");
        perm(&mut g, Q, "Inferno Titan");
        perm(&mut g, R, "Grave Titan");
        lands(&mut g, R, "Ancient Tomb", 1, false);
        if ward {
            perm(&mut g, Q, "Kappa Cannoneer");
        }
        stack::settle_stack(&mut g).unwrap();
        let cas = card(&g, "Casualties of War");
        let filler = card(&g, "Divination");
        g.player_mut(P).library = vec![filler, cas, filler, filler];
        lands(&mut g, P, "Command Tower", 5, false);
        lands(&mut g, P, "Command Tower", 2, true); // spent on the tutor
        spell(&mut g, P, "Demonic Tutor", Ctx::default());
        assert!(g.player(P).hand.contains(&cas), "ward={ward}: {:?}\n{}", g.player(P).hand, log(&g));
    }
}

/// Lathril has four lands, Dark Ritual and Casualties of War: the Ritual makes the six mana. The AI wants the Ritual for
/// it, ward or no ward
#[test]
fn ok_a_ritual_is_still_wanted_for_casualties_of_war_with_a_ward_on_the_table() {
    for ward in [false, true] {
        let mut g = seats("lathril-golgari-elves");
        perm(&mut g, R, "Sol Ring");
        perm(&mut g, R, "Rhystic Study");
        perm(&mut g, Q, "Inferno Titan");
        perm(&mut g, R, "Grave Titan");
        if ward {
            perm(&mut g, Q, "Kappa Cannoneer");
        }
        stack::settle_stack(&mut g).unwrap();
        lands(&mut g, P, "Command Tower", 4, false);
        let c = hand(&mut g, P, &["Dark Ritual", "Casualties of War"])[0];
        let s = brain::Situation::new(&g, P);
        let u = brain::card_utility(&g, P, &s, c);
        assert!(u.is_some_and(|u| u > 3.0), "ward={ward}: Dark Ritual is worth {u:?}");
    }
}

// ================================================================== Auras and Oko in every order
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fx {
    Kasmina,
    Mutation,
    Kenrith,
    Oko,
}

fn put(g: &mut Game, fx: Fx, host: PermId) -> Option<PermId> {
    let (name, kind) = match fx {
        Fx::Kasmina => ("Kasmina's Transmutation", ""),
        Fx::Mutation => ("Darksteel Mutation", "mutate"),
        Fx::Kenrith => ("Kenrith's Transformation", "elk"),
        Fx::Oko => {
            rules::transform_away(g, host, intern("elk")).unwrap();
            return None;
        }
    };
    let c = take(g, P, name);
    let cd = g.db.get(c).name.clone();
    let a = g.new_perm(P, Some(c), intern(&cd), 0, 0);
    g.perm_mut(a).on_bf = true;
    g.player_mut(P).perms.push(a);
    if fx == Fx::Kasmina {
        sim_core::impls::zur::lock_attach(g, a, host).unwrap();
    } else {
        g.rem_src = Some(a);
        rules::transform_away(g, host, intern(kind)).unwrap();
        g.rem_src = None;
    }
    Some(a)
}

fn want(now: &[(Fx, bool)]) -> (i32, i32, bool, bool, bool) {
    let last = now.iter().rev().find(|x| x.1).map(|x| x.0);
    let (p, t) = match last {
        None => (4, 5),
        Some(Fx::Kasmina) => (1, 1),
        Some(Fx::Mutation) => (0, 1),
        Some(Fx::Kenrith | Fx::Oko) => (3, 3),
    };
    let indes = now.contains(&(Fx::Mutation, true));
    (p, t, last.is_none(), last.is_some(), indes)
}

#[test]
fn ok_auras_and_oko_in_every_order() {
    use Fx::*;
    let all = [Kasmina, Mutation, Kenrith, Oko];
    let mut bad = vec![];
    let mut runs = 0;
    for code in 0..4 * 4 * 4 {
        let seq = [all[code % 4], all[code / 4 % 4], all[code / 16]];
        if seq == [Mutation, Kenrith, Mutation] {
            continue; // the second Mutation, leaving after the first, leaves its indestructibility: so before this round
        }
        for perm3 in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let mut g = seats("arzakon_retired");
            let m = perm(&mut g, Q, "Exalted Angel");
            stack::settle_stack(&mut g).unwrap();
            let auras: Vec<Option<PermId>> = seq.iter().map(|&f| put(&mut g, f, m)).collect();
            let mut now: Vec<(Fx, bool)> = seq.iter().map(|&f| (f, true)).collect();
            for i in perm3 {
                let Some(a) = auras[i] else { continue };
                zones::die(&mut g, a, "destroy").unwrap();
                stack::settle_stack(&mut g).unwrap();
                now[i].1 = false;
                runs += 1;
                let x = g.perm(m);
                let got = (x.pow, x.tgh, x.fly, x.neutered, values::indestructible(&g, m));
                if got != want(&now) {
                    bad.push(format!("{now:?} (leaving {perm3:?}): {got:?}, want {:?}", want(&now)));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(runs > 700 && bad.is_empty(), "{runs} runs, {} bad\n{bad:#?}", bad.len());
}

/// the copies of the game that try a payment leave nothing behind: a game played again after others is the same game
#[test]
fn ok_same_seed_same_game() {
    let pod = ["stella-lee-quick-draw", "zurgo-mardu-surge", "lathril-golgari-elves", "atraxa-infect"];
    let end = |seed: u64| {
        let g = play(&pod, seed, true);
        g.log.unwrap().join("\n")
    };
    let first: Vec<String> = (1..=4).map(end).collect();
    for (i, a) in first.iter().enumerate().rev() {
        assert!(end(i as u64 + 1) == *a, "seed {} played differently the second time", i + 1);
    }
}
