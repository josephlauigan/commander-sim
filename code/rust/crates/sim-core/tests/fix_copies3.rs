//! Third repair of the copy cards: further cards of each class of defect the second review found (`adv_fix_copies2.rs`).
//! Seat 0 holds the copy card, seat 1 the other side.
#![allow(dead_code)]

use sim_core::ai::act::perform;
use sim_core::control::{Answer, Request};
use sim_core::engine::cast;
use sim_core::engine::stack;
use sim_core::engine::zones;
use sim_core::hooks::Opt;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SAKASHIMA: &str = "Sakashima the Impostor";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// a person at seat p who answers a question with the choice naming `word`, passes priority, and takes the first otherwise
fn person(g: &mut Game, word: &'static str) -> Arc<ScriptHuman> {
    person_at(g, P0, word)
}

fn person_at(g: &mut Game, p: PlayerId, word: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        r.choices.iter().position(|c| c.contains(word)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(p, h.clone());
    h.set_autopass("all");
    h
}

fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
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

fn the(g: &Game, p: PlayerId, c: CardId) -> PermId {
    all_perms(g, p)
        .into_iter()
        .find(|&m| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c))
        .expect("the card is on the battlefield")
}

fn opts(g: &mut Game, m: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(m).cd.unwrap()).and_then(|i| i.options).expect("the card has options");
    f(g, m, p, post).unwrap()
}

fn act(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

fn face(g: &Game, m: PermId) -> String {
    g.perm(m).cd.map_or_else(String::new, |c| g.db.get(c).name.to_string())
}

/// seat 0's Sakashima as a copy of seat 1's `name`, which then leaves
fn sakashima_as(word: &'static str, set: impl FnOnce(&mut Game) -> PermId) -> (Game, PermId) {
    let mut g = game();
    let t = set(&mut g);
    person(&mut g, word);
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the(&g, P0, c);
    assert_eq!(g.perm(m).name, SAKASHIMA);
    g.humans = sim_core::control::Humans::none();
    zones::leave(&mut g, t).unwrap();
    (g, m)
}

// ================================================================== abilities go by `ability_name`
#[test]
fn a_sakashima_trigger_doubler_still_doubles() {
    for name in ["Harmonic Prodigy", "Roaming Throne"] {
        let (g, _) = sakashima_as(name, |g| perm(g, P1, name));
        assert_eq!(stack::source_extra_ceiling(&g, P0), 1, "{name}");
    }
}

#[test]
fn sakashima_as_zilortha_keeps_the_unblocked_ability() {
    let ikoria = "Invasion of Ikoria // Zilortha, Apex of Ikoria";
    let (mut g, m) = sakashima_as("Zilortha", |g| {
        let z = perm(g, P1, ikoria);
        let x = g.perm_mut(z);
        x.data.set(DataKey::Anim, Val::Bool(true));
        x.name = "Zilortha, Apex of Ikoria";
        (x.pow, x.tgh) = (8, 8);
        z
    });
    assert_eq!(g.perm(m).name, SAKASHIMA);
    let b = perm(&mut g, P1, "Llanowar Elves");
    assert!(sim_core::impls::card_models3::zilortha_unblocked(&g, P0, m, b, false));
}

// ================================================================== a copy has no other face to transform to
#[test]
fn a_clone_of_infestation_expert_keeps_its_front_face_at_night() {
    let mut g = game();
    let expert = perm(&mut g, P1, "Infestation Expert");
    person(&mut g, "Infestation");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), "Infestation Expert");
    g.day_night = 1;
    for p in &mut g.players {
        p.spells_this_turn = 0;
    }
    sim_core::impls::titania::day_night_tick(&mut g, P0).unwrap();
    sim_core::impls::titania::day_night_tick(&mut g, P1).unwrap();
    assert_eq!(g.day_night, 2, "it is night");
    assert_eq!((g.perm(expert).pow, g.perm(expert).tgh), (4, 5), "the card transforms");
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (3, 4), "the copy does not");
}

#[test]
fn a_copy_of_journey_to_eternity_does_not_take_the_card_from_the_graveyard() {
    let journey = "Journey to Eternity // Atzal, Cave of Eternity";
    let mut g = game();
    let elves = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, journey);
    let other = g.db.id(journey).unwrap();
    g.player_mut(P0).gy.push(other);
    person(&mut g, "Journey");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), journey);
    zones::die(&mut g, elves, "destroy").unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(g.player(P0).gy.contains(&other), "the Journey card stays in the graveyard: it was not the copy");
    assert!(g.player(P0).gy.contains(&c), "Copy Enchantment goes to the graveyard");
    assert!(!all_perms(&g, P0).iter().any(|&l| face(&g, l) == journey), "no Atzal");
}

// ================================================================== the physical card moves and is remembered
#[test]
fn a_copy_artifact_mirage_mirror_gets_its_enchantment_type_back_and_leaves_as_copy_artifact() {
    let mut g = game();
    perm(&mut g, P1, "Mirage Mirror");
    person(&mut g, "Mirage Mirror");
    let c = cast_hand(&mut g, P0, "Copy Artifact");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    perm(&mut g, P1, "Archon of Cruelty");
    g.perm_mut(m).sick = false;
    lands(&mut g, P0, "Island", 2, false);
    let o = opts(&mut g, m, P0, Some(false));
    assert!(act(&mut g, P0, &o[0]));
    assert_eq!(face(&g, m), "Archon of Cruelty");
    sim_core::impls::alela::mirror_revert(&mut g).unwrap();
    assert_eq!(face(&g, m), "Mirage Mirror");
    assert!(sim_core::engine::values::ptypes(&g, m).has(sim_core::cards::Types::ENCHANTMENT));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.player(P0).gy.contains(&c), "the Copy Artifact card is in the graveyard");
}

#[test]
fn duplicant_takes_the_size_of_the_exiled_card_not_of_what_it_copied() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    g.active = Some(P1);
    person_at(&mut g, P1, "Grave Titan");
    let s = cast_hand(&mut g, P1, SAKASHIMA);
    let m = the(&g, P1, s);
    g.humans = sim_core::control::Humans::none();
    zones::leave(&mut g, titan).unwrap();
    g.active = Some(P0);
    let c = cast_hand(&mut g, P0, "Duplicant");
    let d = the(&g, P0, c);
    assert!(!g.perm(m).on_bf, "Duplicant exiled the Sakashima");
    let card = g.db.get(s);
    assert_eq!((g.perm(d).pow, g.perm(d).tgh), (card.pow, card.tgh));
}

// ================================================================== a token copy of a permanent keeps its exceptions
#[test]
fn a_metamorph_scute_swarm_makes_artifact_copies() {
    let mut g = game();
    lands(&mut g, P0, "Island", 6, false);
    let swarm = perm(&mut g, P1, "Scute Swarm");
    person(&mut g, "Scute");
    let c = cast_hand(&mut g, P0, "Phyrexian Metamorph");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    zones::leave(&mut g, swarm).unwrap();
    let land = hand(&mut g, P0, &["Forest"])[0];
    sim_core::engine::turn::play_land_card(&mut g, P0, land, "plays").unwrap();
    let token = all_perms(&g, P0).into_iter().find(|&t| g.perm(t).token).expect("a copy of the Swarm");
    assert_eq!(face(&g, token).as_str(), "Scute Swarm");
    let art = |g: &Game, t| sim_core::engine::values::ptypes(g, t).has(sim_core::cards::Types::ARTIFACT);
    assert!(art(&g, m) && art(&g, token), "\"it's an artifact in addition\" is copied with it");
}

#[test]
fn a_token_copy_of_a_card_is_doubled_once() {
    let mut g = game();
    perm(&mut g, P0, "Doubling Season");
    sim_core::impls::arzakon::lotus_token(&mut g, P0, PermId(0)).unwrap();
    assert_eq!(all_perms(&g, P0).into_iter().filter(|&t| g.perm(t).token).count(), 2);
}

// ================================================================== what entered this turn
#[test]
fn an_empowered_jace_and_an_animated_land_entered_this_turn() {
    let mut g = game();
    sim_core::impls::alela::empower(&mut g, P1, 1);
    let jace = sim_core::impls::alela::jace_token(&g, P1).unwrap();
    assert!(g.entered.iter().any(|e| e.1 == jace));
    let land = hand(&mut g, P1, &["Darksteel Citadel"])[0];
    sim_core::engine::turn::play_land_card(&mut g, P1, land, "plays").unwrap();
    let l = *g.player(P1).lands.last().unwrap();
    let stand_in = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
    person(&mut g, "Citadel");
    let c = cast_hand(&mut g, P0, "Sakashima's Protege");
    assert_eq!(face(&g, the(&g, P0, c)), "Darksteel Citadel", "{:?}", g.perm(stand_in).name);
}

// ================================================================== targeting: once per spell or ability
/// a Phantasmal Image of p's that shows `name`
fn image_of(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let a = perm(g, p, name);
    let c = cast_hand(g, p, "Phantasmal Image");
    let m = the(g, p, c);
    assert_eq!(face(g, m), name);
    zones::leave(g, a).unwrap();
    m
}

#[test]
fn damage_to_each_creature_targets_none_of_them() {
    for spell in ["Splatter Technique", "Ral and the Implicit Maze"] {
        let mut g = game();
        let m = image_of(&mut g, P1, "Llanowar Elves");
        g.perm_mut(m).data.set(DataKey::Indestr, Val::Bool(true)); // (so the damage itself does nothing)
        g.log = Some(vec![]);
        cast_hand(&mut g, P0, spell);
        assert!(g.perm(m).on_bf, "{spell}: an indestructible Image was sacrificed to a spell with no target");
    }
}

#[test]
fn a_triggered_ability_that_only_bounces_or_taps_sacrifices_the_image() {
    for card in ["Deluge Virtuoso", "Man-o'-War"] {
        let mut g = game();
        let m = image_of(&mut g, P1, "Grave Titan");
        let c = take(&mut g, P0, card);
        zones::enter(&mut g, P0, c, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(m).on_bf, "{card}");
    }
}

#[test]
fn a_warded_creature_is_paid_for_once() {
    // Soul Enervation's -4/-4: the ward was asked as it was targeted and again as the lethal shrink removed it
    let mut g = game();
    lands(&mut g, P0, "Swamp", 8, false);
    let t = perm(&mut g, P1, "Greenbelt Radical"); // 4/4, ward {2}
    let c = take(&mut g, P0, "Soul Enervation");
    zones::enter(&mut g, P0, c, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 2);
}
