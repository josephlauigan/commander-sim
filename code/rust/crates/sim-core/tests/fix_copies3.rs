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

// ================================================================== Auras that make their host a land
#[test]
fn a_creature_made_a_land_keeps_its_card_and_its_aura_goes_with_it() {
    for aura in ["Song of the Dryads", "Imprisoned in the Moon"] {
        let mut g = game();
        let angel = perm(&mut g, P1, "Serra Angel");
        let card = g.perm(angel).real_card();
        let c = cast_hand_at_perm(&mut g, P0, aura, angel);
        let l = *g.player(P1).lands.last().unwrap();
        let a = the(&g, P0, c);
        assert_eq!(g.perm(a).attached, Some(l), "{aura}");
        sim_core::impls::fixes::destroy_land(&mut g, P1, l).unwrap();
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert!(!g.perm(a).on_bf && g.player(P0).gy.contains(&c), "{aura}: the Aura fell off");
        assert!(g.player(P1).gy.contains(&card), "{aura}: the Angel card, not a basic land, is in the graveyard");
    }
}

fn cast_hand_at_perm(g: &mut Game, p: PlayerId, name: &str, t: PermId) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

// ================================================================== Imposter Mech
fn creature(g: &Game, m: PermId) -> bool {
    g.is_creature(m)
}

fn mech_copy_of_an_angel() -> (Game, PermId, CardId) {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    token(&mut g, P0, 3);
    person(&mut g, "Serra Angel");
    let c = cast_hand(&mut g, P0, "Imposter Mech");
    let m = the(&g, P0, c);
    (g, m, c)
}

#[test]
fn imposter_mech_copies_a_creature_as_a_vehicle_that_is_not_one() {
    let (mut g, m, c) = mech_copy_of_an_angel();
    assert_eq!((face(&g, m).as_str(), creature(&g, m)), ("Serra Angel", false));
    assert_eq!(sim_core::engine::values::subtypes(&g, m), vec!["vehicle"]);
    assert!(sim_core::engine::values::is_artifact_perm(&g, m));
    assert!(sim_core::engine::values::ptypes(&g, m).has(sim_core::cards::Types::ARTIFACT));
    g.perm_mut(m).sick = false;
    sim_core::impls::t6_copies::crew_mechs(&mut g, P0).unwrap();
    assert!(creature(&g, m), "crew 3: an artifact creature");
    assert_eq!(sim_core::engine::values::epow(&g, m), 4);
    g.round += 1;
    sim_core::impls::rules2::uncrew(&mut g, P0);
    assert!(!creature(&g, m), "until end of turn");
    zones::leave(&mut g, m).unwrap();
    assert_eq!(g.perm(m).real_card(), c, "what goes to another zone is the Mech card");
}

#[test]
fn imposter_mech_copies_only_an_opponents_creature_and_crews_as_itself_otherwise() {
    let mut g = game();
    perm(&mut g, P0, "Serra Angel");
    let h = person(&mut g, "Serra Angel");
    let c = cast_hand(&mut g, P0, "Imposter Mech");
    let m = the(&g, P0, c);
    assert_eq!((face(&g, m).as_str(), creature(&g, m)), ("Imposter Mech", false));
    drop(h);
    g.perm_mut(m).sick = false;
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        sim_core::hooks::Event::Crew,
        sim_core::hooks::Call::Player { p: P0 },
    )
    .unwrap();
    assert!(creature(&g, m));
    assert_eq!(sim_core::engine::values::epow(&g, m), 3);
}

#[test]
fn a_copy_of_an_imposter_mech_copy_is_a_vehicle_too() {
    let (mut g, m, _) = mech_copy_of_an_angel();
    g.humans = sim_core::control::Humans::none();
    person_at(&mut g, P1, "Serra Angel");
    let c = hand(&mut g, P1, &["Sculpting Steel"])[0];
    g.active = Some(P1);
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    let k = the(&g, P1, c);
    assert_ne!(k, m);
    assert_eq!((face(&g, k).as_str(), creature(&g, k)), ("Serra Angel", false));
}

#[test]
fn the_ai_casts_imposter_mech_for_an_opponents_creature() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    token(&mut g, P0, 3);
    let c = hand(&mut g, P0, &["Imposter Mech"])[0];
    let prio = g.registry.get(c).and_then(|i| i.prio).expect("the AI has a priority for it");
    assert!(prio(&g, P0, c) > 0);
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(face(&g, the(&g, P0, c)), "Serra Angel");
}

// ================================================================== copies of Auras with no attach code
/// seat 1's `aura` on the battlefield (as a permanent to copy), then seat 0's Copy Enchantment
fn copy_the_aura(g: &mut Game, aura: &str, word: &'static str) -> CardId {
    perm(g, P1, aura);
    person(g, word);
    cast_hand(g, P0, "Copy Enchantment")
}

#[test]
fn a_copied_wild_growth_enchants_a_land_and_falls_with_it() {
    let mut g = game();
    let forest = lands(&mut g, P0, "Forest", 1, false)[0];
    let c = copy_the_aura(&mut g, "Wild Growth", "Wild Growth");
    let m = the(&g, P0, c);
    assert_eq!(g.perm(m).attached, Some(forest));
    sim_core::impls::fixes::destroy_land(&mut g, P0, forest).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.perm(m).on_bf && g.player(P0).gy.contains(&c));
}

#[test]
fn a_copied_aura_with_no_code_is_on_something_it_can_enchant() {
    for (aura, host) in [("Control Magic", "Serra Angel"), ("Utopia Sprawl", "Forest")] {
        let mut g = game();
        let h = if host == "Forest" { lands(&mut g, P0, host, 1, false)[0] } else { perm(&mut g, P1, host) };
        let c = copy_the_aura(&mut g, aura, aura);
        assert_eq!(g.perm(the(&g, P0, c)).attached, Some(h), "{aura}");
    }
    // nothing to enchant: the card goes to the graveyard
    let mut g = game();
    let c = copy_the_aura(&mut g, "Utopia Sprawl", "Utopia Sprawl");
    assert!(g.player(P0).gy.contains(&c), "no Forest");
}

#[test]
fn a_copy_of_animate_dead_returns_the_chosen_creature_and_takes_it_along_when_it_leaves() {
    for (aura, pt, tapped) in [("Animate Dead", (3, 4), false), ("Dance of the Dead", (5, 5), true)] {
        let mut g = game();
        let angel = take(&mut g, P1, "Serra Angel");
        g.player_mut(P1).gy.push(angel);
        let c = copy_the_aura(&mut g, aura, aura);
        let m = the(&g, P0, c);
        let t = the(&g, P0, angel);
        assert_eq!(g.perm(m).attached, Some(t), "{aura}");
        assert_eq!((sim_core::engine::values::epow(&g, t), sim_core::engine::values::etgh(&g, t)), pt, "{aura}");
        assert_eq!(g.perm(t).tapped, tapped, "{aura}");
        zones::leave(&mut g, m).unwrap();
        assert!(!g.perm(t).on_bf && g.player(P1).gy.contains(&angel), "{aura}: sacrificed");
    }
}

#[test]
fn a_copy_of_dance_of_the_dead_untaps_its_creature_only_for_one_and_a_black() {
    let mut g = game();
    let angel = take(&mut g, P1, "Serra Angel");
    g.player_mut(P1).gy.push(angel);
    let c = copy_the_aura(&mut g, "Dance of the Dead", "Dance of the Dead");
    let t = the(&g, P0, angel);
    let _ = c;
    sim_core::impls::common::dance_upkeep(&mut g, P0).unwrap();
    assert!(g.perm(t).tapped, "no mana");
    g.humans = sim_core::control::Humans::none();
    lands(&mut g, P0, "Swamp", 2, false);
    sim_core::impls::common::dance_upkeep(&mut g, P0).unwrap();
    assert!(!g.perm(t).tapped);
}

#[test]
fn a_copy_of_animate_dead_with_no_creature_card_is_put_into_the_graveyard() {
    let mut g = game();
    let c = copy_the_aura(&mut g, "Animate Dead", "Animate Dead");
    assert!(g.player(P0).gy.contains(&c));
}

// ================================================================== targeted effects that are not removal
/// an ability that only pumps, taps or prevents still targets: a Phantasmal Image is sacrificed
#[test]
fn a_tapper_and_a_saga_chapter_that_target_sacrifice_the_image() {
    let mut g = game();
    let img = image_of(&mut g, P0, "Serra Angel");
    sim_core::impls::mine::spider_chapter2(&mut g, P1, img).unwrap();
    assert!(!g.perm(img).on_bf, "Old Fat Spider's chapter II targets");

    let mut g = game();
    let img = image_of(&mut g, P0, "Serra Angel");
    perm(&mut g, P1, "Opposition");
    token(&mut g, P1, 1);
    g.perm_mut(img).sick = false;
    g.active = Some(P0);
    sim_core::impls::alela::opposition_precombat(&mut g, P1).unwrap();
    assert!(!g.perm(img).on_bf, "Opposition's tap targets");
}
