//! Fourth adversarial round on copies: attacks on the repairs of `fix_copies4.rs`. Seat 0 acts, seat 1 has the other
//! side. An open defect is `#[ignore = "adv4: .., open"]`; the rest are attacks that held.

use sim_core::control::{Answer, Request};
use sim_core::engine::control::{Duration, gain_control, return_borrowed};
use sim_core::engine::life::check_state;
use sim_core::engine::pool::Kind;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{cast, stack, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const ANGEL: &str = "Serra Angel";
const WARDED: &str = "Greenbelt Radical"; // 4/4, ward {2}
const CUBE: &str = "Cosmic Cube"; // a noncreature artifact with ward {2}
const SONG: &str = "Song of the Dryads";
const MOON: &str = "Imprisoned in the Moon";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// a person at seat p: the first rule whose key is in the prompt and whose word is in a choice answers it, a pass for
/// every priority, "yes" or the first choice otherwise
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

fn asked(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().map(|r| r.prompt.clone()).collect()
}

fn ward_questions(h: &ScriptHuman) -> usize {
    asked(h).iter().filter(|x| x.contains("ward {")).count()
}

fn cast_at(g: &mut Game, p: PlayerId, name: &str, t: Option<PermId>) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target: t, ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

/// a person at P0 uses the ability of its `name` that the rules name
fn use_ability(g: &mut Game, name: &str, rules: &'static [(&'static str, &'static str)]) -> (PermId, Arc<ScriptHuman>) {
    let m = perm(g, P0, name);
    g.perm_mut(m).sick = false;
    let h = person(g, P0, rules);
    let i = g.player(P0).perms.iter().position(|&x| x == m).unwrap();
    sim_core::human::human::apply(g, P0, &serde_json::json!({"do": "use", "perm": i})).unwrap();
    stack::settle_stack(g).unwrap();
    (m, h)
}

/// the AI's option `label` of p's `name`, taken
fn ai_use(g: &mut Game, name: &str, label: &str) {
    let m = perm(g, P0, name);
    g.perm_mut(m).sick = false;
    let f = g.registry.get(g.perm(m).card()).and_then(|i| i.options).unwrap();
    let o = f(g, m, P0, Some(false)).unwrap();
    let labels: Vec<String> = o.iter().map(|x| x.label.to_string()).collect();
    let x = o.iter().find(|x| x.label.contains(label)).unwrap_or_else(|| panic!("no {label}: {labels:?}"));
    sim_core::ai::act::perform(g, P0, x.act.as_ref().unwrap()).unwrap();
    stack::settle_stack(g).unwrap();
}

/// seat p casts the land Aura and, as a person, picks t for it
fn aura_by(g: &mut Game, p: PlayerId, name: &str, t: PermId) -> PermId {
    let host: &'static str = Box::leak(g.perm(t).name.to_string().into_boxed_str());
    person(g, p, Box::leak(Box::new([("enters: choose a target", host)])));
    let c = cast_at(g, p, name, Some(t));
    g.humans = sim_core::control::Humans::none();
    let a = g.player(p).perms.iter().copied().rfind(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(a).attached, Some(t), "{name} is on {host}");
    a
}

fn is_land(g: &Game, m: PermId, name: &str) -> bool {
    g.perm(m).on_bf && &*g.db.get(g.perm(m).card()).name == name && !g.is_creature(m)
}

/// each permanent is in one list of its controller (a land in `lands`, anything else in `perms`), once, and has a hook
/// exactly when its card is live; a permanent is a land by an Aura exactly while one is on it
fn consistent(g: &Game) -> Result<(), String> {
    for q in &g.players {
        for &m in q.perms.iter().chain(&q.lands) {
            let x = g.perm(m);
            let n = |v: &[PermId]| v.iter().filter(|&&y| y == m).count();
            if x.owner != q.id {
                return Err(format!("{} is listed under the wrong seat", x.name));
            }
            if (n(&q.perms), n(&q.lands)) != if g.db.get(x.card()).land { (0, 1) } else { (1, 0) } {
                return Err(format!("{} is in perms {} and in lands {} times", x.name, n(&q.perms), n(&q.lands)));
            }
            let made = g
                .land_auras
                .iter()
                .any(|&(a, h, _)| h == m && g.perm(a).on_bf && !g.perm(a).phased && g.perm(a).land_was.is_none());
            if x.land_was.is_some() != made {
                return Err(format!("{}: a land by an Aura {}, on it {made}", x.name, x.land_was.is_some()));
            }
            let live = x.land_was.is_none()
                && !x.neutered
                && x.cd.is_some_and(|c| g.registry.get(c).is_some_and(|i| i.live()));
            let hooks = g.hooks.iter().filter(|&&y| y == m).count();
            if x.land_was.is_some() && hooks > 0 || live && !g.db.get(x.card()).land && hooks != 1 {
                return Err(format!("{} has {hooks} hooks", x.name));
            }
        }
    }
    Ok(())
}

// ================================================================== attack 1: ward
/// "up to one target artifact, creature, land": taps an opponent's warded creature with nothing paid
#[test]
#[ignore = "adv4: Teferi's +1 pays no ward, open"]
fn teferi_who_slows_the_sunset_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    ai_use(&mut g, "Teferi, Who Slows the Sunset", "+1");
    assert!(!g.perm(t).tapped, "no mana for ward {{2}}");
}

#[test]
#[ignore = "adv4: a person's Yawgmoth pays no ward, open"]
fn a_persons_yawgmoth_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    perm(&mut g, P0, ANGEL);
    let rules: &[(&str, &str)] = &[("-1/-1 counter on which", WARDED), ("Yawgmoth, Thran", "-1/-1 counter")];
    let (_, h) = use_ability(&mut g, "Yawgmoth, Thran Physician", rules);
    assert!(asked(&h).iter().any(|x| x.contains("-1/-1 counter on which")), "{:?}", asked(&h));
    assert_eq!(g.perm(t).plus, 0, "no mana for ward {{2}}");
}

#[test]
#[ignore = "adv4: a person's Karn +1 pays no ward, open"]
fn a_persons_karn_the_great_creator_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, CUBE);
    let rules: &[(&str, &str)] = &[("which noncreature artifact", CUBE), ("Karn, the Great Creator", "+1")];
    let (_, h) = use_ability(&mut g, "Karn, the Great Creator", rules);
    assert!(asked(&h).iter().any(|x| x.contains("which noncreature artifact")), "{:?}", asked(&h));
    assert!(!g.is_creature(t), "no mana for ward {{2}}");
}

#[test]
#[ignore = "adv4: a person's Rogue's Passage pays no ward, open"]
fn a_persons_rogues_passage_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let l = lands(&mut g, P0, "Rogue's Passage", 1, false)[0];
    g.player_mut(P0).mana.add(Kind::C, 4);
    let h = person(&mut g, P0, &[("which creature can't be blocked", WARDED), ("Rogue's Passage", "can't be blocked")]);
    let i = g.player(P0).lands.iter().position(|&x| x == l).unwrap();
    sim_core::human::human::apply(&mut g, P0, &serde_json::json!({"do": "use", "land": i})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(asked(&h).iter().any(|x| x.contains("which creature can't be blocked")), "{:?}", asked(&h));
    assert!(g.perm(t).data.get(DataKey::Unbl).is_none(), "no mana for ward {{2}}");
}

#[test]
#[ignore = "adv4: a person's Ozolith pays no ward, open"]
fn a_persons_ozolith_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    perm(&mut g, P0, "The Ozolith");
    g.player_mut(P0).ozolith_counters = 2;
    person(&mut g, P0, &[("The Ozolith: move", WARDED)]);
    sim_core::human::triggers_t1::ozolith_move(&mut g, P0).unwrap();
    assert_eq!(g.perm(t).plus, 0, "no mana for ward {{2}}");
}

/// an Aura put onto the battlefield without being cast targets nothing (303.4f): its ward is not asked
#[test]
#[ignore = "adv4: an Aura that was not cast asks for ward, open"]
fn an_uncast_aura_targets_nothing() {
    let mut bad = vec![];
    for (name, host) in
        [(SONG, WARDED), ("Darksteel Mutation", WARDED), ("Control Magic", WARDED), ("Treachery", WARDED)]
    {
        let mut g = game();
        perm(&mut g, P1, host);
        lands(&mut g, P0, "Island", 6, false);
        let h = person(&mut g, P0, &[("which", WARDED), ("target", WARDED), ("enchant", WARDED)]);
        let c = take(&mut g, P0, name);
        zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if ward_questions(&h) > 0 {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "asked for ward: {bad:?}");
}

/// the AI, in its own decks, keeps a removal spell whose only target has a ward it cannot pay, or that has no target
#[test]
#[ignore = "adv4: the AI spends removal on an unpayable ward or on nothing, open"]
fn the_ai_keeps_removal_it_cannot_land() {
    let mut bad = vec![];
    for (deck, name, host) in [
        ("teysa-orzhov-aristocrats", "Despark", WARDED),
        ("meren-golgari-recursion", "Putrefy", WARDED),
        ("giada-calling-all-angels", "Destroy Evil", WARDED),
        ("kinnan-bonder-mana-combo", "Snapback", WARDED),
        ("lathril-golgari-elves", "Beast Within", WARDED),
        ("edgar-markov-mardu-vampires", "Heartless Act", CUBE), // (no creature: there is nothing to target)
    ] {
        let mut g = table(&[deck, "seph"]);
        for q in &mut g.players {
            q.hand.clear();
            q.life = 400;
            let c = q.cmd;
            q.set_cmd_zone(c, false);
        }
        let t = perm(&mut g, P1, host);
        let c = card(&g, name);
        let n = g.db.get(c).cmc as usize;
        lands(&mut g, P0, "Command Tower", n, false);
        g.player_mut(P0).library.clear(); // (the draw brings nothing)
        let swamp = card(&g, "Wastes");
        g.player_mut(P0).library.extend([swamp; 12]);
        let c = hand(&mut g, P0, &[name])[0];
        turn::take_turn(&mut g, P0).unwrap();
        assert!(g.perm(t).on_bf);
        if g.player(P0).gy.contains(&c) {
            bad.push(format!("{deck}: {name} at {host}"));
        }
    }
    assert!(bad.is_empty(), "cast for nothing: {bad:#?}");
}

/// one spell, one question: a warded creature is asked once though the code reaches it by several roads
#[test]
fn a_spell_asks_once() {
    for (name, rules) in [
        (SONG, &[("enters: choose a target", WARDED)][..]),
        ("Swords to Plowshares", &[][..]),
        ("Lightning Bolt", &[][..]),
        ("Chaos Warp", &[][..]),
    ] {
        let mut g = game();
        let t = perm(&mut g, P1, WARDED);
        lands(&mut g, P0, "Command Tower", 6, false);
        g.player_mut(P0).mana.add(Kind::C, 4);
        let h = person(&mut g, P0, rules);
        cast_at(&mut g, P0, name, Some(t));
        assert_eq!(ward_questions(&h), 1, "{name}: {:?}", asked(&h));
    }
}

/// two spells that target the creature ask twice
#[test]
fn a_second_spell_asks_again() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let h = person(&mut g, P0, &[("ward {", "no")]);
    g.player_mut(P0).mana.add(Kind::C, 8);
    cast_at(&mut g, P0, "Swords to Plowshares", Some(t));
    cast_at(&mut g, P0, "Path to Exile", Some(t));
    assert!(g.perm(t).on_bf);
    assert_eq!(ward_questions(&h), 2, "{:?}", asked(&h));
}

// ================================================================== attack 3: the land Auras
fn songed(name: &str, before: impl Fn(&mut Game, PermId)) -> (Game, PermId, PermId) {
    let mut g = game();
    let t = perm(&mut g, P1, name);
    before(&mut g, t);
    let a = aura_by(&mut g, P0, SONG, t);
    assert!(is_land(&g, t, "Forest"));
    (g, t, a)
}

/// "+2/+2 until end of turn" is over when the creature is itself again on a later turn
#[test]
#[ignore = "adv4: an ended pump comes back, open"]
fn a_pump_ends_while_the_creature_is_a_land() {
    let (mut g, t, a) = songed(ANGEL, |g, t| g.perm_mut(t).eot_pt = (3, 3));
    turn::step_start(&mut g, P1).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!((epow(&g, t), etgh(&g, t)), (4, 4), "the pump was for an earlier turn");
}

/// a keyword granted until end of turn, the same way
#[test]
#[ignore = "adv4: an ended keyword comes back, open"]
fn a_granted_keyword_ends_while_the_creature_is_a_land() {
    let (mut g, t, a) = songed(ANGEL, |g, t| g.perm_mut(t).eot_kw.push("indestructible".into()));
    turn::step_start(&mut g, P1).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(g.perm(t).eot_kw.is_empty(), "the grant was for an earlier turn");
}

/// Karn, the Great Creator's "until your next turn" is over too
#[test]
#[ignore = "adv4: Karn's animation never ends, open"]
fn karns_animation_ends_while_the_artifact_is_a_land() {
    let mut g = game();
    let t = perm(&mut g, P1, CUBE);
    g.player_mut(P0).mana.add(Kind::C, 2);
    use_ability(
        &mut g,
        "Karn, the Great Creator",
        &[("which noncreature artifact", CUBE), ("Karn, the Great Creator", "+1")],
    );
    assert!(g.is_creature(t));
    let a = aura_by(&mut g, P0, SONG, t);
    turn::step_start(&mut g, P1).unwrap();
    turn::step_start(&mut g, P0).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(!g.is_creature(t), "until Karn's controller's next turn, which has begun");
}

/// Mirage Mirror's copy ends with the turn, on a Mirror that is a land then
#[test]
#[ignore = "adv4: Mirage Mirror stays a copy, open"]
fn a_mirage_mirrors_copy_ends_while_it_is_a_land() {
    let mut g = game();
    perm(&mut g, P0, ANGEL);
    g.player_mut(P0).mana.add(Kind::C, 2);
    let (m, _) = use_ability(&mut g, "Mirage Mirror", &[("become a copy of which", ANGEL)]);
    assert_eq!(g.perm(m).name, ANGEL);
    g.humans = sim_core::control::Humans::none();
    let first = g.player(P0).perms.iter().copied().find(|&x| x != m && g.perm(x).name == ANGEL).unwrap();
    zones::leave(&mut g, first).unwrap();
    let a = aura_by(&mut g, P0, SONG, m);
    turn::step_start(&mut g, P1).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(g.perm(m).name, "Mirage Mirror");
}

/// a creature its controller has had for turns is not summoning sick when it is itself again (302.6)
#[test]
#[ignore = "adv4: a restored creature is sick, open"]
fn a_creature_songed_on_its_first_turn_is_not_sick_later() {
    let (mut g, t, a) = songed(ANGEL, |g, t| g.perm_mut(t).sick = true);
    turn::step_start(&mut g, P1).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(!g.perm(t).sick, "controlled continuously since the turn began");
}

/// a stunned permanent that is a land stays tapped and loses the counter (122.1d)
#[test]
#[ignore = "adv4: a stunned land untaps, open"]
fn a_stunned_host_stays_tapped() {
    let (mut g, t, _) = songed(ANGEL, |g, t| {
        g.perm_mut(t).tapped = true;
        g.perm_mut(t).data.set(DataKey::Stun, Val::Int(1));
    });
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.perm(t).tapped && g.perm(t).data.int(DataKey::Stun) == 0);
}

/// "until this leaves the battlefield": the exiled card returns when the permanent leaves, a Forest or not
#[test]
#[ignore = "adv4: the exiled card never returns, open"]
fn what_an_exiler_holds_returns_when_it_leaves_as_a_land() {
    let mut bad = vec![];
    for name in ["Banishing Light", "Portable Hole", "Static Prison", "Touch the Spirit Realm"] {
        let mut g = game();
        let held = if name == "Portable Hole" { "Llanowar Elves" } else { ANGEL };
        let t = perm(&mut g, P0, held);
        let m = perm(&mut g, P1, name);
        stack::settle_stack(&mut g).unwrap();
        if g.perm(t).on_bf {
            bad.push(format!("{name} exiled nothing"));
            continue;
        }
        aura_by(&mut g, P0, SONG, m);
        zones::die(&mut g, m, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        check_state(&mut g).unwrap();
        if !g.player(P0).perms.iter().any(|&x| g.perm(x).on_bf && g.perm(x).name == held) {
            bad.push(name.to_string());
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// a borrowed creature that is a land as it goes back is in one list
#[test]
#[ignore = "adv4: a returned host is in both lists, open"]
fn a_borrowed_host_returns_to_one_list() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    assert!(gain_control(&mut g, P0, t, Duration::EndOfTurn));
    let a = aura_by(&mut g, P0, SONG, t);
    consistent(&g).unwrap();
    return_borrowed(&mut g, P0);
    assert_eq!(g.perm(t).owner, P1);
    consistent(&g).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(g.is_creature(t));
    consistent(&g).unwrap();
}

/// the same, destroyed as a land: it is in no list afterwards
#[test]
#[ignore = "adv4: a dead host stays in perms, open"]
fn a_returned_host_that_dies_as_a_land_is_gone() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    assert!(gain_control(&mut g, P0, t, Duration::EndOfTurn));
    aura_by(&mut g, P0, SONG, t);
    return_borrowed(&mut g, P0);
    sim_core::impls::fixes::destroy_land(&mut g, P1, t).unwrap();
    check_state(&mut g).unwrap();
    assert!(!g.perm(t).on_bf && !g.player(P1).perms.contains(&t), "a card in the graveyard is listed as a permanent");
}

/// a commander is the commander through the change: tax, command zone, commander damage
#[test]
fn a_commander_is_itself_again_and_goes_to_the_command_zone() {
    for back in [true, false] {
        let mut g = game();
        set_commander(&mut g, P1, "Edgar Markov");
        let c = g.player(P1).cmd;
        g.player_mut(P1).set_cmd_zone(c, false);
        let t = zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let a = aura_by(&mut g, P0, MOON, t);
        assert!(is_land(&g, t, "Wastes"));
        if back {
            zones::die(&mut g, a, "destroy").unwrap();
            assert!(g.is_creature(t) && g.perm(t).cd == Some(c));
        }
        zones::die(&mut g, t, "destroy").unwrap();
        check_state(&mut g).unwrap();
        assert!(g.player(P1).cmd_zone_of(c), "back {back}");
        assert!(!g.perm(a).on_bf);
        consistent(&g).unwrap();
    }
}

/// a planeswalker keeps its loyalty, a token is a token, each itself again
#[test]
fn hosts_of_every_kind_come_back() {
    for name in ["Liliana of the Veil", "Skullclamp", "Rhystic Study", "Llanowar Elves", "Sol Ring", CUBE] {
        let mut g = game();
        let t = perm(&mut g, P1, name);
        let (loy, tapped) = (g.perm(t).loyalty, g.perm(t).tapped);
        g.player_mut(P0).mana.add(Kind::C, 6);
        let a = aura_by(&mut g, P0, SONG, t);
        consistent(&g).unwrap_or_else(|e| panic!("{name}: {e}"));
        zones::bounce(&mut g, a).unwrap();
        check_state(&mut g).unwrap();
        assert_eq!((g.perm(t).name.to_string(), g.perm(t).loyalty, g.perm(t).tapped), (name.into(), loy, tapped));
        consistent(&g).unwrap_or_else(|e| panic!("{name} back: {e}"));
    }
    let mut g = game();
    let t = token(&mut g, P1, 5);
    let a = {
        let name: &'static str = Box::leak(g.perm(t).name.to_string().into_boxed_str());
        person(&mut g, P0, Box::leak(Box::new([("enters: choose a target", name)])));
        cast_at(&mut g, P0, SONG, Some(t));
        g.humans = sim_core::control::Humans::none();
        *g.player(P0).perms.last().unwrap()
    };
    assert_eq!(g.perm(a).attached, Some(t));
    zones::bounce(&mut g, a).unwrap();
    assert!(g.perm(t).token && g.is_creature(t) && epow(&g, t) == 5);
}

/// a look-ahead copy of the game restores its own permanent and leaves the game's alone
#[test]
fn a_look_ahead_copy_is_its_own() {
    let (mut g, t, a) = songed(ANGEL, |_, _| {});
    let mut sim = g.clone();
    zones::die(&mut sim, a, "destroy").unwrap();
    assert!(sim.is_creature(t) && is_land(&g, t, "Forest"));
    zones::die(&mut g, t, "destroy").unwrap();
    assert!(sim.is_creature(t) && !g.perm(t).on_bf);
}

/// random Songs and Moons, thefts, deaths, bounces, phasing and turns: the lists, the hooks and the Auras agree
#[test]
fn random_land_aura_sequences_stay_consistent() {
    let mut bad: std::collections::BTreeMap<String, String> = Default::default();
    for seed in 0..400u64 {
        let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |n: usize| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 11) as usize % n
        };
        let mut g = game();
        for p in [P0, P1] {
            for n in [ANGEL, "Llanowar Elves", "Sol Ring", "Rhystic Study", "Forest"] {
                if n == "Forest" {
                    lands(&mut g, p, n, 1, false);
                } else {
                    perm(&mut g, p, n);
                }
            }
        }
        stack::settle_stack(&mut g).unwrap();
        let mut done = vec![];
        for _ in 0..12 {
            let auras: Vec<PermId> = g.land_auras.iter().map(|e| e.0).filter(|&a| g.perm(a).on_bf).collect();
            let all: Vec<PermId> =
                g.players.iter().flat_map(|q| q.perms.iter().copied()).filter(|&m| !g.perm(m).phased).collect();
            let hosts: Vec<PermId> = g.land_auras.iter().map(|e| e.1).filter(|&h| g.perm(h).on_bf).collect();
            let p = if next(2) == 0 { P0 } else { P1 };
            let op = next(7);
            match op {
                0 | 1 if !all.is_empty() => {
                    let t = all[next(all.len())];
                    let name = if op == 0 { SONG } else { MOON };
                    let c = hand(&mut g, p, &[name])[0];
                    let host: &'static str = Box::leak(g.perm(t).name.to_string().into_boxed_str());
                    person(&mut g, p, Box::leak(Box::new([("enters: choose a target", host)])));
                    cast::cast_card(&mut g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
                    stack::settle_stack(&mut g).unwrap();
                    g.humans = sim_core::control::Humans::none();
                }
                2 if !auras.is_empty() => zones::die(&mut g, auras[next(auras.len())], "destroy").unwrap(),
                3 if !auras.is_empty() => drop(zones::bounce(&mut g, auras[next(auras.len())]).unwrap()),
                4 if !hosts.is_empty() => zones::die(&mut g, hosts[next(hosts.len())], "destroy").unwrap(),
                5 if !auras.is_empty() => {
                    let a = auras[next(auras.len())];
                    g.perm_mut(a).phased = !g.perm(a).phased;
                }
                6 => turn::step_start(&mut g, p).unwrap(),
                _ => continue,
            }
            done.push(op);
            check_state(&mut g).unwrap();
            if let Err(e) = consistent(&g) {
                bad.entry(e).or_insert_with(|| format!("seed {seed}, {done:?}"));
                break;
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ================================================================== attack 4: attachments
/// Equipment falls off a creature that is made a land, its Auras go to their owners' graveyards, and neither is back on
/// it when it is itself again
#[test]
fn attachments_fall_off_a_host_that_is_a_land() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let eq = perm(&mut g, P1, "Skullclamp");
    g.perm_mut(eq).attached = Some(t);
    let au = perm(&mut g, P0, "Encrust");
    g.perm_mut(au).attached = Some(t);
    if !g.auras.contains(&au) {
        g.auras.push(au);
    }
    let card = g.perm(au).card();
    assert!(gain_control(&mut g, P1, au, Duration::Permanent));
    g.perm_mut(au).attached = Some(t);
    let pump = perm(&mut g, P1, "Rancor");
    g.perm_mut(pump).attached = Some(t);
    if !g.auras.contains(&pump) {
        g.auras.push(pump);
    }
    let song = aura_by(&mut g, P0, SONG, t);
    check_state(&mut g).unwrap();
    assert!(g.perm(eq).on_bf && g.perm(eq).attached.is_none(), "the Equipment stays, unattached");
    assert!(!g.perm(pump).on_bf, "enchant creature");
    assert!(!g.perm(au).on_bf && g.player(P0).gy.contains(&card), "to its owner's graveyard");
    zones::die(&mut g, song, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert!(g.is_creature(t) && g.perm(eq).attached.is_none());
    consistent(&g).unwrap();
}

/// an Aura on a phased-out creature stays; a creature that is still a creature keeps all of them
#[test]
fn attachments_stay_where_they_may() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let au = perm(&mut g, P1, "Rancor");
    let eq = perm(&mut g, P1, "Skullclamp");
    for m in [au, eq] {
        g.perm_mut(m).attached = Some(t);
    }
    if !g.auras.contains(&au) {
        g.auras.push(au);
    }
    check_state(&mut g).unwrap();
    assert!(g.perm(au).attached == Some(t) && g.perm(eq).attached == Some(t));
    for m in [t, au, eq] {
        g.perm_mut(m).phased = true;
    }
    check_state(&mut g).unwrap();
    assert!(g.perm(au).on_bf && g.perm(au).attached == Some(t) && g.perm(eq).attached == Some(t));
}

// ================================================================== attack 5: copies
/// Mirage Mirror as a copy of a creature that an Aura makes a Forest is the creature, among the permanents
#[test]
#[ignore = "adv4: the Mirror is listed as a land, open"]
fn a_mirage_mirror_copying_a_songed_creature_is_no_land() {
    let (mut g, _, _) = songed(ANGEL, |_, _| {});
    g.player_mut(P0).mana.add(Kind::C, 2);
    let (m, h) = use_ability(&mut g, "Mirage Mirror", &[("become a copy of which", "Forest")]);
    assert_eq!(g.perm(m).name, ANGEL, "{:?}", asked(&h));
    assert!(g.is_creature(m));
    consistent(&g).unwrap();
}

/// Cursed Mirror: "a copy of that creature until end of turn, except it has haste": a copy of the copy has it too, and the
/// Mirror is an artifact again when the turn is over
#[test]
fn a_copy_of_a_cursed_mirrors_copy_has_haste() {
    let mut g = game();
    perm(&mut g, P1, ANGEL);
    let m = perm(&mut g, P0, "Cursed Mirror");
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(m).name, ANGEL);
    let toks = zones::token_copy_of(&mut g, P0, m, &[]).unwrap();
    assert!(g.perm(toks[0]).exc.haste && !g.perm(toks[0]).sick && g.perm(toks[0]).name == ANGEL);
    turn::step_start(&mut g, P1).unwrap();
    assert_eq!((g.perm(m).name.to_string(), g.perm(toks[0]).name.to_string()), ("Cursed Mirror".into(), ANGEL.into()));
    consistent(&g).unwrap();
}

// ================================================================== attack 7: whose card it is
/// Oath of Teferi: "return it to the battlefield under its owner's control"
#[test]
#[ignore = "adv4: Oath of Teferi keeps a stolen permanent, open"]
fn oath_of_teferi_returns_a_stolen_permanent_to_its_owner() {
    let mut g = game();
    let t = perm(&mut g, P1, "Liliana of the Veil");
    g.perm_mut(t).loyalty = Some(1);
    assert!(gain_control(&mut g, P0, t, Duration::Permanent));
    perm(&mut g, P0, "Oath of Teferi");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf, "exiled");
    turn::end_step(&mut g, P0).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let back =
        |g: &Game, p| g.player(p).perms.iter().any(|&x| g.perm(x).on_bf && g.perm(x).name == "Liliana of the Veil");
    assert!(back(&g, P1) && !back(&g, P0));
}

/// Detention Sphere on a permanent its controller had stolen: the card returns when the Sphere leaves
#[test]
#[ignore = "adv4: a stolen permanent never returns, open"]
fn detention_sphere_returns_a_stolen_permanent() {
    let mut g = game();
    let t = perm(&mut g, P0, ANGEL);
    assert!(gain_control(&mut g, P1, t, Duration::Permanent));
    let s = perm(&mut g, P0, "Detention Sphere");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf, "exiled");
    zones::die(&mut g, s, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).perms.iter().any(|&x| g.perm(x).on_bf && g.perm(x).name == ANGEL));
}

/// a warped Ardent whose control changed is exiled to its owner
#[test]
#[ignore = "adv4: Ardent's warp exiles to its controller, open"]
fn a_stolen_warped_creature_is_exiled_to_its_owner() {
    let mut g = game();
    let name = "Weftstalker Ardent";
    let t = perm(&mut g, P1, name);
    g.perm_mut(t).data.set(DataKey::Warp, Val::Bool(true));
    let c = g.perm(t).card();
    assert!(gain_control(&mut g, P0, t, Duration::Permanent));
    turn::end_step(&mut g, P0).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf, "exiled");
    let holds = |g: &Game, p| g.player(p).hand.contains(&c) || g.player(p).exile.iter().any(|&x| x == c);
    assert!(holds(&g, P1) && !holds(&g, P0), "it is P1's card");
}

// ================================================================== attack 8: "Full" with no code
/// "Destroy each nonland permanent with mana value 2 or less. Add {B} or {G} for each permanent destroyed this way."
#[test]
#[ignore = "adv4: Culling Ritual has no code, open"]
fn culling_ritual_destroys_the_small_permanents() {
    let mut g = game();
    let t = perm(&mut g, P1, "Llanowar Elves");
    let big = perm(&mut g, P1, ANGEL);
    cast_at(&mut g, P0, "Culling Ritual", None);
    assert!(!g.perm(t).on_bf && g.perm(big).on_bf);
}

/// "At the beginning of combat on your turn, put a number of +1/+1 counters equal to Jenova's power on up to one other
/// target creature", and others whose code left with a retired deck though `card_overrides.toml` says "Full"
#[test]
#[ignore = "adv4: cards marked Full have no code, open"]
fn a_card_that_claims_full_has_code() {
    let g = game();
    let named = [
        "Act of Treason",
        "Culling Ritual",
        "Efflorescence",
        "Jenova, Ancient Calamity",
        "Monstrous Rage",
        "Send in the Pest",
        "Speed, Young Avenger",
        "Torbran, Thane of Red Fell",
        "Zada, Hedron Grinder",
    ];
    let none: Vec<&str> = named
        .into_iter()
        .filter(|n| {
            let c = card(&g, n);
            g.registry.get(c).is_none() && !g.db.get(c).has_dsl()
        })
        .collect();
    assert!(none.is_empty(), "no code: {none:?}");
}
