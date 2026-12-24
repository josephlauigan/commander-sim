//! The fourth review of the copy-effect set (fix-copies5): the rows of its sweeps that adv_fix_copies4.rs does not
//! attack itself. A permanent an Aura makes a land is changed where it keeps its own state; a permanent is in the lists
//! its types say after any change of control; a card goes to and comes back from its owner's zones.

use sim_core::control::{Answer, Request};
use sim_core::engine::control::{Duration, gain_control, lists_of, return_borrowed};
use sim_core::engine::life::check_state;
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, stack, turn, ward, zones};
use sim_core::hooks::Action;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::collections::BTreeMap;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const ANGEL: &str = "Serra Angel";
const WARDED: &str = "Greenbelt Radical"; // 4/4, ward {2}
const SONG: &str = "Song of the Dryads";
const MOON: &str = "Imprisoned in the Moon";
const RITUAL: &str = "Culling Ritual";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

fn person(g: &mut Game, p: PlayerId, rules: &'static [(&'static str, &'static str)]) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        for (key, word) in rules {
            if r.prompt.contains(key)
                && let Some(i) = r.choices.iter().position(|c| c.contains(word))
            {
                return Answer::Pick(i);
            }
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h.set_autopass("all");
    h
}

fn cast_at(g: &mut Game, p: PlayerId, name: &str, t: Option<PermId>) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target: t, ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

/// P0 casts Song of the Dryads (or Imprisoned in the Moon) on t; returns the Aura
fn aura_on(g: &mut Game, name: &str, t: PermId) -> PermId {
    // (the Aura's host is chosen as it enters: a person picks it, so the test says which)
    let host: &'static str = Box::leak(g.perm(t).name.to_string().into_boxed_str());
    person(g, P0, Box::leak(Box::new([("enters: choose a target", host)])));
    let c = cast_at(g, P0, name, Some(t));
    g.humans = sim_core::control::Humans::none();
    let a = g.player(P0).perms.iter().copied().rfind(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(a).attached, Some(t), "{name} is on its host");
    a
}

// ------------------------------------------------------------------ a permanent that is a land now

/// an Aura's "is a land" is no land entering: nothing hears a landfall
#[test]
fn a_song_on_a_creature_is_no_landfall() {
    let mut g = game();
    perm(&mut g, P1, "Tireless Tracker");
    let t = perm(&mut g, P1, ANGEL);
    let n = g.player(P1).tokens_there().clues;
    aura_on(&mut g, SONG, t);
    check_state(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P1).tokens_there().clues, n, "nothing investigated");
}

/// a creature that is no creature now is paired with nothing (702.95e), and is not paired again when it is one
#[test]
fn a_song_ends_a_soulbond_pair() {
    let mut g = game();
    let a = perm(&mut g, P1, ANGEL);
    let b = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(a).data.set(DataKey::Soulbond, Val::Perm(b));
    g.perm_mut(b).data.set(DataKey::Soulbond, Val::Perm(a));
    let s = aura_on(&mut g, SONG, a);
    assert!(g.perm(b).data.get(DataKey::Soulbond).is_none(), "the other one is alone");
    zones::die(&mut g, s, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert!(g.perm(a).data.get(DataKey::Soulbond).is_none());
}

/// a delayed trigger that names the creature still acts on the permanent: it is the same object
#[test]
fn a_delayed_sacrifice_finds_the_creature_that_is_a_land_now() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    g.perm_mut(t).data.set(DataKey::EotSac, Val::Bool(true));
    let c = g.perm(t).card();
    aura_on(&mut g, SONG, t);
    turn::end_step(&mut g, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf && g.player(P1).gy.contains(&c), "sacrificed");
}

/// proliferate gives it another of the counters it kept: +1/+1 counters, and a planeswalker's loyalty
#[test]
fn proliferate_reaches_the_counters_a_land_kept() {
    let mut g = game();
    let t = perm(&mut g, P0, ANGEL);
    g.perm_mut(t).plus = 1;
    let w = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(w).loyalty = Some(3);
    let s = aura_on(&mut g, SONG, t);
    let s2 = aura_on(&mut g, SONG, w);
    sim_core::cardcode::proliferate_all(&mut g, P0).unwrap();
    zones::die(&mut g, s, "destroy").unwrap();
    zones::die(&mut g, s2, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert_eq!((g.perm(t).plus, g.perm(w).loyalty), (2, Some(4)));
}

/// a Saga an Aura made another land gets no lore counter and keeps those it had
#[test]
fn a_saga_that_is_a_forest_does_not_advance() {
    let mut g = game();
    let l = lands(&mut g, P0, "Urza's Saga", 1, false)[0];
    sim_core::cardcode::land_etb(&mut g, P0, l).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let lore = g.player(P0).sagas.clone();
    assert!(!lore.is_empty(), "it is a Saga");
    let s = aura_on(&mut g, SONG, l);
    for _ in 0..3 {
        turn::step_start(&mut g, P0).unwrap();
        sim_core::impls::common::saga_step(&mut g, P0).unwrap();
        stack::settle_stack(&mut g).unwrap();
    }
    assert!(g.perm(l).on_bf, "not sacrificed");
    zones::die(&mut g, s, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert_eq!(g.player(P0).sagas, lore, "where it was");
}

/// Portable Hole and the others say "until this leaves": it ends when the Hole leaves as a land
#[test]
fn a_hole_that_is_a_land_gives_back_what_it_held() {
    for name in ["Portable Hole", "Citizen's Arrest"] {
        let mut g = game();
        let t = perm(&mut g, P1, "Llanowar Elves");
        let c = g.perm(t).card();
        let h = cast_at(&mut g, P0, name, Some(t));
        assert!(g.player(P1).exile.contains(&c), "{name} exiled it");
        let h = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(h)).unwrap();
        aura_on(&mut g, SONG, h);
        assert!(g.player(P1).exile.contains(&c), "{name} is still there");
        zones::die(&mut g, h, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.player(P1).exile.contains(&c), "{name} left");
        assert!(g.player(P1).perms.iter().any(|&m| g.perm(m).cd == Some(c)), "{name}: it is back");
    }
}

/// an Aura's "is a Forest" is no copiable value (707.2): a copy of that permanent is what the card says
#[test]
fn a_copy_of_a_creature_that_is_a_forest_is_the_creature() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    aura_on(&mut g, SONG, t);
    let made = zones::token_copy_of(&mut g, P0, t, &[]).unwrap();
    assert_eq!(made.len(), 1);
    let m = made[0];
    assert!(g.is_creature(m) && g.perm(m).name == ANGEL && g.player(P0).perms.contains(&m));
    assert!(!g.player(P0).lands.contains(&m));
}

// ------------------------------------------------------------------ control, animated lands

fn zone_of(g: &Game, c: CardId, p: PlayerId) -> (usize, usize, usize) {
    let q = g.player(p);
    let n = |v: &[CardId]| v.iter().filter(|&&x| x == c).count();
    (n(&q.hand), n(&q.gy), q.exile.iter().filter(|&&x| x == c).count())
}

/// a creature standing in for a land is that land: what moves it moves the land's card
#[test]
fn an_animated_land_that_leaves_takes_its_card_along() {
    for (how, want) in [("bounce", (1, 0, 0)), ("exile", (0, 0, 1)), ("destroy", (0, 1, 0)), ("sac", (0, 1, 0))] {
        let mut g = game();
        let l = lands(&mut g, P1, "Mountain", 1, false)[0];
        let c = g.perm(l).card();
        let before = zone_of(&g, c, P1);
        let m = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
        match how {
            "bounce" => zones::bounce(&mut g, m).unwrap(),
            "exile" => zones::exile_perm(&mut g, m).unwrap(),
            _ => zones::die(&mut g, m, how).unwrap(),
        }
        let after = zone_of(&g, c, P1);
        assert_eq!((after.0 - before.0, after.1 - before.1, after.2 - before.2), want, "{how}: at once");
        sim_core::impls::lands::revert_animated(&mut g).unwrap();
        assert_eq!(zone_of(&g, c, P1), after, "{how}: and once");
    }
}

/// a stolen animated land stays with whoever controls it when it is a land again, and goes back when the theft ends
#[test]
fn a_stolen_animated_land_is_a_land_of_whoever_holds_it() {
    for dur in [Duration::Permanent, Duration::EndOfTurn] {
        let mut g = game();
        let l = lands(&mut g, P1, "Mountain", 1, false)[0];
        let m = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
        assert!(gain_control(&mut g, P0, m, dur));
        if dur == Duration::EndOfTurn {
            return_borrowed(&mut g, P0);
            assert_eq!(g.perm(m).owner, P1, "back before it stops being a creature");
        }
        let holder = g.perm(m).owner;
        sim_core::impls::lands::revert_animated(&mut g).unwrap();
        assert!(g.perm(l).on_bf && g.perm(l).owner == holder && g.player(holder).lands.contains(&l), "{dur:?}");
        assert_eq!(g.players.iter().flat_map(|q| q.lands.iter()).filter(|&&x| x == l).count(), 1);
    }
}

// ------------------------------------------------------------------ owners

/// Oath of Teferi's "return it at the beginning of the next end step" does not need the Oath
#[test]
fn oath_of_teferi_returns_its_card_after_it_left() {
    let mut g = game();
    let t = perm(&mut g, P0, "Solemn Simulacrum"); // (the Oath blinks what has an enter trigger)
    let c = g.perm(t).card();
    let oath = hand(&mut g, P0, &["Oath of Teferi"])[0];
    cast::cast_card(&mut g, P0, oath, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).exile.contains(&c), "waiting in exile");
    let o = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(oath)).unwrap();
    zones::die(&mut g, o, "destroy").unwrap();
    turn::end_step(&mut g, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.player(P0).exile.contains(&c));
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(c)));
}

/// Chaos Warp: the permanent's owner shuffles it away and reveals, whoever controls it
#[test]
fn chaos_warp_reveals_for_the_owner_of_a_stolen_permanent() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let c = g.perm(t).card();
    assert!(gain_control(&mut g, P2, t, Duration::Permanent));
    let marker = take(&mut g, P2, "Llanowar Elves");
    g.player_mut(P2).library.push(marker); // what the thief would reveal and get
    let sizes: Vec<usize> = g.players.iter().map(|q| q.library.len()).collect();
    cast_at(&mut g, P0, "Chaos Warp", Some(t));
    assert!(!g.perm(t).on_bf);
    let owner_has = g.player(P1).library.contains(&c) || g.player(P1).perms.iter().any(|&m| g.perm(m).cd == Some(c));
    assert!(owner_has, "it went to its owner's library (and may have come straight back)");
    assert_eq!(g.player(P2).library.len(), sizes[2], "the thief reveals nothing");
}

/// countered by ward, Chaos Warp does nothing at all: no card is revealed
#[test]
fn a_chaos_warp_countered_by_ward_reveals_nothing() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let h = person(&mut g, P0, &[("ward {", "no")]);
    g.player_mut(P0).pool.add('R', 1);
    g.player_mut(P0).pool.add('C', 4);
    let n = g.player(P1).library.len();
    let top = g.player(P1).library.last().copied();
    cast_at(&mut g, P0, "Chaos Warp", Some(t));
    assert!(h.asked().iter().any(|r| r.prompt.contains("ward {")));
    assert!(g.perm(t).on_bf);
    assert_eq!((g.player(P1).library.len(), g.player(P1).library.last().copied()), (n, top));
}

/// 702.103f: a bestowed Aura whose host leaves becomes a creature of the player who bestowed it, not of the host's
/// controller
#[test]
fn a_bestowed_spirit_on_a_stolen_host_stays_its_casters() {
    for aura in ["Indebted Spirit", "Eidolon of Countless Battles"] {
        let mut g = game();
        lands(&mut g, P0, "Plains", 4, false);
        let host = perm(&mut g, P0, "Cruel Celebrant");
        let c = hand(&mut g, P0, &[aura])[0];
        let f = g.registry.get(c).and_then(|i| i.hand_options).expect("hand options");
        let o = f(&mut g, c, P0, Some(false)).unwrap().pop().expect("bestow");
        match o.act.unwrap() {
            Action::Plan { f, arg } => assert!(f(&mut g, P0, arg).unwrap()),
            other => panic!("unexpected action {other:?}"),
        }
        assert!(gain_control(&mut g, P2, host, Duration::Permanent));
        zones::die(&mut g, host, "destroy").unwrap();
        let s = g.players[0].perms.iter().copied().find(|&m| g.perm(m).name == aura);
        let s = s.unwrap_or_else(|| panic!("{aura} is its caster's creature"));
        assert_eq!((g.perm(s).owner, g.perm(s).orig), (P0, P0), "{aura}");
    }
}

// ------------------------------------------------------------------ ward, nested

/// a spell asks once even when another spell targets the same permanent while it is being carried out
#[test]
fn a_second_object_in_between_does_not_make_the_first_ask_again() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let h = person(&mut g, P0, &[("ward {", "pay")]);
    let h2 = person(&mut g, P2, &[("ward {", "pay")]);
    g.player_mut(P0).mana.add(Kind::C, 4);
    g.player_mut(P2).mana.add(Kind::C, 4);
    g.as_new_object(|g| {
        assert!(ward::pay_ward(g, P0, t).unwrap());
        g.as_new_object(|g| assert!(ward::pay_ward(g, P2, t).unwrap()));
        assert!(ward::pay_ward(g, P0, t).unwrap());
    });
    let n = |h: &ScriptHuman| h.asked().iter().filter(|r| r.prompt.contains("ward {")).count();
    assert_eq!((n(&h), n(&h2)), (1, 1));
}

// ------------------------------------------------------------------ ward: the review's "not proven" and "read, not run"

const CUBE: &str = "Cosmic Cube"; // a noncreature artifact, ward {2}

/// seat P0 acts on the warded permanent `name` of P1's, paying ward and declining it. Each time it is asked once; the
/// effect happens exactly when it was paid
fn ward_row(
    row: &str,
    name: &'static str,
    picks: &'static [(&'static str, &'static str)],
    act: &dyn Fn(&mut Game, PermId),
    done: &dyn Fn(&Game, PermId) -> bool,
    bad: &mut Vec<String>,
) {
    for pay in [true, false] {
        let mut g = game();
        let t = perm(&mut g, P1, name);
        lands(&mut g, P0, "Command Tower", 2, false);
        for k in ['W', 'U', 'B', 'R', 'G'] {
            g.player_mut(P0).pool.add(k, 4);
        }
        let mut rules = vec![("ward {", if pay { "pay" } else { "no" })];
        rules.extend_from_slice(picks);
        rules.push(("", name));
        let h = person(&mut g, P0, Box::leak(rules.into_boxed_slice()));
        act(&mut g, t);
        stack::settle_stack(&mut g).unwrap();
        let asked: Vec<String> = h.asked().iter().filter(|r| r.kind != "priority").map(|r| r.prompt.clone()).collect();
        let n = asked.iter().filter(|x| x.contains("ward {")).count();
        if n != 1 || done(&g, t) != pay {
            for r in h.asked().iter().filter(|r| r.kind != "priority") {
                eprintln!("{row}: {} {:?}", r.prompt, r.choices);
            }
            bad.push(format!("{row}, pay {pay}: ward asked {n} times, done {}: {asked:?}", done(&g, t)));
        }
    }
}

fn gone(g: &Game, t: PermId) -> bool {
    !g.perm(t).on_bf
}

fn cast_it(g: &mut Game, name: &str) {
    let c = hand(g, P0, &[name])[0];
    let i = g.player(P0).hand.iter().position(|&x| x == c).unwrap();
    let why = sim_core::human::human::apply(g, P0, &serde_json::json!({"do": "cast", "card": i})).unwrap();
    if let Some(why) = why {
        eprintln!("{name}: {why}");
    }
}

fn use_it(g: &mut Game, m: PermId) {
    g.perm_mut(m).sick = false;
    let Some(i) = g.player(P0).perms.iter().position(|&x| x == m) else {
        return eprintln!("{} is not among P0's permanents", g.perm(m).name);
    };
    let why = sim_core::human::human::apply(g, P0, &serde_json::json!({"do": "use", "perm": i})).unwrap();
    if let Some(why) = why {
        eprintln!("{}: {why}", g.perm(m).name);
    }
}

fn channel(g: &mut Game, name: &str) {
    let c = hand(g, P0, &[name])[0];
    let alts = sim_core::human::alt::hand_alts(g, P0, c).unwrap();
    let (_, o) = alts.first().unwrap_or_else(|| panic!("{name}: nothing to channel"));
    sim_core::human::alt::run(g, P0, c, o).unwrap();
}

#[test]
fn a_person_pays_ward_from_the_hand() {
    let mut bad = vec![];
    for name in ["Boseiju, Who Endures", "Otawara, Soaring City"] {
        ward_row(name, CUBE, &[], &|g, _| channel(g, name), &gone, &mut bad);
    }
    // (Pyroblast and Red Elemental Blast: a person cannot cast them to destroy at all, see engine_audit_cedh)
    // (a person cannot cast March of Otherworldly Light at all: its optional cost is read as one that must be paid)
    // (a person cannot cast Ertai, the same gate as Pyroblast's: it enters some other way)
    let ertai = |g: &mut Game, _: PermId| {
        let c = hand(g, P0, &["Ertai Resurrected"])[0];
        g.player_mut(P0).hand.retain(|&x| x != c);
        zones::enter(g, P0, c, zones::Enter::default()).unwrap();
    };
    ward_row("Ertai Resurrected", WARDED, &[("", "estroy")], &ertai, &gone, &mut bad);
    let fighting = |name: &'static str| {
        move |g: &mut Game, t: PermId| {
            g.perm_mut(t).tgh = 3;
            g.in_combat = vec![t];
            cast_it(g, name);
        }
    };
    for name in ["Eiganjo, Seat of the Empire", "Razorgrass Ambush // Razorgrass Field"] {
        ward_row(name, WARDED, &[("which?", "cast ")], &fighting(name), &gone, &mut bad);
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_person_pays_ward_from_the_battlefield() {
    let mut bad = vec![];
    // (Elspeth, Storm Slayer's -3 is not offered to a person at all: practice_ability_probe lists it)
    let relic = |g: &mut Game, t: PermId| {
        let r = perm(g, P0, "Cryogen Relic");
        g.active = Some(P1); // (offered at instant speed, in another's turn)
        g.perm_mut(t).tapped = true;
        use_it(g, r);
    };
    let stunned = |g: &Game, t: PermId| g.perm(t).data.int(DataKey::Stun) > 0;
    ward_row("Cryogen Relic", WARDED, &[("", "stun")], &relic, &stunned, &mut bad);
    let ballista = |g: &mut Game, t: PermId| {
        g.perm_mut(t).tgh = 1;
        let c = hand(g, P0, &["Walking Ballista"])[0];
        g.player_mut(P0).hand.retain(|&x| x != c);
        let b = zones::enter(g, P0, c, zones::Enter { plus: 1, ..Default::default() }).unwrap();
        use_it(g, b);
    };
    ward_row("Walking Ballista", WARDED, &[("", "remove a +1/+1")], &ballista, &gone, &mut bad);
    let preston = |g: &mut Game, _: PermId| {
        let v = perm(g, P0, "Preston, the Vanisher");
        for _ in 0..5 {
            let x = token(g, P0, 1);
            g.perm_mut(x).tgh = 1;
            g.perm_mut(x).ttypes = vec![sim_core::sym::intern("illusion")];
        }
        use_it(g, v);
    };
    ward_row("Preston", WARDED, &[("", "Preston: sacrifice")], &preston, &gone, &mut bad);
    // triggers: the hook is what an attack or damage calls
    let attack = |name: &'static str| {
        move |g: &mut Game, _: PermId| {
            let a = perm(g, P0, name);
            let c = g.perm(a).card();
            g.player_mut(P0).tokens.put("Treasure", 4);
            let f = g.registry.get(c).and_then(|i| i.attack).unwrap();
            f(g, a, P0, &[a], P1).unwrap();
        }
    };
    ward_row("Glorybringer", WARDED, &[], &attack("Glorybringer"), &gone, &mut bad);
    ward_row("Smaug the Magnificent", WARDED, &[], &attack("Smaug the Magnificent"), &gone, &mut bad);
    let grenzo = |g: &mut Game, _: PermId| {
        let a = perm(g, P0, "Grenzo, Havoc Raiser");
        let c = g.perm(a).card();
        let f = g.registry.get(c).and_then(|i| i.combat_damage).unwrap();
        f(g, a, P0, a, P1, 3).unwrap();
    };
    let goaded = |g: &Game, t: PermId| sim_core::impls::t0_zurgo::goaded_by(g, t).is_some();
    ward_row("Grenzo", WARDED, &[], &grenzo, &goaded, &mut bad);
    // a creature that enters, a spell that is cast
    for name in ["Terror of the Peaks", "Dragon Tempest"] {
        let enters = |g: &mut Game, _: PermId| {
            perm(g, P0, name);
            cast_it(g, "Ancient Copper Dragon");
        };
        let hurt = move |g: &Game, t: PermId| !g.perm(t).on_bf;
        ward_row(
            name,
            WARDED,
            &[],
            &|g, t| {
                g.perm_mut(t).tgh = 1;
                enters(g, t);
            },
            &hurt,
            &mut bad,
        );
    }
    let horror = |g: &mut Game, _: PermId| {
        perm(g, P0, "Hullbreaker Horror");
        cast_it(g, "Sol Ring");
    };
    ward_row("Hullbreaker Horror", WARDED, &[("", "eturn target nonland")], &horror, &gone, &mut bad);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// the first ability p's permanent m offers its AI whose label holds `key`, taken
fn ai_ability(g: &mut Game, m: PermId, key: &str, post: Option<bool>) {
    let c = g.perm(m).card();
    let f = g.registry.get(c).and_then(|i| i.options).unwrap();
    let opts = f(g, m, P0, post).unwrap();
    let o = opts.into_iter().find(|o| o.label.contains(key));
    match o.and_then(|o| o.act) {
        Some(Action::Ability { src, f, arg }) => assert!(f(g, src, P0, arg).unwrap()),
        _ => eprintln!("{}: its AI offers no '{key}'", g.perm(m).name),
    }
}

/// the AI's side of the review's rows that were read and not run: the warded creature is affected exactly when the AI
/// could pay the ward
#[test]
fn the_ai_pays_ward_or_the_effect_fails() {
    let mut bad = vec![];
    // (row, the land, how many the ability itself costs, the action, the effect)
    type Act = Box<dyn Fn(&mut Game, PermId)>;
    type Done = fn(&Game, PermId) -> bool;
    let attack = |name: &'static str| -> Act {
        Box::new(move |g, t| {
            let a = perm(g, P0, name);
            let c = g.perm(a).card();
            if name.starts_with("Smaug") {
                // one Treasure: 1 damage, and not enough to pay the ward with
                g.player_mut(P0).tokens.put("Treasure", 1);
                g.perm_mut(t).tgh = 1;
            }
            let f = g.registry.get(c).and_then(|i| i.attack).unwrap();
            f(g, a, P0, &[a], P1).unwrap();
        })
    };
    let answer = |name: &'static str| -> Act {
        Box::new(move |g, t| {
            (g.perm_mut(t).tgh, g.perm_mut(t).pow) = (3, 8); // (worth a card to the AI)
            let c = hand(g, P0, &[name])[0];
            let f = g.registry.get(c).and_then(|i| i.hand_defend).unwrap();
            f(g, c, P0, P1, &mut vec![t], &mut vec![]).unwrap();
        })
    };
    let enters = |name: &'static str| -> Act {
        Box::new(move |g, t| {
            g.perm_mut(t).tgh = 1;
            perm(g, P0, name);
            let c = hand(g, P0, &["Ancient Copper Dragon"])[0];
            cast::cast_card(g, P0, c, "hand", Ctx::default()).unwrap();
        })
    };
    let grenzo: Act = Box::new(|g, _| {
        let a = perm(g, P0, "Grenzo, Havoc Raiser");
        let c = g.perm(a).card();
        let f = g.registry.get(c).and_then(|i| i.combat_damage).unwrap();
        f(g, a, P0, a, P1, 3).unwrap();
    });
    let horror: Act = Box::new(|g, _| {
        perm(g, P0, "Hullbreaker Horror");
        let c = hand(g, P0, &["Sol Ring"])[0];
        cast::cast_card(g, P0, c, "hand", Ctx::default()).unwrap();
    });
    let relic: Act = Box::new(|g, t| {
        let r = perm(g, P0, "Cryogen Relic");
        g.active = Some(P1);
        g.perm_mut(t).tapped = true;
        ai_ability(g, r, "stun", None);
    });
    let preston: Act = Box::new(|g, _| {
        let v = perm(g, P0, "Preston, the Vanisher");
        for _ in 0..5 {
            let x = token(g, P0, 1);
            g.perm_mut(x).ttypes = vec![sim_core::sym::intern("illusion")];
        }
        ai_ability(g, v, "", None);
    });
    let ballista: Act = Box::new(|g, t| {
        (g.perm_mut(t).tgh, g.perm_mut(t).pow) = (1, 8);
        let c = hand(g, P0, &["Walking Ballista"])[0];
        g.player_mut(P0).hand.retain(|&x| x != c);
        let b = zones::enter(g, P0, c, zones::Enter { plus: 2, ..Default::default() }).unwrap();
        ai_ability(g, b, "", Some(false));
    });
    let goaded: Done = |g, t| sim_core::impls::t0_zurgo::goaded_by(g, t).is_some();
    let stunned: Done = |g, t| g.perm(t).data.int(DataKey::Stun) > 0;
    let rows: Vec<(&str, &str, usize, Act, Done)> = vec![
        ("Glorybringer", "Mountain", 0, attack("Glorybringer"), gone),
        ("Smaug", "Mountain", 0, attack("Smaug the Magnificent"), gone),
        ("Grenzo", "Mountain", 0, grenzo, goaded),
        ("Terror of the Peaks", "Mountain", 0, enters("Terror of the Peaks"), gone),
        ("Dragon Tempest", "Mountain", 0, enters("Dragon Tempest"), gone),
        ("Hullbreaker Horror", "Island", 0, horror, gone),
        ("Cryogen Relic", "Island", 2, relic, stunned),
        ("Preston", "Plains", 2, preston, gone),
        ("Walking Ballista", "Plains", 0, ballista, gone),
        ("Eiganjo", "Plains", 3, answer("Eiganjo, Seat of the Empire"), gone),
        ("Razorgrass Ambush", "Plains", 2, answer("Razorgrass Ambush // Razorgrass Field"), gone),
    ];
    for (row, land, cost, act, done) in rows {
        for pay in [true, false] {
            let mut g = game();
            let t = perm(&mut g, P1, WARDED);
            lands(&mut g, P0, land, cost + if pay { 2 } else { 0 }, false);
            act(&mut g, t);
            stack::settle_stack(&mut g).unwrap();
            if done(&g, t) != pay {
                bad.push(format!("{row}: could pay {pay}, done {}", done(&g, t)));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ------------------------------------------------------------------ Culling Ritual

/// tokens, Treasures and permanents of mana value 2 or less of every player are destroyed; lands and the rest are not;
/// the caster gets one mana for each
#[test]
fn culling_ritual_counts_what_it_destroys() {
    for human in [false, true] {
        let mut g = game();
        let elf = perm(&mut g, P0, "Llanowar Elves");
        let ring = perm(&mut g, P1, "Sol Ring");
        let t = token(&mut g, P2, 5);
        let big = perm(&mut g, P1, ANGEL);
        let land = lands(&mut g, P1, "Forest", 1, false)[0];
        g.player_mut(P2).tokens.put("Treasure", 2);
        let h = human.then(|| person(&mut g, P0, &[("Culling Ritual: add", "1 {B}")]));
        let c = hand(&mut g, P0, &[RITUAL])[0];
        let resolve = g.registry.get(c).and_then(|i| i.resolve);
        assert!(resolve.is_none(), "it is a wipe by its tag");
        lands(&mut g, P0, "Command Tower", 4, false);
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        for m in [elf, ring, t] {
            assert!(!g.perm(m).on_bf, "human {human}: {}", g.perm(m).name);
        }
        assert!(g.perm(big).on_bf && g.perm(land).on_bf && g.player(P2).tokens_there().treasures == 0);
        assert_eq!(g.player(P0).mana.total(), 5, "human {human}: elf, ring, token, two Treasures");
        if let Some(h) = h {
            assert!(h.asked().iter().any(|r| r.prompt.starts_with("Culling Ritual: add") && r.choices.len() == 6));
        }
    }
}

/// the AI casts it by its wipe rule: when the opponents lose clearly more than it does
#[test]
fn the_ai_weighs_culling_ritual_as_a_wipe() {
    let mut g = game();
    for _ in 0..3 {
        perm(&mut g, P1, "Llanowar Elves");
    }
    perm(&mut g, P0, "Llanowar Elves");
    let (theirs, mine, _) = sim_core::ai::decks::wipe_eval(&g, P0, "cull");
    assert!(theirs > mine && mine > 0.0, "{theirs} against {mine}");
}

// ------------------------------------------------------------------ Speed, Young Avenger

/// "whenever you cast a noncreature spell, you may pay {1}": the chosen creature with haste is blocked only by haste
#[test]
fn speed_makes_a_hasty_creature_harder_to_block() {
    for human in [false, true] {
        let mut g = game();
        let speed = perm(&mut g, P0, "Speed, Young Avenger");
        g.perm_mut(speed).sick = false;
        let wall = perm(&mut g, P1, ANGEL);
        let h = human.then(|| person(&mut g, P0, &[("Speed: which", "Speed")]));
        lands(&mut g, P0, "Command Tower", 4, false);
        g.player_mut(P0).pool.add('C', 2); // (a person pays from the pool)
        cast_at(&mut g, P0, "Sol Ring", None);
        assert!(!sim_core::engine::combat::can_block(&g, wall, speed), "human {human}");
        if let Some(h) = h {
            assert!(h.asked().iter().any(|r| r.prompt.starts_with("Speed: which")));
        }
    }
}

// ------------------------------------------------------------------ random sequences

/// every card is in one place
fn cards_everywhere(g: &Game) -> BTreeMap<u16, usize> {
    let mut all = BTreeMap::new();
    let mut add = |c: CardId| *all.entry(c.0).or_insert(0) += 1;
    for q in &g.players {
        for &c in q.hand.iter().chain(&q.library).chain(&q.gy).chain(q.exile.iter()) {
            add(c);
        }
        for &m in q.perms.iter().chain(&q.lands) {
            if !g.perm(m).token {
                add(g.perm(m).real_card());
            }
        }
    }
    for &(_, _, l) in &g.animated {
        if !g.perm(l).token {
            add(g.perm(l).real_card());
        }
    }
    all
}

/// each permanent is in the lists its types say, once, of the seat that controls it, with a hook exactly when live
fn consistent(g: &Game) -> Result<(), String> {
    for q in &g.players {
        for &m in q.perms.iter().chain(&q.lands) {
            let x = g.perm(m);
            let n = |v: &[PermId]| v.iter().filter(|&&y| y == m).count();
            let (perms, lands) = lists_of(g, m);
            if !x.on_bf || x.owner != q.id {
                return Err(format!("{} is listed, gone or under the wrong seat", x.name));
            }
            if (n(&q.perms), n(&q.lands)) != (usize::from(perms), usize::from(lands)) {
                let card = x.cd.map(|c| g.db.get(c).name.to_string());
                return Err(format!(
                    "{} is in perms {} and in lands {} times ({card:?}, token {}, aura land {}, stand {:?}, {:?})",
                    x.name,
                    n(&q.perms),
                    n(&q.lands),
                    x.token,
                    x.land_was.is_some(),
                    x.data.get(DataKey::Land),
                    x.ttypes
                ));
            }
            // (the test's own reading of the types, so `lists_of` is not the only judge)
            if zones::stands_for(g, m).is_none() && !x.token && lands != g.db.get(x.card()).land {
                return Err(format!("{}: in lands {lands}", x.name));
            }
            let made = g.land_auras.iter().any(|&(a, h, _)| h == m && g.perm(a).on_bf && g.perm(a).land_was.is_none());
            if x.land_was.is_some() != made {
                return Err(format!("{}: a land by an Aura {}, on it {made}", x.name, x.land_was.is_some()));
            }
            let hooks = g.hooks.iter().filter(|&&y| y == m).count();
            if x.land_was.is_some() && hooks > 0 || hooks > 1 {
                return Err(format!("{} has {hooks} hooks", x.name));
            }
        }
    }
    for &(_, m, l) in &g.animated {
        if g.perm(l).on_bf || !g.perm(m).token {
            return Err(format!("{} is parked and on the battlefield", g.perm(l).name));
        }
    }
    Ok(())
}

#[test]
fn random_control_animation_and_copy_sequences_stay_consistent() {
    let pool = [ANGEL, "Llanowar Elves", "Sol Ring", "Cosmic Cube", "Liliana of the Veil", "Skullclamp"];
    for seed in 0..600u64 {
        let mut g = game();
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut roll = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        for p in [P0, P1, P2] {
            lands(&mut g, p, "Mountain", 2, false);
            for _ in 0..2 {
                let name = pool[roll(pool.len())];
                perm(&mut g, p, name);
            }
        }
        let mut trail: Vec<String> = vec![];
        for step in 0..30 {
            let all: Vec<PermId> = g.players.iter().flat_map(|q| q.perms.iter().chain(&q.lands).copied()).collect();
            if all.is_empty() {
                break;
            }
            let t = all[roll(all.len())];
            let p = [P0, P1, P2][roll(3)];
            let before = cards_everywhere(&g);
            let mut made = None;
            let op = roll(12);
            trail.push(format!("{step}: op {op} on {} by seat {}", g.perm(t).name, p.0));
            match op {
                0 | 1 => {
                    let name = if roll(2) == 0 { SONG } else { MOON };
                    // (the Moon enchants a creature, land or planeswalker)
                    let c = g.db.id(name).unwrap();
                    let fits = name == SONG || g.is_creature(t) || lists_of(&g, t).1 || g.perm(t).loyalty.is_some();
                    if fits && g.perm(t).owner != p {
                        let c2 = hand(&mut g, p, &[name])[0];
                        assert_eq!(c, c2);
                        g.player_mut(p).mana.add(Kind::C, 6);
                        made = Some(c);
                        cast::cast_card(&mut g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
                        stack::settle_stack(&mut g).unwrap();
                    }
                }
                2..=4 => {
                    let owner = g.perm(t).owner;
                    let land = lists_of(&g, t) == (false, true) && !g.perm(t).token; // (a land leaves by its own path)
                    let to = [zones::Zone::Gy, zones::Zone::Hand, zones::Zone::Exile][op - 2];
                    match op {
                        _ if land => {
                            turn::remove_land(&mut g, owner, t, Some(to));
                        }
                        2 => zones::die(&mut g, t, "destroy").unwrap(),
                        3 => zones::bounce(&mut g, t).unwrap(),
                        _ => zones::exile_perm(&mut g, t).unwrap(),
                    }
                }
                5 => {
                    gain_control(&mut g, p, t, Duration::EndOfTurn);
                }
                6 => {
                    gain_control(&mut g, p, t, Duration::Permanent);
                }
                7 => {
                    let mine = g.player(p).perms.clone();
                    if !mine.is_empty() {
                        let anchor = mine[roll(mine.len())];
                        gain_control(&mut g, p, t, Duration::WhileControls(anchor));
                    }
                }
                8 => {
                    let ls: Vec<PermId> = g
                        .player(p)
                        .lands
                        .iter()
                        .copied()
                        .filter(|&l| g.perm(l).land_was.is_none() && !g.is_creature(l))
                        .collect();
                    if !ls.is_empty() {
                        let l = ls[roll(ls.len())];
                        sim_core::impls::lands::animate(&mut g, p, l, 2, 2, &[], false);
                    }
                }
                9 => {
                    let holder = [P0, P1, P2][roll(3)];
                    return_borrowed(&mut g, holder);
                }
                10 => turn::step_start(&mut g, p).unwrap(),
                _ => {
                    zones::token_copy_of(&mut g, p, t, &[]).unwrap();
                }
            }
            stack::settle_stack(&mut g).unwrap();
            check_state(&mut g).unwrap();
            stack::settle_stack(&mut g).unwrap();
            consistent(&g).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{}", trail.join("\n")));
            // a turn start draws nothing and no card is made or lost: only the Aura just cast joins the game
            let mut after = cards_everywhere(&g);
            if let Some(c) = made
                && let Some(n) = after.get_mut(&c.0)
            {
                *n -= 1;
                if *n == 0 {
                    after.remove(&c.0);
                }
            }
            assert_eq!(after, before, "seed {seed}: a card was lost or doubled\n{}", trail.join("\n"));
        }
    }
}
