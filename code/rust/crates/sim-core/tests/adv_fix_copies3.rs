//! Third adversarial round on the "enter as a copy" cards, token copies, targeting and copied Auras, written against
//! Oracle text and the Comprehensive Rules after the repairs of the second round (`adv_fix_copies2.rs`), not by their
//! author. A test marked `#[ignore = "adv: ..., open"]` fails for a real defect; the others are attacks that held.
//! Seat 0 holds the copy card, seat 1 the other side.
#![allow(dead_code)]

use sim_core::ai::act::perform;
use sim_core::control::{Answer, Humans, Request};
use sim_core::engine::life::check_state;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::zones::{self, Enter, Tokens};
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
    perm(&mut g, P0, ANGEL);
    perm(&mut g, P1, TITAN);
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
fn a_copied_ability_and_the_ability_are_each_asked_for_ward() {
    let (_, h, done) = rings_and_ward(&[]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("Rings of Brighthearth")), "{:?}", h.asked());
    assert_eq!((done, ward_questions(&h)), (2, 2));
}

/// "each creature" targets nothing, but a trigger that starts while it runs may: Juri's damage pays the Radical's ward
#[test]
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
fn a_loyalty_ability_that_taps_pays_ward() {
    for walker in ["Kaito, Bane of Nightmares", "Tamiyo, Field Researcher"] {
        let mut g = game();
        let t = perm(&mut g, P1, WARDED);
        let w = perm(&mut g, P0, walker);
        g.perm_mut(w).loyalty = Some(6);
        let o = opts(&mut g, w, P0, Some(false));
        let x = o.iter().find(|x| x.label.contains("tap")).unwrap_or_else(|| panic!("{walker} taps"));
        act(&mut g, P0, x);
        assert!(!g.perm(t).tapped, "{walker}: no mana for ward {{2}}");
    }
}

#[test]
fn a_loyalty_ability_that_taps_sacrifices_a_phantasmal_image() {
    for walker in ["Kaito, Bane of Nightmares", "Tamiyo, Field Researcher"] {
        let mut g = game();
        let m = image_of(&mut g, P1, TITAN);
        let w = perm(&mut g, P0, walker);
        g.perm_mut(w).loyalty = Some(6);
        let o = opts(&mut g, w, P0, Some(false));
        let x = o.iter().find(|x| x.label.contains("tap")).unwrap_or_else(|| panic!("{walker} taps"));
        act(&mut g, P0, x);
        assert!(!g.perm(m).on_bf, "{walker}");
    }
}

#[test]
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
fn a_mirage_mirror_copy_of_a_spark_double_is_not_legendary() {
    let mut g = game();
    perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let c = cast_hand(&mut g, P0, "Spark Double");
    let d = the(&g, P0, c);
    assert_eq!(face(&g, d), "Sheoldred, the Apocalypse");
    let mm = perm(&mut g, P0, "Mirage Mirror");
    lands(&mut g, P0, "Island", 2, false);
    let h = person_with(&mut g, P0, &[("become a copy of which", "Spark")]);
    let k = h.clone();
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::C, 2);
    let a = sim_core::human::gaps_c::abilities(&g, P0, mm, "Mirage Mirror").unwrap().remove(0);
    let _ = (a.act)(&mut g, P0, mm).unwrap();
    println!("{:?}", k.asked().iter().map(|r| (r.prompt.clone(), r.choices.clone())).collect::<Vec<_>>());
    assert_eq!(face(&g, mm), "Sheoldred, the Apocalypse");
    assert_eq!(named(&g, P0, "Sheoldred, the Apocalypse").len(), 3);
}

/// an AI's Mirage Mirror that copies a Metamorph's Angel is an artifact too
#[test]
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
fn a_cursed_mirror_that_is_a_mirage_mirror_is_a_cursed_mirror_again() {
    let mut g = game();
    perm(&mut g, P1, "Mirage Mirror");
    person_with(&mut g, P0, &[("copy", "Mirage")]);
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    let m = the(&g, P0, c);
    no_people(&mut g);
    if face(&g, m) == "Mirage Mirror" {
        let angel = card(&g, ANGEL);
        let _ = angel;
    }
    alela::mirror_revert(&mut g).unwrap();
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!(face(&g, m), "Cursed Mirror");
    assert_eq!(g.perm(m).real_card(), c);
}

// ================================================================== land Auras
/// Song of the Dryads leaves: the permanent is what it was
#[test]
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
    let c = cast_at(&mut g, P0, SONG, t);
    let l = *g.player(P0).lands.last().unwrap();
    sim_core::impls::fixes::destroy_land(&mut g, P0, l).unwrap();
    check_state(&mut g).unwrap();
    assert!(g.player(P1).gy.contains(&card));
    assert!(g.player(P0).gy.contains(&c));
}

// ================================================================== the reanimation Auras as cast
fn cast_reanimator(name: &str) -> (Game, CardId, CardId) {
    let mut g = game();
    let angel = take(&mut g, P1, ANGEL);
    g.player_mut(P1).gy.push(angel);
    let c = cast_with(&mut g, P0, name, Ctx { rean_target: Some(angel), rean_src: Some(P1), ..Ctx::default() });
    assert!(find_card(&g, P0, angel).is_some(), "{name} returns the Angel");
    (g, c, angel)
}

#[test]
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
    assert!(!sim_core::engine::combat::can_block(&g, m, a));
}

// ================================================================== enters triggers whose source has left
/// Fabricate (702.123a): "you may put N +1/+1 counters on it. If you don't, create N Servos": with it gone, Servos
#[test]
fn fabricate_makes_servos_when_the_source_has_left() {
    let mut g = game();
    let m = perm(&mut g, P0, "Marionette Master");
    let f = g.registry.get(g.perm(m).cd.unwrap()).and_then(|i| i.etb).unwrap();
    zones::leave(&mut g, m).unwrap();
    f(&mut g, m, P0, m).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(tokens(&g, P0).len(), 3);
}

// ================================================================== token copies
/// Jaxis: "It gains haste": not part of the copy effect, so a Clone of the token has no haste (707.2)
#[test]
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
fn a_stolen_led_goes_to_its_owners_graveyard() {
    let mut g = game();
    let m = perm(&mut g, P1, "Lion's Eye Diamond");
    let c = g.perm(m).real_card();
    sim_core::engine::control::gain_control(&mut g, P0, m, sim_core::engine::control::Duration::Permanent);
    assert!(sim_core::impls::mine::crack_led(&mut g, P0, &[], sim_core::engine::pool::Kind::B).unwrap());
    assert!(g.player(P1).gy.contains(&c) && !g.player(P0).gy.contains(&c));
}

#[test]
fn a_stolen_top_goes_to_its_owners_library() {
    let mut g = game();
    let m = perm(&mut g, P1, "Sensei's Divining Top");
    let c = g.perm(m).real_card();
    sim_core::engine::control::gain_control(&mut g, P0, m, sim_core::engine::control::Duration::Permanent);
    g.perm_mut(m).sick = false;
    let o = opts(&mut g, m, P0, None);
    if let Some(x) = o.iter().find(|x| x.label.contains("draw") || x.label.contains("Top")) {
        act(&mut g, P0, x);
        assert!(!g.player(P0).library.contains(&c), "the thief's library has the owner's Top");
    } else {
        panic!("no option {:?}", o.iter().map(|x| x.label.clone()).collect::<Vec<_>>());
    }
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
fn a_copied_lion_umbra_needs_a_modified_creature() {
    let mut g = game();
    perm(&mut g, P0, ANGEL);
    let c = copied_aura(&mut g, "Lion Umbra");
    assert!(find_card(&g, P0, c).is_none() && g.player(P0).gy.contains(&c), "the Angel is not modified");
}

/// "Enchant artifact or creature"
#[test]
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
