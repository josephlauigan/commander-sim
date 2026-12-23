//! Fifth adversarial round on copies.
use sim_core::control::{Answer, Request};
use sim_core::engine::control::{Duration, gain_control, return_borrowed};
use sim_core::engine::life::check_state;
use sim_core::engine::pool::Kind;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{cast, stack, turn, ward, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const ANGEL: &str = "Serra Angel";
const WARDED: &str = "Greenbelt Radical";
const SONG: &str = "Song of the Dryads";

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

fn song_on(g: &mut Game, t: PermId) -> PermId {
    let host: &'static str = Box::leak(g.perm(t).name.to_string().into_boxed_str());
    person(g, P0, Box::leak(Box::new([("enters: choose a target", host)])));
    let c = cast_at(g, P0, SONG, Some(t));
    g.humans = sim_core::control::Humans::none();
    let a = g.player(P0).perms.iter().copied().rfind(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert!(g.perm(a).attached.is_some());
    a
}

/// 702.26: an animated land under Teferi's Protection phases in again at its controller's untap step
#[test]
#[ignore = "adv5: an animated land that phased out never phases in (new), open"]
fn an_animated_land_that_phased_out_comes_back() {
    let mut g = game();
    let l = lands(&mut g, P1, "Mountain", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
    zones::teferis_protection(&mut g, P1);
    assert!(g.perm(m).phased);
    for p in [P2, P0, P1] {
        sim_core::impls::lands::revert_animated(&mut g).unwrap();
        turn::step_start(&mut g, p).unwrap();
    }
    assert!(g.perm(l).on_bf && g.player(P1).lands.contains(&l), "it is a land again");
    assert!(!g.perm(l).phased, "phased in at P1's untap step");
    assert!(sim_core::engine::mana::can_pay(&mut g, P1, 0, "R", false), "and it taps for mana");
}

#[test]
#[ignore = "adv5: Culling Ritual misses Blood and the Incubator (new card), open"]
fn culling_ritual_destroys_blood_and_the_incubator() {
    let mut g = game();
    g.player_mut(P1).bloods = 2;
    lands(&mut g, P0, "Command Tower", 4, false);
    cast_at(&mut g, P0, "Culling Ritual", None);
    assert_eq!((g.player(P1).bloods, g.player(P0).mana.total()), (0, 2), "two Blood tokens: mana value 0");
}

#[test]
#[ignore = "adv5: Culling Ritual destroys phased-out Treasures (new), open"]
fn culling_ritual_does_not_reach_phased_out_treasures() {
    let mut g = game();
    g.player_mut(P1).treasures = 3;
    zones::teferis_protection(&mut g, P1);
    lands(&mut g, P0, "Command Tower", 4, false);
    cast_at(&mut g, P0, "Culling Ritual", None);
    assert_eq!((g.player(P1).treasures, g.player(P0).mana.total()), (3, 0), "phased out: treated as not there");
}

/// a copy until end of turn whose enter trigger exiled "until this leaves": the permanent still holds the card when it is
/// itself again, and gives it back when it leaves
#[test]
#[ignore = "adv5: an exile made while a copy never ends, open"]
fn a_cursed_mirror_that_exiled_as_a_copy_gives_back_when_it_leaves() {
    for name in ["Werefox Bodyguard", "Fiend Hunter", "Banisher Priest", "Skyclave Apparition"] {
        let mut g = game();
        if g.db.id(name).is_none() {
            continue;
        }
        lands(&mut g, P0, "Command Tower", 8, false);
        let c = hand(&mut g, P1, &[name])[0];
        g.player_mut(P1).hand.clear();
        zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let t = perm(&mut g, P1, "Llanowar Elves");
        let tc = g.perm(t).card();
        person(&mut g, P0, Box::leak(Box::new([("copy", name), ("", "Llanowar")])));
        let k = cast_at(&mut g, P0, "Cursed Mirror", None);
        g.humans = sim_core::control::Humans::none();
        let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).real_card() == k).unwrap();
        if !g.player(P1).exile.contains(&tc) {
            continue;
        }
        sim_core::impls::t0_stella::mirror_revert(&mut g);
        zones::die(&mut g, m, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.player(P1).exile.contains(&tc), "{name}: it left");
    }
}

fn kill(g: &mut Game, p: PlayerId) {
    g.player_mut(p).life = 0;
    check_state(g).unwrap();
    assert!(!g.player(p).alive);
}

/// 800.4a: a player leaves: what they owned leaves with them
#[test]
#[ignore = "adv5: 800.4a, a stolen permanent of a dead owner stays, open"]
fn a_dead_players_permanents_leave_whoever_holds_them() {
    for dur in [Duration::Permanent, Duration::EndOfTurn] {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        gain_control(&mut g, P0, t, dur);
        kill(&mut g, P1);
        turn::end_step(&mut g, P0).unwrap();
        return_borrowed(&mut g, P0);
        assert!(!g.perm(t).on_bf && !g.player(P0).perms.contains(&t), "{dur:?}");
    }
}

/// 800.4a: effects that give the player who left control of something end
#[test]
#[ignore = "adv5: 800.4a, what a dead player stole is lost to its owner, open"]
fn a_dead_thief_gives_back() {
    let mut bad = vec![];
    for dur in [Duration::Permanent, Duration::EndOfTurn] {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        gain_control(&mut g, P2, t, dur);
        kill(&mut g, P2);
        if !(g.perm(t).on_bf && g.player(P1).perms.contains(&t)) {
            bad.push(format!("{dur:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn a_dead_players_song_lets_go() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    song_on(&mut g, t);
    kill(&mut g, P0);
    check_state(&mut g).unwrap();
    assert!(g.is_creature(t) && g.player(P1).perms.contains(&t), "the Aura left the game");
}

#[test]
#[ignore = "adv5: 800.4a, what a dead player exiled until it leaves stays exiled, open"]
fn a_dead_players_hole_gives_back() {
    for name in ["Portable Hole", "Banishing Light"] {
        let mut g = game();
        let t = perm(&mut g, P1, "Llanowar Elves");
        let c = g.perm(t).card();
        cast_at(&mut g, P0, name, Some(t));
        assert!(g.player(P1).exile.contains(&c), "{name} exiled it");
        kill(&mut g, P0);
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.player(P1).exile.contains(&c), "{name}");
    }
}

/// a stolen permanent that is a land dies with its thief's seat
#[test]
#[ignore = "adv5: 800.4a, a dead player keeps their lands list, open"]
fn a_dead_player_keeps_no_land() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    gain_control(&mut g, P2, t, Duration::Permanent);
    song_on(&mut g, t);
    kill(&mut g, P2);
    check_state(&mut g).unwrap();
    assert!(
        g.player(P1).lands.contains(&t) || g.player(P1).perms.contains(&t),
        "back to its owner: owner {:?} on {}",
        g.perm(t).owner,
        g.perm(t).on_bf
    );
}

/// Song on an animated land borrowed until end of turn: it goes back at the end of the turn all the same
#[test]
#[ignore = "adv5: a borrowed animated land under a Song is kept (new), open"]
fn a_borrowed_animated_land_under_a_song_goes_back() {
    let mut g = game();
    let l = lands(&mut g, P1, "Mountain", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
    gain_control(&mut g, P0, m, Duration::EndOfTurn);
    song_on(&mut g, m);
    return_borrowed(&mut g, P0);
    assert_eq!(g.perm(l).owner, P1);
}

/// the same for "for as long as you control the anchor"
#[test]
#[ignore = "adv5: a linked animated land under a Song is kept (new), open"]
fn a_linked_animated_land_under_a_song_goes_back() {
    let mut g = game();
    let l = lands(&mut g, P1, "Mountain", 1, false)[0];
    let anchor = perm(&mut g, P0, "Sol Ring");
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
    gain_control(&mut g, P0, m, Duration::WhileControls(anchor));
    song_on(&mut g, m);
    zones::die(&mut g, anchor, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert_eq!(g.perm(l).owner, P1);
}

/// the cards of removal that say "exile" or "return" on a creature standing in for a land
#[test]
fn removal_of_an_animated_land_moves_the_card_where_the_card_says() {
    let mut bad = vec![];
    for (name, want) in [
        ("Swords to Plowshares", "exile"),
        ("Path to Exile", "exile"),
        ("Cyclonic Rift", "hand"),
        ("Into the Roil", "hand"),
        ("Snapback", "hand"),
        ("Chaos Warp", "library"),
        ("Unsubstantiate", "hand"),
        ("Terminate", "gy"),
        ("Fatal Push", "gy"),
    ] {
        let mut g = game();
        if g.db.id(name).is_none() {
            continue;
        }
        let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
        let c = g.perm(l).card();
        let m = sim_core::impls::lands::animate(&mut g, P1, l, 2, 2, &[], false);
        lands(&mut g, P0, "Command Tower", 6, false);
        cast_at(&mut g, P0, name, Some(m));
        if g.perm(m).on_bf {
            continue;
        }
        sim_core::impls::lands::revert_animated(&mut g).unwrap();
        let q = g.player(P1);
        let at = if q.exile.contains(&c) {
            "exile"
        } else if q.hand.contains(&c) {
            "hand"
        } else if q.gy.contains(&c) {
            "gy"
        } else if q.library.contains(&c) {
            "library"
        } else {
            "nowhere"
        };
        if at != want
            && !(want == "library" && g.players.iter().any(|q| q.lands.iter().any(|&x| g.perm(x).cd == Some(c))))
        {
            bad.push(format!("{name}: {at}, not {want}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ rows the report marks "no own test"

fn die_song(g: &mut Game, s: PermId) {
    zones::die(g, s, "destroy").unwrap();
    check_state(g).unwrap();
    stack::settle_stack(g).unwrap();
}

/// frozen before it is a Forest or while it is one: it stays tapped through one untap step of its controller
#[test]
fn a_freeze_counts_down_on_a_host() {
    for before in [true, false] {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        g.perm_mut(t).tapped = true;
        if before {
            g.perm_mut(t).data.set(DataKey::Frozen, Val::Int(1));
        }
        let s = song_on(&mut g, t);
        if !before {
            g.perm_mut(t).data.set(DataKey::Frozen, Val::Int(1));
        }
        turn::step_start(&mut g, P1).unwrap();
        assert!(g.perm(t).tapped, "before {before}: held");
        die_song(&mut g, s);
        assert!(g.perm(t).tapped);
        turn::step_start(&mut g, P1).unwrap();
        assert!(!g.perm(t).tapped, "before {before}: once only");
    }
}

/// every end-step hook marked `end_step_delayed`: the permanent an Aura made a land goes where the delayed trigger says
#[test]
fn delayed_end_steps_reach_a_host() {
    let mut bad = vec![];
    for (name, key, want) in [
        ("Reconstructed Thopter", DataKey::Unearth, "exile"),
        ("Archfiend of Sorrows", DataKey::Unearth, "exile"),
        ("Fallaji Dragon Engine", DataKey::Unearth, "exile"),
        ("Cityscape Leveler", DataKey::Unearth, "exile"),
        ("Ragavan, Nimble Pilferer", DataKey::Dash, "hand"),
        ("Jaxis, the Troublemaker", DataKey::Blitz, "gy"),
        ("Susurian Voidborn", DataKey::Warp, "exile"),
        ("Perigee Beckoner", DataKey::Warp, "exile"),
        ("All-Fates Stalker", DataKey::Warp, "exile"),
        ("Weftstalker Ardent", DataKey::Warp, "hand"),
        ("Exalted Sunborn", DataKey::Warp, "exile"),
    ] {
        let mut g = game();
        if g.db.id(name).is_none() {
            continue;
        }
        let c = hand(&mut g, P1, &[name])[0];
        g.player_mut(P1).hand.clear();
        let t = zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if !g.registry.get(c).is_some_and(|i| i.end_step.is_some()) {
            continue;
        }
        g.perm_mut(t).data.set(key, Val::Bool(true));
        song_on(&mut g, t);
        let h0 = g.player(P1).hand.len();
        turn::end_step(&mut g, P1).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let q = g.player(P1);
        let at = if g.perm(t).on_bf {
            "battlefield"
        } else if q.exile.contains(&c) {
            "exile"
        } else if q.hand.contains(&c) {
            "hand"
        } else if q.gy.contains(&c) {
            "gy"
        } else {
            "?"
        };
        let _ = h0;
        if at != want {
            bad.push(format!("{name}: {at}, not {want}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Rionya's delayed exile does not need Rionya to be a creature, or there at all
#[test]
#[ignore = "adv5: Rionya's delayed exile is skipped while she is a land, open"]
fn rionyas_tokens_are_exiled_while_she_is_a_land() {
    let mut g = game();
    if g.db.id("Rionya, Fire Dancer").is_none() {
        return;
    }
    let r = perm(&mut g, P1, "Rionya, Fire Dancer");
    let t = token(&mut g, P1, 3);
    g.perm_mut(t).data.set(DataKey::Rionya, Val::Bool(true));
    song_on(&mut g, r);
    turn::end_step(&mut g, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf);
}

/// Ray of Command: tapped as it goes back, though it is a Forest by then
#[test]
fn tap_on_return_reaches_a_host() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    gain_control(&mut g, P2, t, Duration::EndOfTurn);
    g.perm_mut(t).data.set(DataKey::TapOnReturn, Val::Bool(true));
    let s = song_on(&mut g, t);
    return_borrowed(&mut g, P2);
    assert!(g.perm(t).owner == P1 && g.perm(t).tapped);
    die_song(&mut g, s);
    assert!(g.perm(t).tapped && g.player(P1).perms.contains(&t));
}

/// a deathtouch until end of turn ends while the creature is a land
#[test]
fn a_granted_deathtouch_ends_on_a_host() {
    for kw in ["kaya_dt", "odric_dt"] {
        let mut g = game();
        let o = if kw == "odric_dt" { Some(perm(&mut g, P1, "Odric, Lunarch Marshal")) } else { None };
        let t = perm(&mut g, P1, ANGEL);
        g.perm_mut(t).dt = true;
        g.perm_mut(t).eot_kw.push(kw);
        let s = song_on(&mut g, t);
        turn::end_step(&mut g, P1).unwrap();
        turn::step_start(&mut g, P2).unwrap();
        die_song(&mut g, s);
        assert!(!g.perm(t).dt, "{kw}");
        // and with Odric himself the land
        if let Some(o) = o {
            g.perm_mut(t).dt = true;
            g.perm_mut(t).eot_kw.push(kw);
            song_on(&mut g, o);
            turn::end_step(&mut g, P1).unwrap();
            assert!(!g.perm(t).dt, "{kw}: Odric is a Forest");
        }
    }
}

/// "for as long as you control Kyodai": it is the same permanent, still controlled
#[test]
#[ignore = "adv5: Kyodai's grant stops while he is a land, open"]
fn kyodais_grant_lasts_while_he_is_a_land() {
    let mut g = game();
    let e = perm(&mut g, P1, "Sol Ring");
    let k = perm(&mut g, P1, "Kyodai, Soul of Kamigawa");
    stack::settle_stack(&mut g).unwrap();
    let ind = |g: &Game| sim_core::engine::values::indestructible(g, e);
    if !ind(&g) {
        return;
    }
    song_on(&mut g, k);
    assert!(ind(&g), "Kyodai is a Forest, and still P1's");
}

/// a Forest under a Song that phases out phases in with its Aura
#[test]
#[ignore = "adv5: a phased-out host does not phase in, open"]
fn a_phased_host_phases_in() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    song_on(&mut g, t);
    g.perm_mut(t).phased = true;
    turn::step_start(&mut g, P1).unwrap();
    assert!(!g.perm(t).phased);
}

// ------------------------------------------------------------------ copies

/// 707.2: the "until end of turn" of Cursed Mirror's effect is no copiable value
#[test]
fn a_token_copy_of_a_temporary_copy_stays() {
    let mut g = game();
    lands(&mut g, P0, "Command Tower", 8, false);
    perm(&mut g, P1, ANGEL);
    let k = cast_at(&mut g, P0, "Cursed Mirror", None);
    let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).real_card() == k).unwrap();
    assert_eq!(g.perm(m).name, ANGEL);
    let n = zones::token_copy_of(&mut g, P0, m, &[]).unwrap()[0];
    assert_eq!(g.perm(n).name, ANGEL);
    turn::step_start(&mut g, P1).unwrap();
    assert_eq!((g.perm(m).name, g.perm(n).name), ("Cursed Mirror", ANGEL));
}

/// a temporary copy that ends under a Song, and the Song after it: the permanent is its own card
#[test]
#[ignore = "adv5: a Mirage Mirror that copied a land under a Song stays a land, open"]
fn a_mirage_copy_of_a_land_under_a_song_is_the_mirror_again() {
    let mut g = game();
    let m = perm(&mut g, P1, "Mirage Mirror");
    let l = lands(&mut g, P0, "Mountain", 1, false)[0];
    let c = g.perm(m).card();
    let lc = g.perm(l).card();
    sim_core::impls::t6_green2::land_becomes_copy(&mut g, P1, m, lc, DataKey::HallCopy);
    assert!(g.player(P1).lands.contains(&m), "a copy of a Mountain");
    let s = song_on(&mut g, m);
    turn::step_start(&mut g, P0).unwrap();
    die_song(&mut g, s);
    assert_eq!((g.perm(m).card(), g.player(P1).perms.contains(&m), g.player(P1).lands.contains(&m)), (c, true, false));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.player(P1).gy.contains(&c));
}

/// two legends of one name: a Forest is not legendary; when it is itself again the legend rule applies
#[test]
fn the_legend_rule_waits_for_the_song_to_leave() {
    let mut g = game();
    let a = perm(&mut g, P1, "Captain Sisay");
    let s = song_on(&mut g, a);
    let c = g.perm(a).real_card();
    let b = zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    check_state(&mut g).unwrap();
    assert!(g.perm(a).on_bf && g.perm(b).on_bf);
    die_song(&mut g, s);
    assert_eq!([a, b].iter().filter(|&&m| g.perm(m).on_bf).count(), 1);
}

/// a copy takes neither counters nor until-end-of-turn changes nor what an Aura gives (707.2)
#[test]
fn a_copy_takes_no_counters() {
    let mut g = game();
    let a = perm(&mut g, P1, ANGEL);
    g.perm_mut(a).plus = 3;
    g.perm_mut(a).eot_pt = (2, 2);
    g.perm_mut(a).tapped = true;
    let n = zones::token_copy_of(&mut g, P0, a, &[]).unwrap()[0];
    assert_eq!((epow(&g, n), etgh(&g, n), g.perm(n).tapped), (4, 4, false));
    song_on(&mut g, a);
    let n = zones::token_copy_of(&mut g, P0, a, &[]).unwrap()[0];
    assert_eq!((epow(&g, n), etgh(&g, n)), (4, 4));
}

// ------------------------------------------------------------------ ward

fn asks(h: &ScriptHuman) -> usize {
    h.asked().iter().filter(|r| r.prompt.contains("ward {")).count()
}

/// one object that eight others interrupt still remembers; so does one that nine do
#[test]
#[ignore = "adv5: the ninth nested object makes the first ask again, open"]
fn a_ninth_object_forgets_the_first() {
    for n in [7u32, 9] {
        let mut g = game();
        let t = perm(&mut g, P1, WARDED);
        let h = person(&mut g, P0, &[("ward {", "pay")]);
        g.player_mut(P0).mana.add(Kind::C, 60);
        g.as_new_object(|g| {
            assert!(ward::pay_ward(g, P0, t).unwrap());
            for _ in 0..n {
                g.as_new_object(|g| assert!(ward::pay_ward(g, P0, t).unwrap()));
            }
            assert!(ward::pay_ward(g, P0, t).unwrap());
        });
        assert_eq!(asks(&h), n as usize + 1, "{n} in between");
    }
}

/// a creature that lost its abilities has no ward
#[test]
#[ignore = "adv5: a creature without abilities still has ward, open"]
fn a_creature_without_abilities_has_no_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    lands(&mut g, P0, "Command Tower", 2, false);
    cast_at(&mut g, P0, "Darksteel Mutation", Some(t));
    if !g.perm(t).neutered {
        lands(&mut g, P0, "Command Tower", 4, false);
        cast_at(&mut g, P0, "Darksteel Mutation", Some(t));
    }
    assert!(g.perm(t).neutered, "mutated");
    let h = person(&mut g, P2, &[("ward {", "pay")]);
    g.as_new_object(|g| assert!(ward::pay_ward(g, P2, t).unwrap()));
    assert_eq!(asks(&h), 0);
}
/// a Forest has no ward either, and has it again afterwards
#[test]
fn a_host_has_no_ward_until_the_song_leaves() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    lands(&mut g, P0, "Command Tower", 5, false);
    let s = song_on(&mut g, t);
    assert!(!ward::has_ward(&g, t));
    die_song(&mut g, s);
    assert!(ward::has_ward(&g, t));
}
/// two triggers that go on the stack together are two abilities: each asks
#[test]
fn two_triggers_on_one_creature_ask_twice() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    g.perm_mut(t).tgh = 9;
    for _ in 0..2 {
        perm(&mut g, P0, "Terror of the Peaks");
    }
    let h = person(&mut g, P0, &[("ward {", "pay"), ("", WARDED)]);
    g.player_mut(P0).mana.add(Kind::C, 8);
    let c = hand(&mut g, P0, &[ANGEL])[0];
    g.player_mut(P0).hand.clear();
    zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(asks(&h), 2);
}

// ------------------------------------------------------------------ random sequences, invariants of this reviewer

/// where each of a player's own cards is: (hand + library + graveyard + exile + command zone, battlefield)
fn whereabouts(g: &Game, c: CardId, o: PlayerId) -> (usize, usize) {
    let n = |v: &[CardId]| v.iter().filter(|&&x| x == c).count();
    let q = g.player(o);
    let off = n(&q.hand)
        + n(&q.library)
        + n(&q.gy)
        + q.exile.iter().filter(|&&x| x == c).count()
        + usize::from(q.is_commander(c) && (if c == q.cmd { q.cmd_in_zone } else { false }));
    let parked: Vec<PermId> = g.animated.iter().map(|a| a.2).collect();
    let on = (0..g.perms.len())
        .map(|i| PermId(i as u32))
        .filter(|&m| {
            let x = g.perm(m);
            !x.token && x.orig == o && (x.on_bf || parked.contains(&m)) && x.cd.is_some() && x.real_card() == c
        })
        .count();
    (off, on)
}

/// what must hold after any event; `dead`: seats that left
fn invariants(g: &Game) -> Result<(), String> {
    for i in 0..g.perms.len() {
        let m = PermId(i as u32);
        let x = g.perm(m);
        let places: Vec<(u8, &str)> = g
            .players
            .iter()
            .flat_map(|q| {
                let a = q.perms.iter().filter(|&&y| y == m).map(|_| (q.id.0, "perms"));
                let b = q.lands.iter().filter(|&&y| y == m).map(|_| (q.id.0, "lands"));
                a.chain(b).collect::<Vec<_>>()
            })
            .collect();
        if !x.on_bf {
            if !places.is_empty() && g.player(x.owner).alive {
                return Err(format!("{} #{i} is gone and listed {places:?}", x.name));
            }
            continue;
        }
        if !g.player(x.owner).alive {
            continue;
        }
        // exactly one list, that of its controller (a creature token that is a land has two)
        let creature = g.is_creature(m);
        let land = x.cd.is_some_and(|c| g.db.get(c).land);
        let want: Vec<(u8, &str)> = if land && x.token && creature {
            vec![(x.owner.0, "perms"), (x.owner.0, "lands")]
        } else if land {
            vec![(x.owner.0, "lands")]
        } else {
            vec![(x.owner.0, "perms")]
        };
        if places != want {
            return Err(format!("{} #{i} is in {places:?}, not {want:?}", x.name));
        }
        // what is attached is attached to something there, and not to itself
        if let Some(h) = x.attached
            && !x.phased
            && (h == m || !g.perm(h).on_bf)
        {
            let y = g.perm(h);
            return Err(format!(
                "{} #{i} (seat {} owner {} listed aura {}) is on {} #{} which is gone (seat {} owner {} land {} token {} phased {} animated {:?})",
                x.name,
                x.owner.0,
                x.orig.0,
                g.auras.contains(&m),
                y.name,
                h.0,
                y.owner.0,
                y.orig.0,
                y.land_was.is_some(),
                y.token,
                y.phased,
                g.animated
            ));
        }
        // a live hook for a card with code and abilities, none for what is a Forest
        if let Some(c) = x.cd {
            let live = !x.neutered && x.land_was.is_none() && g.registry.get(c).is_some_and(|i| i.live());
            let n = g.hooks.iter().filter(|&&y| y == m).count();
            if n != usize::from(live) && !land {
                return Err(format!("{} #{i}: {n} hooks, live {live}", x.name));
            }
        }
        // no state of the creature shows through the Forest
        if x.land_was.is_some() && (creature || x.loyalty.is_some() || x.attached.is_some() || x.neutered) {
            return Err(format!("{} #{i}: a Forest with a creature's state", x.name));
        }
        if x.land_was.is_none()
            && x.before_copy.is_none()
            && x.phys.is_some()
            && !x.token
            && x.exc == Default::default()
            && x.phys != x.cd
            && x.cd.is_some_and(|c| &*g.db.get(c).name == "Forest")
        {
            return Err(format!("{} #{i}: a Forest left behind", x.name));
        }
    }
    for q in g.players.iter().filter(|q| q.alive) {
        for &b in &q.borrowed {
            if !g.perm(b).on_bf && !g.animated.iter().any(|a| a.1 == b || a.2 == b) {
                continue;
            }
        }
    }
    Ok(())
}

#[test]
fn random_events_keep_every_permanent_in_order() {
    random_events(false);
}

#[test]
#[ignore = "adv5: an Aura stays on a permanent that left with its owner, open"]
fn random_events_with_a_death_keep_every_permanent_in_order() {
    random_events(true);
}

fn random_events(deaths: bool) {
    let pool = [
        ANGEL,
        "Llanowar Elves",
        "Sol Ring",
        WARDED,
        "Liliana of the Veil",
        "Skullclamp",
        "Solemn Simulacrum",
        "Portable Hole",
        "Mirage Mirror",
        "Oblivion Ring",
        "Captain Sisay",
    ];
    let mut failed = vec![];
    for seed in 0..1500u64 {
        let mut g = game();
        let mut x = (seed + 77).wrapping_mul(0xD134_2543_DE82_EF95) | 1;
        let mut roll = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ((x >> 11) % n as u64) as usize
        };
        let mut cards: Vec<(CardId, PlayerId)> = vec![];
        let seats = [P0, P1, P2];
        for p in seats {
            lands(&mut g, p, "Mutavault", 1, false);
            lands(&mut g, p, "Mountain", 1, false);
            for _ in 0..3 {
                let name = pool[roll(pool.len())];
                let c = g.db.id(name).unwrap();
                if cards.iter().any(|e| e.0 == c) || g.player(p).library.contains(&c) {
                    continue;
                }
                perm(&mut g, p, name);
                cards.push((c, p));
            }
        }
        stack::settle_stack(&mut g).unwrap();
        let mut trail: Vec<String> = vec![];
        for step in 0..40 {
            let all: Vec<PermId> =
                g.players.iter().filter(|q| q.alive).flat_map(|q| q.perms.iter().chain(&q.lands).copied()).collect();
            if all.is_empty() || g.over {
                break;
            }
            let t = all[roll(all.len())];
            let p = seats[roll(3)];
            if !g.player(p).alive {
                continue;
            }
            let op = roll(if deaths { 17 } else { 16 });
            trail.push(format!("{step}: op {op} on {} #{} by {}", g.perm(t).name, t.0, p.0));
            let land = g.player(g.perm(t).owner).lands.contains(&t) && !g.perm(t).token;
            let owner = g.perm(t).owner;
            let leave = |g: &mut Game, z: zones::Zone| {
                if land {
                    turn::remove_land(g, owner, t, Some(z));
                    return;
                }
                match z {
                    zones::Zone::Gy => zones::die(g, t, "destroy").unwrap(),
                    zones::Zone::Hand => zones::bounce(g, t).unwrap(),
                    _ => zones::exile_perm(g, t).unwrap(),
                }
            };
            match op {
                0 | 1 | 2 => {
                    let name = if op == 2 { "Imprisoned in the Moon" } else { SONG };
                    let c = g.db.id(name).unwrap();
                    if g.perm(t).owner != p
                        && (op != 2 || g.is_creature(t) || land || g.perm(t).loyalty.is_some())
                        && !g.perm(t).phased
                    {
                        g.player_mut(p).hand.push(c);
                        g.player_mut(p).mana.add(Kind::C, 8);
                        cast::cast_card(&mut g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
                    }
                }
                3 => leave(&mut g, zones::Zone::Gy),
                4 => leave(&mut g, zones::Zone::Hand),
                5 => leave(&mut g, zones::Zone::Exile),
                6 => {
                    gain_control(&mut g, p, t, Duration::EndOfTurn);
                }
                7 => {
                    gain_control(&mut g, p, t, Duration::Permanent);
                }
                8 => {
                    let mine = g.player(p).perms.clone();
                    if !mine.is_empty() {
                        let a = mine[roll(mine.len())];
                        gain_control(&mut g, p, t, Duration::WhileControls(a));
                    }
                }
                9 => {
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
                10 => {
                    turn::end_step(&mut g, p).unwrap();
                    return_borrowed(&mut g, p);
                }
                11 | 12 => {
                    sim_core::impls::lands::revert_animated(&mut g).unwrap();
                    turn::step_start(&mut g, p).unwrap();
                }
                13 => {
                    zones::token_copy_of(&mut g, p, t, &[]).unwrap();
                }
                14 => {
                    if !land {
                        g.perm_mut(t).phased = true;
                        sim_core::engine::control::end_links(&mut g);
                    }
                }
                15 => {
                    sim_core::impls::t2::blink(&mut g, p, t).unwrap();
                }
                _ => {
                    if step > 25 && g.players.iter().filter(|q| q.alive).count() == 3 {
                        g.player_mut(p).life = 0;
                    }
                }
            }
            stack::settle_stack(&mut g).unwrap();
            check_state(&mut g).unwrap();
            stack::settle_stack(&mut g).unwrap();
            if let Err(e) = invariants(&g) {
                failed.push(format!(
                    "seed {seed}: {e}\n   {}",
                    trail.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n   ")
                ));
                break;
            }
            let mut lost = None;
            for &(c, o) in &cards {
                if !g.player(o).alive {
                    continue;
                }
                let (off, on) = whereabouts(&g, c, o);
                let held_dead = g.players.iter().any(|q| !q.alive);
                if off + on != 1 && !held_dead {
                    lost = Some(format!(
                        "seed {seed}: {} of seat {} is in {off}+{on} places\n   {}",
                        g.db.get(c).name,
                        o.0,
                        trail.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n   ")
                    ));
                }
            }
            if let Some(l) = lost {
                failed.push(l);
                break;
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of 1500 seeds:\n{}",
        failed.len(),
        failed.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 800.4a, 704.5m: a Song on a permanent that left the game with its owner falls off
#[test]
fn an_aura_on_a_dead_players_permanent_falls() {
    let mut bad = vec![];
    for (what, stolen) in [("a host", false), ("a stolen host", true)] {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        let a = song_on(&mut g, t);
        if stolen {
            gain_control(&mut g, P2, t, Duration::Permanent);
        }
        kill(&mut g, if stolen { P2 } else { P1 });
        check_state(&mut g).unwrap();
        if g.perm(a).on_bf && !g.perm(t).on_bf {
            bad.push(what);
        }
    }
    let mut g = game();
    let l = lands(&mut g, P1, "Mountain", 1, false)[0];
    let a = song_on(&mut g, l);
    kill(&mut g, P1);
    check_state(&mut g).unwrap();
    if g.perm(a).on_bf && !g.perm(l).on_bf {
        bad.push("a land");
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ item 7: cards marked "Full"

fn cast_from_hand(g: &mut Game, name: &str) -> (i32, usize) {
    let (life, n) = (g.player(P0).life, g.player(P0).hand.len());
    cast_at(g, P0, name, None);
    (g.player(P0).life - life, g.player(P0).hand.len() - n)
}

/// "You draw two cards and lose 2 life."
#[test]
#[ignore = "adv5: Full, but Night's Whisper costs no life, open"]
fn nights_whisper_costs_two_life() {
    let mut g = game();
    g.player_mut(P0).mana.add(Kind::B, 2);
    assert_eq!(cast_from_hand(&mut g, "Night's Whisper"), (-2, 2));
}

/// "{T}, Sacrifice this land: Add {C}{C}": two mana from it cost the land
#[test]
#[ignore = "adv5: Full, but Crystal Vein makes two mana every turn, open"]
fn crystal_vein_is_sacrificed_for_two_mana() {
    let mut g = game();
    let l = lands(&mut g, P0, "Crystal Vein", 1, false)[0];
    let paid = sim_core::engine::mana::pay(&mut g, P0, 2, "", false).unwrap();
    assert!(!paid || !g.perm(l).on_bf, "two mana, and the Vein is still there");
}

/// "{1}, {T}: Add {W}{U}": alone it makes nothing
#[test]
#[ignore = "adv5: Full, but two filter lands need no mana, open"]
fn a_filter_land_needs_the_one() {
    let mut bad = vec![];
    for name in ["Skycloud Expanse", "Shadowblood Ridge"] {
        let mut g = game();
        lands(&mut g, P0, name, 1, false);
        if sim_core::engine::mana::can_pay(&g, P0, 1, "", false) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// "{3}, {T}: Add {B} for each basic Swamp you control"; else {C}
#[test]
#[ignore = "adv5: Full, but Cabal Stronghold is a Swamp, open"]
fn cabal_stronghold_makes_black_only_for_three() {
    let mut g = game();
    lands(&mut g, P0, "Cabal Stronghold", 1, false);
    assert!(!sim_core::engine::mana::can_pay(&g, P0, 0, "B", false));
}

/// "Activate only if you control ...": the second colour
#[test]
#[ignore = "adv5: Full, but the condition or cost of the second colour is not read, open"]
fn a_conditional_land_needs_its_condition() {
    let mut bad = vec![];
    for (name, pip) in [
        ("Nimbus Maze", "W"),
        ("Nimbus Maze", "U"),
        ("Tainted Peak", "R"),
        ("Tainted Peak", "B"),
        ("Blazemire Verge", "R"),
        ("Hushwood Verge", "W"),
        ("Flooded Grove", "U"),
        ("Graven Cairns", "B"),
    ] {
        let mut g = game();
        lands(&mut g, P0, name, 1, false);
        if sim_core::engine::mana::can_pay(&g, P0, 0, pip, false) {
            bad.push(format!("{name}: {pip}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// "This creature gets +1/+0 for each artifact you control."
#[test]
#[ignore = "adv5: Full, but Storm-Kiln Artist has no +1/+0, open"]
fn storm_kiln_artist_counts_artifacts() {
    let mut g = game();
    let m = perm(&mut g, P0, "Storm-Kiln Artist");
    perm(&mut g, P0, "Sol Ring");
    g.player_mut(P0).treasures = 2;
    assert_eq!(epow(&g, m), 5);
}

/// "It can't be regenerated."
#[test]
#[ignore = "adv5: Full, but three removal spells let the creature regenerate, open"]
fn removal_that_stops_regeneration() {
    let mut bad = vec![];
    for name in ["Terminate", "Pongify", "Snuff Out", "Damnation"] {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        let st = g.turn_stamp();
        g.player_mut(P1).regen_turn = Some(st);
        for k in [Kind::B, Kind::R, Kind::U, Kind::W] {
            g.player_mut(P0).mana.add(k, 3);
        }
        cast_at(&mut g, P0, name, if name == "Damnation" { None } else { Some(t) });
        if g.perm(t).on_bf {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "regenerated: {bad:?}");
}

/// "When this land enters, scry 1."
#[test]
fn every_temple_scries() {
    let g = game();
    let bad: Vec<&str> = ["Temple of Epiphany", "Temple of Malice", "Temple of Triumph", "Temple of Mystery"]
        .into_iter()
        .filter(|n| g.db.id(n).is_some_and(|c| !g.db.get(c).has_dsl() && g.registry.get(c).is_none()))
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// "Whenever you cast a colorless spell with mana value 7 or greater, you may sacrifice this land. If you do, search ..."
#[test]
#[ignore = "adv5: Full, but Sanctum of Ugin does not search, open"]
fn sanctum_of_ugin_finds_a_creature() {
    let mut g = game();
    lands(&mut g, P0, "Sanctum of Ugin", 1, false);
    let u = g.db.id("Ulamog, the Ceaseless Hunger").unwrap();
    g.player_mut(P0).library.push(u);
    g.player_mut(P0).mana.add(Kind::C, 12);
    cast_at(&mut g, P0, "Kozilek, Butcher of Truth", None);
    assert!(g.player(P0).lands.is_empty() && !g.player(P0).library.contains(&u));
}

// ------------------------------------------------------------------ item 3: "until this leaves the battlefield"

const EXILERS: [&str; 10] = [
    "Portable Hole",
    "Static Net",
    "Ossification",
    "Citizen's Arrest",
    "Memory Trap",
    "White Auracite",
    "Werefox Bodyguard",
    "Banishing Light",
    "Static Prison",
    "Touch the Spirit Realm",
];

/// seat 0 casts the exiler
fn put(g: &mut Game, name: &str, plains: PermId) -> PermId {
    let c = cast_at(g, P0, name, (name == "Ossification").then_some(plains));
    g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap_or_else(|| panic!("{name} entered"))
}

/// the exiler of seat 0 with seat 1's creature under it
fn exiler(name: &str, prey: &str) -> (Game, PermId, CardId) {
    let mut g = game();
    let plains = lands(&mut g, P0, "Plains", 1, false)[0];
    let t = perm(&mut g, P1, prey);
    let c = g.perm(t).real_card();
    let e = put(&mut g, name, plains);
    assert!(!g.perm(t).on_bf, "{name} exiled {prey}");
    (g, e, c)
}

fn back(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(c)) && !g.player(P1).exile.contains(&c)
}

/// it comes back when the exiler dies, is bounced, is exiled, is stolen first, and to its owner's side
#[test]
fn what_is_exiled_until_it_leaves_comes_back_once() {
    let mut bad = vec![];
    for name in EXILERS {
        for how in ["dies", "bounced", "exiled", "stolen, then dies", "phased"] {
            let (mut g, e, c) = exiler(name, "Llanowar Elves");
            match how {
                "bounced" => zones::bounce(&mut g, e).unwrap(),
                "exiled" => zones::exile_perm(&mut g, e).unwrap(),
                "stolen, then dies" => {
                    gain_control(&mut g, P2, e, Duration::Permanent);
                    zones::die(&mut g, e, "destroy").unwrap();
                }
                "phased" => {
                    g.perm_mut(e).phased = true;
                    check_state(&mut g).unwrap();
                    stack::settle_stack(&mut g).unwrap();
                    if back(&g, P1, c) {
                        bad.push(format!("{name}: phasing out gave it back"));
                    }
                    continue;
                }
                _ => zones::die(&mut g, e, "destroy").unwrap(),
            }
            check_state(&mut g).unwrap();
            stack::settle_stack(&mut g).unwrap();
            if !back(&g, P1, c) {
                bad.push(format!("{name}, {how}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// a token ceases to exist in exile; a blinked exiler gives back the first card and takes another
#[test]
fn a_blinked_exiler_gives_back_the_first_card() {
    let mut bad = vec![];
    for name in EXILERS {
        if name == "Ossification" {
            continue;
        }
        let (mut g, e, c) = exiler(name, "Llanowar Elves");
        sim_core::impls::t2::blink(&mut g, P0, e).unwrap();
        stack::settle_stack(&mut g).unwrap();
        // the Elves are back, and the new object may have taken them again: one place, and one exiler that knows them
        let n = g.player(P1).exile.iter().filter(|&&x| x == c).count()
            + g.player(P1).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).cd == Some(c)).count();
        if n != 1 {
            bad.push(format!("{name}: {n} places"));
            continue;
        }
        let again: Vec<PermId> = g
            .player(P0)
            .perms
            .iter()
            .copied()
            .filter(|&m| g.perm(m).name == g.perm(e).name && g.perm(m).on_bf)
            .collect();
        for m in again {
            zones::die(&mut g, m, "destroy").unwrap();
        }
        stack::settle_stack(&mut g).unwrap();
        if !back(&g, P1, c) {
            bad.push(format!("{name}: not back at the end"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// a stolen permanent that is exiled this way goes back to its owner
#[test]
fn an_exiled_stolen_permanent_returns_to_its_owner() {
    let mut bad = vec![];
    for name in EXILERS {
        let mut g = game();
        let plains = lands(&mut g, P0, "Plains", 1, false)[0];
        let t = perm(&mut g, P2, "Llanowar Elves");
        let c = g.perm(t).real_card();
        gain_control(&mut g, P1, t, Duration::Permanent);
        let e = put(&mut g, name, plains);
        if g.perm(t).on_bf {
            bad.push(format!("{name}: not exiled"));
            continue;
        }
        zones::die(&mut g, e, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        if !back(&g, P2, c) {
            bad.push(name.into());
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ item 6: the new cards

fn cull(g: &mut Game) -> u32 {
    lands(g, P0, "Command Tower", 4, false);
    cast_at(g, P0, "Culling Ritual", None);
    g.player(P0).mana.total()
}

/// indestructible permanents stay and give nothing; an animated land has mana value 0 and is a land; a face-down card
/// has mana value 0 (708.2); a copy has the copied mana value; the mana is lost as the phase ends
#[test]
#[ignore = "adv5: a face-down card keeps its mana value for Culling Ritual (new card), open"]
fn culling_ritual_clauses() {
    let mut g = game();
    let ind = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(ind).eot_kw.push("indestructible".into());
    let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P1, l, 2, 2, &[], false);
    assert_eq!(cull(&mut g), 0, "indestructible, and a land");
    assert!(g.perm(ind).on_bf && g.perm(m).on_bf);
    let mut g = game();
    let down = perm(&mut g, P1, ANGEL);
    g.perm_mut(down).data.set(DataKey::Facedown, Val::Bool(true));
    let _ = down;
    let n = cull(&mut g);
    assert!(n == 1 && !g.perm(down).on_bf, "a face-down card has mana value 0: {n}");
}

/// Flawless Maneuver saves creatures only: the Treasures and artifacts of its caster are still destroyed
#[test]
#[ignore = "adv5: Flawless Maneuver saves everything from Culling Ritual (new card), open"]
fn a_shield_for_creatures_does_not_save_artifacts_from_culling_ritual() {
    let mut g = game();
    let ring = perm(&mut g, P1, "Sol Ring");
    for _ in 0..5 {
        perm(&mut g, P1, "Llanowar Elves");
    }
    g.player_mut(P1).treasures = 2;
    hand(&mut g, P1, &["Flawless Maneuver"]);
    lands(&mut g, P1, "Plains", 3, false);
    cull(&mut g);
    let cast = g.player(P1).hand.is_empty();
    assert!(!cast || (!g.perm(ring).on_bf && g.player(P1).treasures == 0));
}

/// "target creature with haste": none is there: nothing is paid
#[test]
fn speed_asks_for_nothing_without_a_target() {
    let mut g = game();
    let s = perm(&mut g, P0, "Speed, Young Avenger");
    g.perm_mut(s).neutered = true; // (it has no haste and no ability)
    lands(&mut g, P0, "Command Tower", 2, false);
    g.player_mut(P0).pool.add('C', 1);
    cast_at(&mut g, P0, "Sol Ring", None);
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 0);
}

// ------------------------------------------------------------------ item 11

/// a land that is a creature card is a creature: removal may target it, and a wipe of creatures destroys it
#[test]
#[ignore = "adv5: Dryad Arbor cannot be targeted or wiped as a creature, open"]
fn dryad_arbor_is_a_creature_to_removal() {
    let mut g = game();
    let l = lands(&mut g, P1, "Dryad Arbor", 1, false)[0];
    assert!(g.is_creature(l));
    let aim = sim_core::engine::removal::legal_targets(&g, P0, "destroy", "c", false, None).contains(&l);
    cast_at(&mut g, P0, "Wrath of God", None);
    assert!(aim && !g.perm(l).on_bf, "a target: {aim}; after the wipe on the battlefield: {}", g.perm(l).on_bf);
}

/// 704.5m: both Auras on a creature that left with its owner go to the graveyard
#[test]
#[ignore = "adv5: the Auras of a dead player's twice-enchanted creature stay, open"]
fn two_songs_on_a_dead_players_creature_fall() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let a = song_on(&mut g, t);
    person(&mut g, P2, &[("enters: choose a target", "Forest")]);
    let c = cast_at(&mut g, P2, "Imprisoned in the Moon", Some(t));
    g.humans = sim_core::control::Humans::none();
    let b = g.player(P2).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!((g.perm(a).attached, g.perm(b).attached), (Some(t), Some(t)));
    kill(&mut g, P1);
    check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "{} {}", g.perm(a).on_bf, g.perm(b).on_bf);
}

/// 613.7: two control effects on one creature; when the later one ends the earlier one still holds
#[test]
#[ignore = "adv5: the second of two control effects returns to the first thief for good, open"]
fn control_effects_end_in_either_order() {
    let mut bad = vec![];
    // Threaten by seat 0, then "for as long as you control the anchor" by seat 2 in the same turn
    let set = |first_ends: bool| {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        let anchor = perm(&mut g, P2, "Sol Ring");
        gain_control(&mut g, P0, t, Duration::EndOfTurn);
        gain_control(&mut g, P2, t, Duration::WhileControls(anchor));
        if first_ends {
            return_borrowed(&mut g, P0);
            let held = g.perm(t).owner;
            zones::die(&mut g, anchor, "destroy").unwrap();
            check_state(&mut g).unwrap();
            (held, g.perm(t).owner)
        } else {
            zones::die(&mut g, anchor, "destroy").unwrap();
            check_state(&mut g).unwrap();
            let held = g.perm(t).owner;
            return_borrowed(&mut g, P0);
            (held, g.perm(t).owner)
        }
    };
    let a = set(true);
    if a != (P2, P1) {
        bad.push(format!("the turn ends, then the anchor leaves: {a:?}"));
    }
    let b = set(false);
    if b != (P0, P1) {
        bad.push(format!("the anchor leaves, then the turn ends: {b:?}"));
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Full cards "compiled from Oracle text" (or by tag) that lost a restriction: what they destroy and must not
#[test]
#[ignore = "adv5: Full, but nine compiled cards lost a clause (Cut Down, Winds of Rath, ...), open"]
fn compiled_cards_keep_their_restrictions() {
    let mut bad = vec![];
    for (name, victim) in [
        ("Cut Down", ANGEL),
        ("Destroy Evil", "Llanowar Elves"),
        ("Extinguish All Hope", "Courser of Kruphix"),
        ("Exorcise", "Sol Ring"),
        ("Make Your Move", "Sol Ring"),
    ] {
        let mut g = game();
        lands(&mut g, P0, "Command Tower", 8, false);
        let v = perm(&mut g, P1, victim);
        cast_at(&mut g, P0, name, None);
        let falls = victim == "Sol Ring";
        if g.perm(v).on_bf == falls {
            bad.push(format!("{name}: {victim}"));
        }
    }
    let mut g = game();
    let host = perm(&mut g, P1, ANGEL);
    let aura = perm(&mut g, P1, "Rancor");
    g.perm_mut(aura).attached = Some(host);
    lands(&mut g, P0, "Command Tower", 8, false);
    cast_at(&mut g, P0, "Winds of Rath", None);
    if !g.perm(host).on_bf {
        bad.push("Winds of Rath: an enchanted creature".into());
    }
    let mut g = game();
    lands(&mut g, P0, "Command Tower", 8, false);
    cast_at(&mut g, P0, "Vraska's Fall", None);
    if g.player(P1).poison != 1 {
        bad.push("Vraska's Fall: no poison".into());
    }
    let mut g = game();
    lands(&mut g, P0, "Command Tower", 8, false);
    for c in ["Propaganda", "Sol Ring"] {
        let id = g.db.id(c).unwrap();
        g.player_mut(P0).gy.push(id);
    }
    cast_at(&mut g, P0, "Brilliant Restoration", None);
    if g.player(P0).perms.len() != 2 {
        bad.push(format!("Brilliant Restoration: {} of 2 came back", g.player(P0).perms.len()));
    }
    let mut g = game();
    let l = lands(&mut g, P0, "Ruins of Trokair", 1, false)[0];
    if sim_core::engine::mana::pay(&mut g, P0, 0, "WW", false).unwrap() && g.perm(l).on_bf {
        bad.push("Ruins of Trokair: {W}{W} and still there".into());
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// "−5: Destroy all other permanents except for lands and tokens."
#[test]
#[ignore = "adv5: Full, but Elspeth Tirel's -5 destroys nothing, open"]
fn elspeth_tirels_minus_five_destroys_the_board() {
    let mut g = game();
    let e = perm(&mut g, P0, "Elspeth Tirel");
    g.perm_mut(e).loyalty = Some(9);
    let angel = perm(&mut g, P1, ANGEL);
    let ring = perm(&mut g, P2, "Sol Ring");
    let plains = lands(&mut g, P1, "Plains", 1, false)[0];
    assert!(sim_core::dsl::use_loyalty(&mut g, P0, e, 2).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(e).loyalty, Some(4), "the loyalty was paid");
    assert!(g.perm(plains).on_bf && g.perm(e).on_bf, "lands and Elspeth stay");
    assert!(!g.perm(angel).on_bf && !g.perm(ring).on_bf, "everything else is destroyed");
}

/// "{1}, {T}: Add one mana of any color."
#[test]
#[ignore = "adv5: Full, but four lands never make a colour, open"]
fn a_land_that_filters_for_one_makes_a_colour() {
    let mut bad = vec![];
    for name in ["Conduit Pylons", "Crystal Grotto", "Hidden Grotto", "Surveillance Room"] {
        let mut g = game();
        lands(&mut g, P0, name, 1, false);
        lands(&mut g, P0, "Wastes", 1, false);
        if !sim_core::engine::mana::can_pay(&g, P0, 0, "U", false) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
