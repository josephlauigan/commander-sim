//! Third adversarial round on the "enter as a copy" cards, token copies, targeting and copied Auras, written against
//! Oracle text and the Comprehensive Rules after the repairs of the second round (`adv_fix_copies2.rs`), not by their
//! author. A test marked `#[ignore = "adv: ..., open"]` fails for a real defect; the others are attacks that held.
//! Seat 0 holds the copy card, seat 1 the other side.
#![allow(dead_code)]

use sim_core::ai::act::perform;
use sim_core::control::{Answer, Humans, Request};
use sim_core::engine::life::check_state;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::zones::{self, Enter};
use sim_core::engine::{cast, removal, stack, turn, ward};
use sim_core::hooks::Opt;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{alela, lands as land_code};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const ANGEL: &str = "Serra Angel";
const TITAN: &str = "Grave Titan";
const WARDED: &str = "Greenbelt Radical"; // 4/4, ward {2}
const SONG: &str = "Song of the Dryads";
const MOON: &str = "Imprisoned in the Moon";
const IMAGE: &str = "Phantasmal Image";

// ------------------------------------------------------------------ helpers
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
fn person_with(g: &mut Game, p: PlayerId, rules: &'static [(&'static str, &'static str)]) -> Arc<ScriptHuman> {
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

fn no_people(g: &mut Game) {
    g.humans = Humans::none();
}

fn cast_with(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    cast_with(g, p, name, Ctx::default())
}

fn cast_at(g: &mut Game, p: PlayerId, name: &str, t: PermId) -> CardId {
    cast_with(g, p, name, Ctx { target: Some(t), ..Ctx::default() })
}

fn all_perms(g: &Game, p: PlayerId) -> Vec<PermId> {
    let mut v: Vec<PermId> = g.player(p).perms.clone();
    for &l in &g.player(p).lands {
        if !v.contains(&l) {
            v.push(l);
        }
    }
    v.retain(|&m| g.perm(m).on_bf);
    v
}

fn find_card(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    all_perms(g, p).into_iter().find(|&m| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c))
}

fn the(g: &Game, p: PlayerId, c: CardId) -> PermId {
    find_card(g, p, c).unwrap_or_else(|| panic!("{} is not on {p:?}'s battlefield", g.db.get(c).name))
}

fn face(g: &Game, m: PermId) -> String {
    g.perm(m).cd.map_or_else(String::new, |c| g.db.get(c).name.to_string())
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    all_perms(g, p).into_iter().filter(|&m| face(g, m) == name).collect()
}

fn tokens(g: &Game, p: PlayerId) -> Vec<PermId> {
    all_perms(g, p).into_iter().filter(|&m| g.perm(m).token).collect()
}

fn tapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| g.perm(l).tapped).count()
}

fn opts(g: &mut Game, m: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(m).cd.unwrap()).and_then(|i| i.options).expect("the card has options");
    f(g, m, p, post).unwrap()
}

fn act(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    let r = perform(g, p, o.act.as_ref().unwrap()).unwrap();
    stack::settle_stack(g).unwrap();
    r
}

fn labels(o: &[Opt]) -> Vec<&String> {
    o.iter().map(|x| &x.label).collect()
}

fn enters(g: &mut Game, p: PlayerId, name: &str) -> (CardId, PermId) {
    let c = take(g, p, name);
    let m = zones::enter(g, p, c, Enter { was_cast: true, ..Enter::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    (c, m)
}

/// every zone where card c is, over all players (a permanent counts through its physical card)
fn places(g: &Game, c: CardId) -> usize {
    g.players
        .iter()
        .map(|q| {
            q.hand.iter().chain(q.library.iter()).chain(q.gy.iter()).chain(q.exile.iter()).filter(|&&x| x == c).count()
                + all_perms(g, q.id)
                    .into_iter()
                    .filter(|&m| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c))
                    .count()
        })
        .sum()
}

fn commander(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    set_commander(g, p, name);
    let m = perm(g, p, name);
    g.player_mut(p).cmd_in_zone = false;
    g.perm_mut(m).is_cmd = true;
    m
}

// ================================================================== naming a land (Pithing Needle, Disruptor Flute)
/// the lands whose card code offers p an ability on this board
fn land_labels(g: &mut Game) -> Vec<String> {
    let mut o = land_code::land_options(g, P0, Some(false)).unwrap();
    o.extend(land_code::land_options(g, P0, None).unwrap());
    o.into_iter().map(|x| x.label).collect()
}

/// "Activated abilities of sources with the chosen name can't be activated unless they're mana abilities."
#[test]
fn a_pithing_needle_stops_the_land_it_names() {
    let mut g = game();
    lands(&mut g, P0, "Swamp", 8, false);
    lands(&mut g, P0, "Mountain", 4, false);
    perm(&mut g, P0, ANGEL);
    perm(&mut g, P1, TITAN);
    perm(&mut g, P1, "Archon of Cruelty");
    perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P0, "Mount Doom", 1, false);
    let before = land_labels(&mut g);
    assert!(before.iter().any(|x| x.contains("Mount Doom")), "{before:?}");
    let needle = perm(&mut g, P1, "Pithing Needle");
    let doom = card(&g, "Mount Doom");
    g.perm_mut(needle).data.set(DataKey::Imprint, Val::Card(doom));
    assert!(sim_core::impls::t6_stax::needle_stops(&g, "Mount Doom"));
    let after = land_labels(&mut g);
    assert!(!after.iter().any(|x| x.contains("Mount Doom")), "the named land still offers {after:?}");
}

// ================================================================== one object, one targeting
/// Rings of Brighthearth copies the ability with the same target: the copy and the ability each become an object that
/// targets the warded permanent, so ward triggers twice (CR 702.21a, 707.10)
fn rings_and_ward(rules: &'static [(&'static str, &'static str)]) -> (Game, Arc<ScriptHuman>, usize) {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let src = perm(&mut g, P0, "Cabal Patriarch");
    perm(&mut g, P0, "Rings of Brighthearth");
    lands(&mut g, P0, "Swamp", 12, false);
    let h = person_with(&mut g, P0, rules);
    let mut done = 0;
    stack::ability_run_w(&mut g, P0, Some(src), None, "tap", None, Some(t), 0.0, |g, _| {
        if ward::pay_ward(g, P0, t)? {
            done += 1;
        }
        Ok(())
    })
    .unwrap();
    (g, h, done)
}

fn ward_questions(h: &ScriptHuman) -> usize {
    h.asked().iter().filter(|r| r.prompt.contains("ward {")).count()
}

#[test]
#[ignore = "adv: a copied ability's ward payment also pays for the ability, open"]
fn a_copied_ability_and_the_ability_are_each_asked_for_ward() {
    let (_, h, done) = rings_and_ward(&[]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("Rings of Brighthearth")), "{:?}", h.asked());
    assert_eq!((done, ward_questions(&h)), (2, 2));
}

/// "each creature" targets nothing, but a trigger that starts while it runs may: Juri's damage pays the Radical's ward
#[test]
#[ignore = "adv: a trigger during a wipe skips ward, open"]
fn a_dies_trigger_during_an_untargeted_wipe_still_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P0, WARDED);
    let juri = perm(&mut g, P1, "Juri, Master of the Revue");
    g.perm_mut(juri).plus = 6;
    removal::apply_removal_each(&mut g, Some(P0), juri, "destroy", None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(juri).on_bf);
    assert!(g.perm(t).on_bf, "seat 1 has no mana: ward {{2}} counters Juri's trigger");
}

#[test]
fn the_same_dies_trigger_outside_a_wipe_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P0, WARDED);
    let juri = perm(&mut g, P1, "Juri, Master of the Revue");
    g.perm_mut(juri).plus = 6;
    removal::apply_removal(&mut g, Some(P0), juri, "destroy", None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(t).on_bf);
}

/// two different spells at the same warded creature: each is asked
#[test]
fn a_second_spell_is_asked_for_ward_again() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    lands(&mut g, P0, "Island", 12, false);
    for n in 1..=2 {
        let (_, v) = enters(&mut g, P0, "Deluge Virtuoso");
        assert_eq!(tapped_lands(&g, P0), 2 * n);
        assert!(g.perm(t).tapped);
        g.perm_mut(t).tapped = false;
        zones::leave(&mut g, v).unwrap();
        let c = card(&g, "Deluge Virtuoso");
        g.player_mut(P0).library.push(c);
    }
}

/// the AI's Heat Shimmer targets the opponent's warded creature
#[test]
#[ignore = "adv: token-copy spells skip ward, open"]
fn a_token_copy_spell_pays_ward() {
    for human in [false, true] {
        let mut g = game();
        let t = perm(&mut g, P1, WARDED);
        let h = human.then(|| person_with(&mut g, P0, &[]));
        // no mana for ward {2}: the spell is countered
        cast_at(&mut g, P0, "Heat Shimmer", t);
        assert!(tokens(&g, P0).is_empty(), "human {human}: ward was not asked: {:?}", h.map(|h| h.asked().len()));
    }
}

#[test]
#[ignore = "adv: Kaito's and Tamiyo's taps skip ward, open"]
fn a_loyalty_ability_that_taps_pays_ward() {
    for walker in ["Kaito, Bane of Nightmares", "Tamiyo, Field Researcher"] {
        let mut g = game();
        let t = perm(&mut g, P1, WARDED);
        let w = perm(&mut g, P0, walker);
        g.perm_mut(w).loyalty = Some(6);
        let o = opts(&mut g, w, P0, Some(false));
        let x = o.iter().find(|x| x.label.contains("-2")).unwrap_or_else(|| panic!("{walker}: {:?}", labels(&o)));
        act(&mut g, P0, x);
        assert!(!g.perm(t).tapped, "{walker}: no mana for ward {{2}}");
    }
}

#[test]
#[ignore = "adv: Kaito's and Tamiyo's taps don't target, open"]
fn a_loyalty_ability_that_taps_sacrifices_a_phantasmal_image() {
    for walker in ["Kaito, Bane of Nightmares", "Tamiyo, Field Researcher"] {
        let mut g = game();
        let m = image_of(&mut g, P1, TITAN);
        let w = perm(&mut g, P0, walker);
        g.perm_mut(w).loyalty = Some(6);
        let o = opts(&mut g, w, P0, Some(false));
        let x = o.iter().find(|x| x.label.contains("-2")).unwrap_or_else(|| panic!("{walker}: {:?}", labels(&o)));
        act(&mut g, P0, x);
        assert!(!g.perm(m).on_bf, "{walker}");
    }
}

#[test]
#[ignore = "adv: Vilis's ability skips ward, open"]
fn vilis_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let v = perm(&mut g, P0, "Vilis, Broker of Blood");
    lands(&mut g, P0, "Swamp", 1, false);
    let o = opts(&mut g, v, P0, Some(false));
    assert!(act(&mut g, P0, &o[0]));
    assert_eq!(etgh(&g, t), 4, "one Swamp paid {{B}}: nothing is left for ward {{2}}");
}

#[test]
#[ignore = "adv: Dizzy Spell skips ward, open"]
fn dizzy_spell_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    cast_at(&mut g, P0, "Dizzy Spell", t);
    assert_eq!(epow(&g, t), 4, "no mana for ward {{2}}");
}

/// a Phantasmal Image of p's that shows `name`
fn image_of(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let a = perm(g, p, name);
    let c = cast_hand(g, p, IMAGE);
    let m = the(g, p, c);
    assert_eq!(face(g, m), name);
    zones::leave(g, a).unwrap();
    m
}

// ================================================================== temporary copies
/// CR 707.2: what a copy was "except" is copied. Seat 0's Mirage Mirror copies a Spark Double that is its own legend
#[test]
#[ignore = "adv: a temporary copy loses the copied exceptions, open"]
fn a_mirage_mirror_copy_of_a_spark_double_is_not_legendary() {
    let mut g = game();
    perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let c = cast_hand(&mut g, P0, "Spark Double");
    let d = the(&g, P0, c);
    assert_eq!(face(&g, d), "Sheoldred, the Apocalypse");
    let mm = perm(&mut g, P0, "Mirage Mirror");
    lands(&mut g, P0, "Island", 2, false);
    let h = person_with(&mut g, P0, &[("become a copy of which", "5/6")]);
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::C, 2);
    let a = sim_core::human::gaps_c::abilities(&g, P0, mm, "Mirage Mirror").unwrap().remove(0);
    let _ = (a.act)(&mut g, P0, mm).unwrap();
    assert!(!h.asked().iter().any(|r| r.prompt.contains("legend rule")), "a nonlegendary copy");
    assert_eq!(face(&g, mm), "Sheoldred, the Apocalypse");
    assert_eq!(named(&g, P0, "Sheoldred, the Apocalypse").len(), 3);
}

/// an AI's Mirage Mirror that copies a Metamorph's Angel is an artifact too
#[test]
#[ignore = "adv: a temporary copy loses the copied exceptions, open"]
fn a_mirage_mirror_copy_of_a_metamorph_is_an_artifact() {
    let mut g = game();
    let a = perm(&mut g, P1, "Archon of Cruelty");
    g.active = Some(P1);
    let c = cast_hand(&mut g, P1, "Phyrexian Metamorph");
    let m = the(&g, P1, c);
    assert_eq!(face(&g, m), "Archon of Cruelty");
    zones::leave(&mut g, a).unwrap();
    g.active = Some(P0);
    let mm = perm(&mut g, P0, "Mirage Mirror");
    lands(&mut g, P0, "Island", 2, false);
    let o = opts(&mut g, mm, P0, Some(false));
    assert!(act(&mut g, P0, &o[0]));
    assert_eq!(face(&g, mm), "Archon of Cruelty");
    assert!(sim_core::engine::values::ptypes(&g, mm).has(sim_core::cards::Types::ARTIFACT));
}

#[test]
fn a_cursed_mirror_that_is_a_scion_that_is_a_dragon_is_a_cursed_mirror_again() {
    let mut g = game();
    perm(&mut g, P1, "Scion of the Ur-Dragon");
    person_with(&mut g, P0, &[("copy", "Scion")]);
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    let m = the(&g, P0, c);
    no_people(&mut g);
    assert_eq!(face(&g, m), "Scion of the Ur-Dragon");
    let d = card(&g, "Shivan Dragon");
    sim_core::impls::t6_scion::become_copy(&mut g, m, d);
    assert_eq!((face(&g, m).as_str(), g.perm(m).real_card()), ("Shivan Dragon", c));
    turn::take_turn(&mut g, P1).unwrap();
    assert_eq!((face(&g, m).as_str(), g.perm(m).real_card(), g.is_creature(m)), ("Cursed Mirror", c, false));
}

// ================================================================== land Auras
/// Song of the Dryads leaves: the permanent is what it was
#[test]
#[ignore = "adv: Song's and Moon's change outlives them, open"]
fn a_permanent_is_itself_again_when_the_land_aura_leaves() {
    for aura in [SONG, MOON] {
        let mut g = game();
        let t = perm(&mut g, P1, ANGEL);
        let card = g.perm(t).real_card();
        let c = cast_at(&mut g, P0, aura, t);
        let a = the(&g, P0, c);
        zones::die(&mut g, a, "destroy").unwrap();
        check_state(&mut g).unwrap();
        let m = the(&g, P1, card);
        assert_eq!((face(&g, m).as_str(), g.is_creature(m)), (ANGEL, true), "{aura}");
    }
}

/// an animated Mutavault made a Forest: one land, and its card is the Mutavault
#[test]
fn a_land_aura_on_an_animated_land_keeps_the_land_card() {
    for aura in [SONG, MOON] {
        let mut g = game();
        let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
        let c = g.perm(l).card();
        let n = places(&g, c);
        let s = land_code::animate(&mut g, P1, l, 2, 2, &[], false);
        cast_at(&mut g, P0, aura, s);
        land_code::revert_animated(&mut g).unwrap();
        check_state(&mut g).unwrap();
        let on: Vec<String> = g.player(P1).lands.iter().map(|&l| face(&g, l)).collect();
        assert_eq!(on.len(), 1, "{aura}: {on:?}");
        assert!(!g.player(P1).gy.contains(&c), "{aura}: the land did not die");
        assert_eq!(places(&g, c), n, "{aura}: the Mutavault card");
    }
}

/// a player with a creature made a Forest and two different legendary lands keeps both (they have different names)
#[test]
fn two_different_legendary_lands_are_not_one_name() {
    let mut g = game();
    lands(&mut g, P1, "Gaea's Cradle", 1, false);
    lands(&mut g, P1, "Nykthos, Shrine to Nyx", 1, false);
    let t = perm(&mut g, P1, ANGEL);
    cast_at(&mut g, P0, SONG, t);
    check_state(&mut g).unwrap();
    let on: Vec<String> = g.player(P1).lands.iter().map(|&l| face(&g, l)).collect();
    assert_eq!(on.len(), 3, "{on:?}");
}

#[test]
fn a_token_copy_of_one_legendary_land_leaves_another_alone() {
    let mut g = game();
    let l = lands(&mut g, P0, "Gaea's Cradle", 1, false)[0];
    lands(&mut g, P0, "Nykthos, Shrine to Nyx", 1, false);
    cast_at(&mut g, P0, "Flash Photography", l);
    check_state(&mut g).unwrap();
    assert_eq!((named(&g, P0, "Gaea's Cradle").len(), named(&g, P0, "Nykthos, Shrine to Nyx").len()), (1, 1));
}

/// a commander made a land that then is destroyed or bounced goes to the command zone (903.9a)
#[test]
fn a_commander_made_a_land_goes_back_to_the_command_zone() {
    for aura in [SONG, MOON] {
        let mut g = game();
        let t = commander(&mut g, P1, "Sheoldred, the Apocalypse");
        let card = g.perm(t).real_card();
        cast_at(&mut g, P0, aura, t);
        let l = *g.player(P1).lands.last().unwrap();
        sim_core::impls::fixes::destroy_land(&mut g, P1, l).unwrap();
        check_state(&mut g).unwrap();
        assert!(g.player(P1).cmd_in_zone, "{aura}");
        assert!(!g.player(P1).gy.contains(&card), "{aura}");
    }
}

#[test]
fn a_song_on_a_stolen_creature_goes_to_its_owner() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let card = g.perm(t).real_card();
    sim_core::engine::control::gain_control(&mut g, P0, t, sim_core::engine::control::Duration::Permanent);
    g.active = Some(P1);
    let c = cast_at(&mut g, P1, SONG, t);
    let l = *g.player(P0).lands.last().unwrap();
    sim_core::impls::fixes::destroy_land(&mut g, P0, l).unwrap();
    check_state(&mut g).unwrap();
    assert!(g.player(P1).gy.contains(&card) && !g.player(P0).gy.contains(&card));
    assert!(g.player(P1).gy.contains(&c));
}

// ================================================================== the reanimation Auras as cast
fn cast_reanimator(name: &str) -> (Game, CardId, CardId) {
    let mut g = game();
    let angel = card(&g, ANGEL);
    g.player_mut(P1).library.retain(|&x| x != angel);
    g.player_mut(P1).gy.push(angel);
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::B, 3);
    let c = hand(&mut g, P0, &[name])[0];
    let h = person_with(&mut g, P0, &[("return which", ANGEL)]);
    let r = sim_core::human::human::apply(&mut g, P0, &serde_json::json!({"do": "cast", "card": 0})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    no_people(&mut g);
    assert!(find_card(&g, P0, angel).is_some(), "{name} returns the Angel: {r:?} {:?}", h.asked());
    (g, c, angel)
}

#[test]
#[ignore = "adv: a cast Animate Dead, Dance of the Dead or Necromancy is no permanent, open"]
fn a_cast_reanimation_aura_stays_on_the_battlefield_and_its_creature_goes_with_it() {
    for (name, pt) in [("Animate Dead", (3, 4)), ("Dance of the Dead", (5, 5)), ("Necromancy", (4, 4))] {
        let (mut g, c, angel) = cast_reanimator(name);
        let a = find_card(&g, P0, c).unwrap_or_else(|| panic!("{name} is a permanent"));
        let t = the(&g, P0, angel);
        assert_eq!(g.perm(a).attached, Some(t), "{name}");
        assert_eq!((epow(&g, t), etgh(&g, t)), pt, "{name}");
        zones::die(&mut g, a, "destroy").unwrap();
        check_state(&mut g).unwrap();
        assert!(g.player(P1).gy.contains(&angel), "{name}: the creature is sacrificed");
    }
}

// ================================================================== Imposter Mech
fn mech(name: &'static str) -> (Game, PermId) {
    let mut g = game();
    perm(&mut g, P1, name);
    person_with(&mut g, P0, Box::leak(Box::new([("copy", name)])));
    let c = cast_hand(&mut g, P0, "Imposter Mech");
    let m = the(&g, P0, c);
    no_people(&mut g);
    assert_eq!(face(&g, m), name);
    (g, m)
}

#[test]
fn an_uncrewed_mech_survives_wrath_and_an_edict() {
    let (mut g, m) = mech(ANGEL);
    let own = token(&mut g, P0, 1);
    zones::edict(&mut g, P0, false).unwrap();
    assert!(g.perm(m).on_bf && !g.perm(own).on_bf, "the edict takes the creature");
    zones::edict(&mut g, P0, false).unwrap();
    assert!(g.perm(m).on_bf, "there is no creature left to sacrifice");
    g.active = Some(P1);
    cast_hand(&mut g, P1, "Wrath of God");
    assert!(g.perm(m).on_bf, "an uncrewed Vehicle is no creature");
}

#[test]
fn an_uncrewed_mech_does_not_block() {
    let (g, m) = mech(ANGEL);
    let mut g = g;
    let a = token(&mut g, P1, 1);
    assert!(!sim_core::engine::combat::blockable(&g, P0, a));
    assert!(!sim_core::engine::combat::good_blockers(&g, P0, a, P1).contains(&m));
}

// ================================================================== enters triggers whose source has left
/// Fabricate (702.123a): "you may put N +1/+1 counters on it. If you don't, create N Servos": with it gone, Servos
#[test]
#[ignore = "adv: fabricate does nothing when the source has left, open"]
fn fabricate_makes_servos_when_the_source_has_left() {
    let mut g = game();
    let m = perm(&mut g, P0, "Marionette Master");
    let f = g.registry.get(g.perm(m).cd.unwrap()).and_then(|i| i.etb).unwrap();
    zones::leave(&mut g, m).unwrap();
    let n = tokens(&g, P0).len();
    f(&mut g, m, P0, m).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(tokens(&g, P0).len(), n + 3);
}

// ================================================================== token copies
/// Jaxis: "It gains haste": not part of the copy effect, so a Clone of the token has no haste (707.2)
#[test]
#[ignore = "adv: the haste a token gains is copied, open"]
fn a_clone_of_jaxiss_token_has_no_haste() {
    let mut g = game();
    let j = perm(&mut g, P0, "Jaxis, the Troublemaker");
    g.perm_mut(j).sick = false;
    perm(&mut g, P0, TITAN);
    lands(&mut g, P0, "Mountain", 3, false);
    hand(&mut g, P0, &["Swamp"]);
    let o = opts(&mut g, j, P0, Some(false));
    let x = o.iter().find(|x| x.label.contains("copy") || x.label.contains("Jaxis")).expect("Jaxis copies");
    act(&mut g, P0, x);
    let t = tokens(&g, P0).into_iter().find(|&t| face(&g, t) == TITAN).expect("a Titan token");
    let made = zones::token_copy_of(&mut g, P0, t, &[]).unwrap();
    assert!(g.perm(made[0]).sick && !g.perm(made[0]).exc.haste, "a copy of the token is summoning sick");
}

#[test]
fn doubling_season_doubles_each_token_copy_once() {
    let mut g = game();
    perm(&mut g, P0, "Doubling Season");
    let k = perm(&mut g, P0, "Kiki-Jiki, Mirror Breaker");
    g.perm_mut(k).sick = false;
    perm(&mut g, P0, ANGEL);
    let o = opts(&mut g, k, P0, Some(false));
    assert!(!o.is_empty());
    act(&mut g, P0, &o[0]);
    let t: Vec<PermId> = tokens(&g, P0);
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|&t| g.perm(t).temp && !g.perm(t).sick), "both have haste and are sacrificed");
}

// ================================================================== the physical card and its owner
/// a stolen Lion's Eye Diamond that is sacrificed goes to its owner's graveyard (400.3)
#[test]
#[ignore = "adv: a stolen LED goes to the thief's graveyard, open"]
fn a_stolen_led_goes_to_its_owners_graveyard() {
    let mut g = game();
    let m = perm(&mut g, P1, "Lion's Eye Diamond");
    let c = g.perm(m).real_card();
    sim_core::engine::control::gain_control(&mut g, P0, m, sim_core::engine::control::Duration::Permanent);
    assert!(sim_core::impls::mine::crack_led(&mut g, P0, &[], sim_core::engine::pool::Kind::B).unwrap());
    assert!(g.player(P1).gy.contains(&c) && !g.player(P0).gy.contains(&c));
}

#[test]
#[ignore = "adv: a stolen Top goes to the thief's library, open"]
fn a_stolen_top_goes_to_its_owners_library() {
    let mut g = game();
    let m = perm(&mut g, P1, "Sensei's Divining Top");
    let c = g.perm(m).real_card();
    sim_core::engine::control::gain_control(&mut g, P0, m, sim_core::engine::control::Duration::Permanent);
    g.perm_mut(m).sick = false;
    perm(&mut g, P0, "Bolas's Citadel");
    let o = opts(&mut g, m, P0, None);
    assert!(act(&mut g, P0, &o[0]));
    assert!(!g.player(P0).library.contains(&c), "the thief's library has the owner's Top");
}

// ================================================================== what a copied Aura may enchant
/// seat 0's Copy Enchantment (an AI or a person who takes the first offer) copies seat 1's `aura`
fn copied_aura(g: &mut Game, aura: &'static str) -> CardId {
    perm(g, P1, aura);
    person_with(g, P0, Box::leak(Box::new([("copy", sim_core::sym::intern(aura))])));
    cast_hand(g, P0, "Copy Enchantment")
}

/// "Enchant modified creature": with no modified creature the copy goes to the graveyard (303.4g)
#[test]
#[ignore = "adv: a copied Lion Umbra enchants an unmodified creature, open"]
fn a_copied_lion_umbra_needs_a_modified_creature() {
    let mut g = game();
    perm(&mut g, P0, ANGEL);
    let c = copied_aura(&mut g, "Lion Umbra");
    assert!(find_card(&g, P0, c).is_none() && g.player(P0).gy.contains(&c), "the Angel is not modified");
}

/// "Enchant artifact or creature"
#[test]
#[ignore = "adv: a copied Encrust enchants only creatures, open"]
fn a_copied_encrust_can_enchant_an_artifact() {
    let mut g = game();
    let s = perm(&mut g, P1, "Sol Ring");
    let c = copied_aura(&mut g, "Encrust");
    assert_eq!(find_card(&g, P0, c).and_then(|m| g.perm(m).attached), Some(s));
}

/// "Enchant creature or planeswalker you control"
#[test]
fn a_copied_ghostform_is_on_ones_own_creature() {
    let mut g = game();
    perm(&mut g, P1, TITAN);
    let a = perm(&mut g, P0, ANGEL);
    let c = copied_aura(&mut g, "Kaya's Ghostform");
    assert_eq!(find_card(&g, P0, c).and_then(|m| g.perm(m).attached), Some(a));
}

// ================================================================== the AI's own way of casting the reanimation Auras
fn ai_reanimates(key: &str, spell: &str) -> (Game, CardId) {
    let mut g = table(&[key, "cloud"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 4, false);
    let w = take(&mut g, P0, "Massacre Wurm");
    g.player_mut(P0).library.retain(|&x| x != w);
    g.player_mut(P0).gy.push(w);
    hand(&mut g, P0, &[spell]);
    let o = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let x = o.iter().find(|o| o.label.contains(spell)).unwrap_or_else(|| panic!("{:?}", labels(&o)));
    act(&mut g, P0, x);
    (g, w)
}

/// the option names the creature it returns: outside the "sephfs" seat no creature came back
#[test]
#[ignore = "adv: an AI's cast reanimation Aura returns no creature outside one seat, open"]
fn an_ai_that_casts_a_reanimation_aura_gets_the_creature() {
    for key in ["sheoldred", "kefka", "seph", "sephfs"] {
        for spell in ["Animate Dead", "Dance of the Dead"] {
            let (g, w) = ai_reanimates(key, spell);
            assert!(find_card(&g, P0, w).is_some(), "{key}: {spell} returned nothing");
        }
    }
}

/// the seat that does get the creature has no Aura: nothing to remove, no -1/-0
#[test]
#[ignore = "adv: an AI's Animate Dead is no permanent, open"]
fn an_ais_animate_dead_is_an_aura_on_the_battlefield() {
    let (g, w) = ai_reanimates("sephfs", "Animate Dead");
    let a = named(&g, P0, "Animate Dead");
    assert_eq!(a.len(), 1, "the Aura");
    assert_eq!(g.perm(a[0]).attached, find_card(&g, P0, w));
}

// ================================================================== more temporary copies
/// p's Mirage Mirror m becomes a copy of the first permanent named `name` that a person can choose
fn mirage(g: &mut Game, m: PermId, name: &'static str) {
    let p = g.perm(m).owner;
    let old = g.humans.clone();
    person_with(g, p, Box::leak(Box::new([("become a copy of which", name)])));
    g.player_mut(p).mana.add(sim_core::engine::pool::Kind::C, 2);
    let a = sim_core::human::gaps_c::abilities(g, p, m, "Mirage Mirror").unwrap().remove(0);
    let _ = (a.act)(g, p, m).unwrap();
    stack::settle_stack(g).unwrap();
    g.humans = old;
    assert_eq!(face(g, m), name);
}

/// 704.5n, 704.5m: an artifact that stops being a creature loses its Equipment and its "enchant creature" Aura
#[test]
#[ignore = "adv: Equipment and Auras stay on a reverted Mirror, open"]
fn a_mirage_mirror_that_stops_being_a_creature_drops_equipment_and_auras() {
    let mut g = game();
    let m = perm(&mut g, P0, "Mirage Mirror");
    perm(&mut g, P1, ANGEL);
    mirage(&mut g, m, ANGEL);
    let e = perm(&mut g, P0, "Lightning Greaves");
    g.perm_mut(e).attached = Some(m);
    let a = perm(&mut g, P0, "Rancor");
    let rancor = g.perm(a).real_card();
    g.perm_mut(a).attached = Some(m);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    g.perm_mut(m).plus = 2;
    turn::take_turn(&mut g, P1).unwrap();
    assert_eq!(face(&g, m), "Mirage Mirror");
    assert_eq!(g.perm(m).plus, 2, "counters stay");
    let left = (g.perm(e).attached.is_some(), find_card(&g, P0, rancor).is_some());
    assert_eq!(left, (false, false), "(Equipment, Rancor) on a noncreature artifact");
}

#[test]
fn a_mirage_mirror_that_copies_twice_is_a_mirror_again_and_leaves_as_one() {
    for leave in [false, true] {
        let mut g = game();
        let m = perm(&mut g, P0, "Mirage Mirror");
        let c = g.perm(m).real_card();
        perm(&mut g, P1, "Cursed Mirror");
        perm(&mut g, P1, ANGEL);
        perm(&mut g, P1, "Mirage Mirror");
        let n = places(&g, c); // (the other seat's Mirror is the same card number)
        mirage(&mut g, m, "Mirage Mirror");
        mirage(&mut g, m, ANGEL);
        assert_eq!(g.perm(m).real_card(), c);
        if leave {
            zones::die(&mut g, m, "destroy").unwrap();
            assert!(g.player(P0).gy.contains(&c));
            alela::mirror_revert(&mut g).unwrap();
            assert_eq!(places(&g, c), n);
        } else {
            alela::mirror_revert(&mut g).unwrap();
            assert_eq!((face(&g, m).as_str(), g.perm(m).phys, g.is_creature(m)), ("Mirage Mirror", None, false));
        }
    }
}

// ================================================================== more land Auras
/// "Enchant permanent" (Song) and "Enchant creature, land, or planeswalker" (Moon): a land is a legal target
#[test]
#[ignore = "adv: Song and Moon can't be cast on a land, open"]
fn a_land_aura_can_be_cast_on_a_land() {
    for (aura, tgt) in [(SONG, "nl"), (MOON, "cp")] {
        let mut g = game();
        let l = lands(&mut g, P1, "Gaea's Cradle", 1, false)[0];
        let c = card(&g, aura);
        let kind = if aura == SONG { "forest" } else { "moon" };
        assert_eq!(g.db.get(c).tags.str(sim_core::tag::Tag::Tgt), Some(tgt));
        assert!(removal::legal_targets(&g, P0, kind, tgt, false, Some(c)).contains(&l), "{aura}");
    }
}

/// a copied Song on a land: it is a Forest with its own card, and the Song goes with it
#[test]
fn a_copied_song_on_a_land_is_a_forest_with_the_lands_card() {
    let mut g = game();
    let l = lands(&mut g, P1, "Gaea's Cradle", 1, false)[0];
    let c = g.perm(l).real_card();
    perm(&mut g, P1, SONG);
    person_with(&mut g, P0, &[("copy", SONG), ("enchant what", "Cradle")]);
    let e = cast_hand(&mut g, P0, "Copy Enchantment");
    no_people(&mut g);
    assert_eq!(g.player(P1).lands.len(), 1);
    let l = g.player(P1).lands[0];
    assert_eq!((face(&g, l).as_str(), g.perm(l).real_card()), ("Forest", c));
    assert_eq!(g.perm(the(&g, P0, e)).attached, Some(l));
    sim_core::impls::fixes::destroy_land(&mut g, P1, l).unwrap();
    check_state(&mut g).unwrap();
    assert!(g.player(P1).gy.contains(&c) && g.player(P0).gy.contains(&e), "704.5m");
}

/// a Song returned to hand: its land is the creature again
#[test]
#[ignore = "adv: Song's change outlives it, open"]
fn a_permanent_is_itself_again_when_the_song_is_bounced() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let card = g.perm(t).real_card();
    let c = cast_at(&mut g, P0, SONG, t);
    let a = the(&g, P0, c);
    zones::bounce(&mut g, a).unwrap();
    check_state(&mut g).unwrap();
    assert_eq!(face(&g, the(&g, P1, card)), ANGEL);
}

// ================================================================== named sources and compiled lands
#[test]
fn a_disruptor_flute_stops_the_land_it_names() {
    let mut seen = 0;
    for land in ["Castle Ardenvale", "Leechridden Swamp", "High Market", "Eye of Ugin", "Hanweir Battlements"] {
        let mut g = game();
        for l in ["Plains", "Swamp", "Mountain"] {
            lands(&mut g, P0, l, 5, false);
        }
        for _ in 0..3 {
            perm(&mut g, P0, ANGEL);
        }
        lands(&mut g, P0, land, 1, false);
        let find = |g: &mut Game| {
            let o = sim_core::dsl::ability_options(g, P0, true).unwrap();
            o.iter().any(|x| x.label.contains(land))
        };
        if !find(&mut g) {
            continue;
        }
        seen += 1;
        let f = perm(&mut g, P1, "Disruptor Flute");
        let c = card(&g, land);
        g.flutes.push((f, c));
        assert!(!find(&mut g), "{land}: the named land is still offered");
    }
    assert!(seen > 0, "no land is offered");
}

// ================================================================== more targeting
#[test]
#[ignore = "adv: Azorius Guildmage's tap skips ward, open"]
fn a_person_with_a_guildmage_is_asked_for_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let m = perm(&mut g, P0, "Azorius Guildmage");
    g.perm_mut(m).sick = false;
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::W, 3);
    let h = person_with(&mut g, P0, &[("tap which creature", WARDED), ("Azorius", "tap")]);
    let i = g.player(P0).perms.iter().position(|&x| x == m).unwrap();
    sim_core::human::human::apply(&mut g, P0, &serde_json::json!({"do": "use", "perm": i})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.contains("tap which creature")), "{:?}", h.asked());
    assert!(!g.perm(t).tapped, "no mana is left for ward {{2}}");
}

#[test]
fn barals_expertise_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    g.active = Some(P0);
    cast_hand(&mut g, P0, "Baral's Expertise");
    assert!(g.perm(t).on_bf, "no mana for ward {{2}}");
}

#[test]
#[ignore = "adv: Baral's Expertise does not target, open"]
fn barals_expertise_sacrifices_the_image() {
    let mut g = game();
    let m = image_of(&mut g, P1, TITAN);
    let c = g.perm(m).real_card();
    cast_hand(&mut g, P0, "Baral's Expertise");
    assert!(!g.perm(m).on_bf, "the best target there is");
    assert!(g.player(P1).gy.contains(&c), "the Image is sacrificed as it becomes a target");
}

/// a copied game: ward asks nobody and the real game is as it was
#[test]
fn a_copied_game_pays_ward_without_asking() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    lands(&mut g, P0, "Plains", 5, false);
    let h = person_with(&mut g, P0, &[]);
    let c = hand(&mut g, P0, &["Swords to Plowshares"])[0];
    let before = (g.rng.clone(), g.object, tapped_lands(&g, P0), g.perm(t).on_bf);
    let mut g2 = g.clone();
    g2.humans = Humans::none();
    cast::cast_card(&mut g2, P0, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
    assert!(!g2.perm(t).on_bf && tapped_lands(&g2, P0) == 2, "ward {{2}} is paid");
    assert!(h.asked().is_empty());
    assert!(before == (g.rng.clone(), g.object, tapped_lands(&g, P0), g.perm(t).on_bf));
}

/// a copy of a removal spell is a spell of its own: both are asked for ward
#[test]
fn a_copied_removal_spell_is_asked_for_ward_too() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    lands(&mut g, P0, "Plains", 9, false);
    let c = card(&g, "Swords to Plowshares");
    let ctx = Ctx { target: Some(t), ..Ctx::default() };
    let h = person_with(&mut g, P0, &[("ward {", "no")]);
    cast::copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    cast_at(&mut g, P0, "Swords to Plowshares", t);
    assert_eq!(ward_questions(&h), 2, "{:?}", h.asked());
}

// ================================================================== a crewed Mech
#[test]
fn a_crewed_mech_is_a_creature_until_the_turn_ends() {
    let (mut g, m) = mech(ANGEL);
    g.perm_mut(m).sick = false;
    let a = perm(&mut g, P0, "Shivan Dragon");
    person_with(&mut g, P0, &[]);
    sim_core::impls::t6_copies::crew_mechs(&mut g, P0).unwrap();
    no_people(&mut g);
    assert!(g.is_creature(m) && g.perm(a).tapped);
    assert_eq!((epow(&g, m), etgh(&g, m)), (4, 4));
    let kinds = sim_core::engine::values::ptypes(&g, m);
    assert!(kinds.has(sim_core::cards::Types::ARTIFACT));
    let copy = zones::token_copy_of(&mut g, P0, m, &[]).unwrap()[0];
    assert!(!g.is_creature(copy), "a copy is not crewed");
    turn::take_turn(&mut g, P1).unwrap();
    assert!(!g.is_creature(m));
}

// ================================================================== a source that left before its trigger resolved
/// Fiend Hunter: "exile another target creature" has no "until": with the Hunter gone it is exiled for good
#[test]
#[ignore = "adv: Fiend Hunter's exile needs the Hunter, open"]
fn a_fiend_hunter_that_left_still_exiles() {
    let mut g = game();
    let t = perm(&mut g, P1, TITAN);
    let h = {
        let c = take(&mut g, P0, "Fiend Hunter");
        let f = g.registry.get(c).and_then(|i| i.etb).unwrap();
        let m = perm(&mut g, P0, "Llanowar Elves");
        zones::leave(&mut g, m).unwrap();
        g.perm_mut(m).cd = Some(c);
        f(&mut g, m, P0, m).unwrap();
        stack::settle_stack(&mut g).unwrap();
        m
    };
    let _ = h;
    assert!(!g.perm(t).on_bf, "the Titan is exiled");
}

/// ward is only for "an opponent controls": a token-copy spell on one's own warded creature costs nothing more
#[test]
fn ones_own_ward_is_never_asked() {
    for human in [false, true] {
        let mut g = game();
        let t = perm(&mut g, P0, WARDED);
        let h = human.then(|| person_with(&mut g, P0, &[]));
        cast_at(&mut g, P0, "Electroduplicate", t);
        let n = tokens(&g, P0).into_iter().filter(|&t| face(&g, t) == WARDED).count();
        assert_eq!(n, 1, "human {human}");
        assert!(h.is_none_or(|h| ward_questions(&h) == 0));
    }
}

/// after a wipe the next targeted removal asks for ward again (`untargeted` is put back), and after a removal that
/// stopped early too
#[test]
fn a_targeted_removal_after_a_wipe_pays_ward() {
    let mut g = game();
    let a = perm(&mut g, P1, ANGEL);
    let t = perm(&mut g, P1, WARDED);
    removal::apply_removal_each(&mut g, Some(P0), a, "dmg4", None).unwrap();
    removal::apply_removal_each(&mut g, Some(P0), a, "dmg4", None).unwrap(); // already gone
    assert!(!g.perm(a).on_bf && !g.untargeted);
    cast_at(&mut g, P0, "Swords to Plowshares", t);
    assert!(g.perm(t).on_bf, "no mana for ward {{2}}");
}

/// a spell cast while another resolves (its own object): both targets are asked for ward, each once
#[test]
fn a_spell_cast_inside_another_leaves_the_outer_ones_object() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let u = perm(&mut g, P1, "Miirym, Sentinel Wyrm");
    lands(&mut g, P0, "Plains", 9, false);
    let h = person_with(&mut g, P0, &[]);
    let mut paid = vec![];
    stack::ability_run_w(&mut g, P0, None, None, "tap", None, Some(t), 0.0, |g, _| {
        paid.push(ward::pay_ward(g, P0, t)?);
        cast_at(g, P0, "Swords to Plowshares", u);
        paid.push(ward::pay_ward(g, P0, t)?); // the same ability: no second question
        Ok(())
    })
    .unwrap();
    assert_eq!(paid, [true, true]);
    assert_eq!(ward_questions(&h), 2, "{:?}", h.asked());
}

/// seat 1, a person with Swords to Plowshares and {W}, exiles the permanent named `victim` in response to the
/// first item whose stop names `what`
fn responder(g: &mut Game, what: &'static str, victim: &'static str) -> Arc<ScriptHuman> {
    g.player_mut(P1).mana.add(sim_core::engine::pool::Kind::W, 1);
    hand(g, P1, &["Swords to Plowshares"]);
    let done = std::sync::atomic::AtomicBool::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        use std::sync::atomic::Ordering::SeqCst;
        if r.kind == "priority" {
            if r.prompt.contains(what) && !done.swap(true, SeqCst) {
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains(victim)) {
            Some(i) => Answer::Pick(i),
            None if r.choices.is_empty() => Answer::Yes,
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P1, h.clone());
    h
}

/// Mishra's Self-Replicator: "you may pay {1}. If you do, create a token that's a copy of this creature": exiled in
/// response, it is copied as it last was
#[test]
#[ignore = "adv: the Self-Replicator's copy needs the Replicator, open"]
fn a_self_replicator_that_left_is_still_copied() {
    let mut g = game();
    let m = perm(&mut g, P0, "Mishra's Self-Replicator");
    lands(&mut g, P0, "Swamp", 5, false);
    let h = responder(&mut g, "Self-Replicator", "Self-Replicator");
    cast_hand(&mut g, P0, "Sol Ring");
    assert!(!g.perm(m).on_bf, "exiled in response: {:?}", h.asked());
    assert_eq!(named(&g, P0, "Mishra's Self-Replicator").len(), 1, "the token");
}

/// the same Replicator left alone makes its token
#[test]
fn a_self_replicator_makes_its_copy() {
    let mut g = game();
    perm(&mut g, P0, "Mishra's Self-Replicator");
    lands(&mut g, P0, "Swamp", 5, false);
    cast_hand(&mut g, P0, "Sol Ring");
    assert_eq!(named(&g, P0, "Mishra's Self-Replicator").len(), 2);
}

/// Goblin Engineer exiled in response to its trigger: one search, not none and not two
#[test]
fn a_goblin_engineer_that_left_searches_once() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Goblin Engineer"])[0];
    let h = responder(&mut g, "trigger: Goblin Engineer", "Goblin Engineer");
    let n = g.player(P0).gy.len();
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(find_card(&g, P0, c).is_none(), "{:?}", h.asked());
    assert_eq!(g.player(P0).gy.len(), n + 1, "{:?}", h.asked());
}

/// Electroduplicate and Heat Shimmer: "a copy ..., except it has haste": part of the copy (707.9a), so a copy of the
/// token has haste too
#[test]
#[ignore = "adv: the haste a token-copy spell's exception gives is not copied, open"]
fn a_copy_of_an_electroduplicate_token_has_haste() {
    for spell in ["Electroduplicate", "Heat Shimmer", "Twinflame"] {
        let mut g = game();
        let t = perm(&mut g, P0, TITAN);
        cast_at(&mut g, P0, spell, t);
        let Some(k) = tokens(&g, P0).into_iter().find(|&t| face(&g, t) == TITAN) else {
            assert_eq!(spell, "Twinflame", "{spell} made no token"); // (its own option casts it)
            continue;
        };
        assert!(!g.perm(k).sick, "{spell}");
        let made = zones::token_copy_of(&mut g, P0, k, &[]).unwrap();
        assert!(!g.perm(made[0]).sick, "{spell}: a copy of the token");
    }
}
