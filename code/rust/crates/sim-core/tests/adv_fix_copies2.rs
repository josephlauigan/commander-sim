//! Second adversarial round on the "enter as a copy" cards and the token copy spells, written against their Oracle text
//! and the Comprehensive Rules after the repairs of the first round (`adv_fix_copies.rs`), not by their author. A test
//! marked `#[ignore = "adv: ..., open"]` fails for a real defect; the others are attacks that held.
//! Seat 0 holds the copy card, seat 1 the other side.
#![allow(dead_code)]

use sim_core::ai::act::perform;
use sim_core::control::{Answer, Request};
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::values::{epow, etgh, has_type};
use sim_core::engine::zones::{self, Enter, Tokens};
use sim_core::engine::{cast, combat, removal, stack};
use sim_core::hooks::Opt;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{alela, combos};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SAKASHIMA: &str = "Sakashima the Impostor";
const IMAGE: &str = "Phantasmal Image";
const ANGEL: &str = "Serra Angel";
const TITAN: &str = "Grave Titan";
const PHOTO: &str = "Flash Photography";
const LANDING: &str = "Legion's Landing // Adanto, the First Fort";

// ------------------------------------------------------------------ helpers
fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// a person at seat p who answers a question with the choice naming `word`, passes priority, and takes the first otherwise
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

fn person(g: &mut Game, word: &'static str) -> Arc<ScriptHuman> {
    person_at(g, P0, word)
}

/// a person at seat 0 who declines every copy (the last choice of a copy question)
fn decliner(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.prompt.contains("copy") { Answer::Pick(r.choices.len() - 1) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

fn copy_questions(h: &ScriptHuman) -> Vec<Request> {
    h.asked().into_iter().filter(|r| r.prompt.contains("copy")).collect()
}

fn cast_with(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    c
}

fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    cast_with(g, p, name, Ctx::default())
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

/// the permanent on p's side that is really card c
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

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

fn commander(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    set_commander(g, p, name);
    let m = perm(g, p, name);
    g.player_mut(p).cmd_in_zone = false;
    g.perm_mut(m).is_cmd = true;
    m
}

fn legendary(g: &Game, m: PermId) -> bool {
    sim_core::cardcode::is_legendary(g, m)
}

/// A person casts the copy card at seat 0 and selects `name` on seat 1's side.
fn copied(card: &str, name: &str) -> (Game, CardId, PermId) {
    let mut g = game();
    perm(&mut g, P1, name);
    let h = person(&mut g, name_part(name));
    let c = cast_hand(&mut g, P0, card);
    assert!(!copy_questions(&h).is_empty(), "{card} asks");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), name);
    (g, c, m)
}

fn name_part(name: &str) -> &'static str {
    sim_core::sym::intern(name.split(" //").next().unwrap())
}

fn opts(g: &mut Game, m: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(m).cd.unwrap()).and_then(|i| i.options).expect("the card has options");
    f(g, m, p, post).unwrap()
}

fn hand_opts(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("hand options");
    f(g, c, p, post).unwrap()
}

fn act(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

fn enters(g: &mut Game, p: PlayerId, name: &str) -> (CardId, PermId) {
    let c = take(g, p, name);
    let m = zones::enter(g, p, c, Enter::default()).unwrap();
    (c, m)
}

fn tokens(g: &Game, p: PlayerId) -> Vec<PermId> {
    all_perms(g, p).into_iter().filter(|&m| g.perm(m).token).collect()
}

/// every zone where card c is, over all players (a permanent counts through its physical card)
fn places(g: &Game, c: CardId) -> usize {
    g.players
        .iter()
        .map(|q| {
            q.hand.iter().chain(q.library.iter()).chain(q.gy.iter()).chain(q.exile.iter()).filter(|&&x| x == c).count()
                + find_all(g, q.id, c)
        })
        .sum()
}

fn find_all(g: &Game, p: PlayerId, c: CardId) -> usize {
    all_perms(g, p).into_iter().filter(|&m| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c)).count()
}

/// an AI's copy card at seat p that has nothing to copy but `target`
fn image_of(g: &mut Game, p: PlayerId, target: &str) -> PermId {
    let a = perm(g, p, target);
    let c = cast_hand(g, p, IMAGE);
    let m = the(g, p, c);
    assert_eq!(face(g, m), target);
    zones::leave(g, a).unwrap();
    m
}

// ================================================================== the AI's choices
/// 704.5j: a token copy of its own commander goes to the legend rule at once
#[test]
#[ignore = "adv: the AI flashes in a copy of its own legend, which the legend rule takes, open"]
fn the_ai_does_not_flash_photography_its_own_commander_at_instant_speed() {
    let mut g = game();
    commander(&mut g, P0, "Sheoldred, the Apocalypse");
    let c = hand(&mut g, P0, &[PHOTO])[0];
    lands(&mut g, P0, "Island", 4, false);
    g.active = Some(P1);
    let o = hand_opts(&mut g, c, P0, None);
    assert!(o.is_empty(), "{:?}", o.iter().map(|x| &x.label).collect::<Vec<_>>());
}

#[test]
fn flash_photography_at_instant_speed_still_copies_a_good_nonlegend() {
    let mut g = game();
    perm(&mut g, P0, TITAN);
    let c = hand(&mut g, P0, &[PHOTO])[0];
    lands(&mut g, P0, "Island", 4, false);
    g.active = Some(P1);
    let o = hand_opts(&mut g, c, P0, None);
    assert_eq!(o.len(), 1);
    assert!(act(&mut g, P0, &o[0]));
    assert_eq!(named(&g, P0, TITAN).len(), 2);
}

/// The AI that casts a token copy spell targets something too: a Phantasmal Image is sacrificed (and then the spell has
/// no target)
#[test]
#[ignore = "adv: the AI's token copy spells carry no target, so an Image is not sacrificed, open"]
fn an_ais_heat_shimmer_on_a_phantasmal_image_sacrifices_it() {
    let mut g = game();
    let m = image_of(&mut g, P1, TITAN);
    cast_hand(&mut g, P0, "Heat Shimmer");
    let t = tokens(&g, P0).into_iter().filter(|&t| face(&g, t) == TITAN).count();
    assert!(!(g.perm(m).on_bf && t == 1), "the Image was copied by a spell that targets it, and stayed");
}

// ================================================================== lands
/// Flash Photography on one's own Gaea's Cradle: two legendary lands of one name (704.5j)
#[test]
#[ignore = "adv: the legend rule skips token lands, open"]
fn a_token_copy_of_a_legendary_land_meets_the_legend_rule() {
    let mut g = game();
    let l = lands(&mut g, P0, "Gaea's Cradle", 1, false)[0];
    cast_with(&mut g, P0, PHOTO, Ctx { target: Some(l), ..Ctx::default() });
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(named(&g, P0, "Gaea's Cradle").len(), 1);
}

/// A person's Copy Enchantment copies `aura` (Imprisoned in the Moon, Song of the Dryads) and enchants Nykthos, one of
/// seat 1's five lands
fn aura_copy_on_a_land(aura: &'static str) -> (Game, PermId) {
    let mut g = game();
    lands(&mut g, P1, "Forest", 3, false);
    lands(&mut g, P1, "Nykthos, Shrine to Nyx", 1, false);
    lands(&mut g, P1, "Swamp", 1, false);
    let t = perm(&mut g, P0, ANGEL);
    cast_with(&mut g, P1, aura, Ctx { target: Some(t), ..Ctx::default() });
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let w = if r.prompt.contains("enchant what") { "Nykthos" } else { aura };
        r.choices.iter().position(|c| c.contains(w)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    let m = the(&g, P0, c);
    assert!(h.asked().iter().any(|r| r.prompt.contains("enchant what")), "{aura}");
    g.humans = sim_core::control::Humans::none();
    (g, m)
}

#[test]
#[ignore = "adv: a copied land Aura on a land leaves the old land listed beside the new one, open"]
fn a_copied_land_aura_does_not_give_its_victim_a_land() {
    for aura in ["Imprisoned in the Moon", "Song of the Dryads"] {
        let (g, _) = aura_copy_on_a_land(aura);
        let on = g.player(P1).lands.iter().map(|&l| (face(&g, l), g.perm(l).on_bf)).collect::<Vec<_>>();
        assert_eq!(on.len(), 5, "{aura}: {on:?}");
        assert!(on.iter().all(|x| x.1), "{aura}: a land that left is still listed: {on:?}");
    }
}

#[test]
#[ignore = "adv: a copied land Aura stays when its land leaves, open"]
fn a_copied_land_aura_is_attached_to_the_land_it_made() {
    for aura in ["Imprisoned in the Moon", "Song of the Dryads"] {
        let (mut g, m) = aura_copy_on_a_land(aura);
        let host = g.perm(m).attached.unwrap_or_else(|| panic!("{aura}: attached to nothing"));
        assert!(g.perm(host).on_bf, "{aura}: attached to an object that left the battlefield");
        // the land leaves: the Aura goes with it, as the Copy Enchantment card
        sim_core::engine::turn::remove_land(&mut g, P1, host, Some(zones::Zone::Gy));
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert!(!g.perm(m).on_bf, "{aura}");
    }
}

/// the AI's, with only lands on the other side
#[test]
fn the_ais_copied_land_aura_does_not_give_its_victim_a_land() {
    let mut g = game();
    let t = perm(&mut g, P0, ANGEL);
    lands(&mut g, P1, "Forest", 3, false);
    cast_with(&mut g, P1, "Imprisoned in the Moon", Ctx { target: Some(t), ..Ctx::default() });
    let c = take(&mut g, P0, "Copy Enchantment");
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    assert_eq!(
        g.player(P1).lands.len(),
        3,
        "copy: {:?}",
        all_perms(&g, P0).iter().map(|&m| face(&g, m)).collect::<Vec<_>>()
    );
}

// ================================================================== transforming (701.28c)
fn attack_with_three(g: &mut Game, p: PlayerId, d: PlayerId) {
    let atk: Vec<PermId> = (0..3).map(|_| token(g, p, 2)).collect();
    combat::attack_triggers(g, p, &atk, d).unwrap();
    stack::settle_stack(g).unwrap();
}

fn adantos(g: &Game, p: PlayerId) -> usize {
    named(g, p, "Adanto, the First Fort").len()
}

#[test]
#[ignore = "adv: a copy of Legion's Landing becomes a real Adanto and its card is lost, open"]
fn a_copy_of_legions_landing_does_not_transform() {
    let mut g = game();
    perm(&mut g, P1, LANDING);
    person(&mut g, "Legion's Landing");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), LANDING);
    attack_with_three(&mut g, P0, P1);
    assert_eq!(adantos(&g, P0), 0, "a Copy Enchantment is not a double-faced card");
    assert_eq!(places(&g, c), 1, "the Copy Enchantment card is somewhere");
}

const KEEPER: &str = "Bloodline Keeper // Lord of Lineage";

#[test]
#[ignore = "adv: a Clone of Bloodline Keeper transforms, open"]
fn a_clone_of_bloodline_keeper_does_not_transform() {
    let mut g = game();
    perm(&mut g, P1, KEEPER);
    person(&mut g, "Bloodline Keeper");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    zones::make_tokens(&mut g, P0, Tokens { types: vec!["vampire"], ..Tokens::new(5, 1) }).unwrap();
    lands(&mut g, P0, "Swamp", 1, false);
    let o = opts(&mut g, m, P0, Some(false));
    if let Some(x) = o.iter().find(|x| x.label.contains("transform")) {
        act(&mut g, P0, x);
    }
    assert!(!g.perm(m).data.truthy(DataKey::Lord), "a Clone is not a double-faced card");
}

const VENAT: &str = "Venat, Heart of Hydaelyn // Hydaelyn, the Mothercrystal";

#[test]
#[ignore = "adv: a Clone of Venat transforms, open"]
fn a_clone_of_venat_exiles_but_does_not_transform() {
    let mut g = game();
    perm(&mut g, P1, VENAT);
    person(&mut g, "Venat");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    g.perm_mut(m).sick = false;
    perm(&mut g, P1, TITAN);
    lands(&mut g, P0, "Swamp", 7, false);
    let o = opts(&mut g, m, P0, Some(false));
    assert!(act(&mut g, P0, &o[0]));
    assert!(!g.perm(m).data.truthy(DataKey::Hydaelyn), "a Clone is not a double-faced card");
}

const KEFKA: &str = "Kefka, Court Mage // Kefka, Ruler of Ruin";

#[test]
#[ignore = "adv: a Clone of Kefka transforms, open"]
fn a_clone_of_kefka_makes_them_sacrifice_but_does_not_transform() {
    let mut g = game();
    perm(&mut g, P1, KEFKA);
    person(&mut g, "Kefka");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    lands(&mut g, P0, "Swamp", 8, false);
    assert!(sim_core::impls::mine::kefka_ruin_go(&mut g, m, P0, 0).unwrap());
    assert!(!g.perm(m).data.truthy(DataKey::Ruin), "a Clone is not a double-faced card");
}

#[test]
#[ignore = "adv: a Clone of Docent of Perfection transforms, open"]
fn a_clone_of_docent_of_perfection_does_not_transform() {
    let docent = "Docent of Perfection // Final Iteration";
    let mut g = game();
    perm(&mut g, P1, docent);
    person(&mut g, "Docent");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    let w = zones::make_tokens(&mut g, P0, Tokens { types: vec!["wizard"], ..Tokens::new(3, 1) }).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(epow(&g, w[0]), 1, "Final Iteration's +2/+1 needs a transformed Docent: {:?}", face(&g, m));
}

/// Journey to Eternity as a copy: "return this card to the battlefield transformed": the card is a Copy Enchantment
#[test]
fn a_copy_of_journey_to_eternity_returns_no_atzal() {
    let journey = "Journey to Eternity // Atzal, Cave of Eternity";
    let mut g = game();
    let a = perm(&mut g, P1, TITAN);
    let own = perm(&mut g, P0, ANGEL);
    let _ = cast_with(&mut g, P1, journey, Ctx { target: Some(a), host: Some(a), ..Ctx::default() });
    person(&mut g, "Journey");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    let m = the(&g, P0, c);
    assert_eq!((face(&g, m).as_str(), g.perm(m).attached), (journey, Some(own)));
    zones::die(&mut g, own, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).lands.is_empty(), "no Atzal from a Copy Enchantment");
    assert_eq!(places(&g, c), 1);
}

// ================================================================== the engine's names: a Sakashima copy keeps the abilities
fn sakashima_as(name: &str) -> (Game, CardId, PermId) {
    let mut g = game();
    perm(&mut g, P1, name);
    person(&mut g, name_part(name));
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the(&g, P0, c);
    assert_eq!((face(&g, m).as_str(), g.perm(m).name), (name, SAKASHIMA));
    g.humans = sim_core::control::Humans::none();
    (g, c, m)
}

#[test]
#[ignore = "adv: the sacrifice ward is looked up by the permanent's name, open"]
fn sakashima_as_emrakul_has_wards_sacrifice_three() {
    let (g, _, m) = sakashima_as("Emrakul, the Exigent Doom");
    assert_eq!(sim_core::engine::ward::sac_ward_n(&g, m), Some(3));
}

/// the option the real card has in this position, and Sakashima's
fn both_options(name: &str, set: impl Fn(&mut Game), post: Option<bool>) -> (usize, usize) {
    let mut g = game();
    let m = perm(&mut g, P0, name);
    g.perm_mut(m).sick = false;
    set(&mut g);
    let real = opts(&mut g, m, P0, post).len();
    let (mut g, _, m) = sakashima_as(name);
    let gone = named(&g, P1, name)[0];
    zones::leave(&mut g, gone).unwrap();
    g.perm_mut(m).sick = false;
    set(&mut g);
    (real, opts(&mut g, m, P0, post).len())
}

/// the copied abilities work whatever the copy is called (201.5: a card's own name in its text means "this object")
#[test]
#[ignore = "adv: galadriel.rs looks the ability up by the permanent's name, open"]
fn sakashima_as_errant_doomsayers_can_tap() {
    let set = |g: &mut Game| {
        let a = perm(g, P0, "Llanowar Elves");
        g.perm_mut(a).sick = false;
        let b = perm(g, P1, "Llanowar Elves");
        g.perm_mut(b).sick = false;
    };
    assert_eq!(both_options("Errant Doomsayers", set, Some(false)), (1, 1));
}

/// the AI's taps before another player's combat: `precombat` finds the tapper by its card and then looks its cost up by
/// the permanent's name
#[test]
#[ignore = "adv: galadriel::precombat panics on a Sakashima that is a tapper, open"]
fn a_sakashima_tapper_does_not_crash_the_next_combat() {
    let (mut g, _, m) = sakashima_as("Errant Doomsayers");
    g.perm_mut(m).sick = false;
    g.active = Some(P1);
    sim_core::impls::galadriel::precombat(&mut g, P0).unwrap();
}

#[test]
#[ignore = "adv: galadriel.rs looks the ability up by the permanent's name, open"]
fn sakashima_as_lawbringer_exiles_a_red_creature() {
    let set = |g: &mut Game| {
        perm(g, P1, "Shivan Dragon");
    };
    assert_eq!(both_options("Lawbringer", set, Some(true)), (1, 1));
}

#[test]
#[ignore = "adv: galadriel.rs looks the ability up by the permanent's name, open"]
fn sakashima_as_ramosian_sergeant_searches() {
    let set = |g: &mut Game| {
        lands(g, P0, "Plains", 4, false);
        let c = take(g, P0, "Errant Doomsayers");
        g.player_mut(P0).library.push(c);
    };
    assert_eq!(both_options("Ramosian Sergeant", set, Some(true)), (1, 1));
}

#[test]
#[ignore = "adv: the copied back face overwrites Sakashima's name, open"]
fn sakashima_as_zilortha_is_named_sakashima() {
    let ikoria = "Invasion of Ikoria // Zilortha, Apex of Ikoria";
    let mut g = game();
    let z = perm(&mut g, P1, ikoria);
    {
        let x = g.perm_mut(z);
        x.data.set(DataKey::Anim, Val::Bool(true));
        x.name = "Zilortha, Apex of Ikoria";
        (x.pow, x.tgh) = (8, 8);
    }
    person(&mut g, "Zilortha");
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the(&g, P0, c);
    assert_eq!((g.perm(m).name, epow(&g, m)), (SAKASHIMA, 8));
}

// ================================================================== physical cards
/// Mirage Mirror's effect on a Sculpting Steel that is a copy of Mirage Mirror: the card is the Sculpting Steel
#[test]
#[ignore = "adv: a Mirage Mirror copy forgets its physical card, open"]
fn a_steel_that_is_a_mirage_mirror_stays_the_steel_card() {
    let mut g = game();
    perm(&mut g, P1, "Mirage Mirror");
    person(&mut g, "Mirage Mirror");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    perm(&mut g, P1, "Archon of Cruelty");
    g.perm_mut(m).sick = false;
    lands(&mut g, P0, "Island", 2, false);
    let o = opts(&mut g, m, P0, Some(false));
    assert!(act(&mut g, P0, &o[0]));
    assert_eq!(face(&g, m), "Archon of Cruelty");
    alela::mirror_revert(&mut g).unwrap();
    assert_eq!(face(&g, m), "Mirage Mirror");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c), "the Sculpting Steel card is in the graveyard");
}

/// ... and with the copied Archon in the ability's window: it dies while it is the Archon
#[test]
#[ignore = "adv: a Mirage Mirror copy forgets its physical card, open"]
fn a_steel_mirage_mirror_that_dies_as_the_archon_is_the_steel_card() {
    let mut g = game();
    perm(&mut g, P1, "Mirage Mirror");
    person(&mut g, "Mirage Mirror");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    perm(&mut g, P1, "Archon of Cruelty");
    g.perm_mut(m).sick = false;
    lands(&mut g, P0, "Island", 2, false);
    let o = opts(&mut g, m, P0, Some(false));
    assert!(act(&mut g, P0, &o[0]));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c), "the Sculpting Steel card is in the graveyard");
}

/// "return a creature card put into a graveyard this way": the only card is the Clone, not the card it was a copy of
#[test]
#[ignore = "adv: Necromantic Selection looks for the copied card, not the Clone, open"]
fn necromantic_selection_returns_the_clone_card() {
    let mut g = game();
    let a = perm(&mut g, P1, TITAN);
    person_at(&mut g, P1, TITAN);
    let c = cast_hand(&mut g, P1, "Clone");
    g.humans = sim_core::control::Humans::none();
    zones::die(&mut g, a, "destroy").unwrap(); // (the Titan card was in the graveyard before the spell)
    let titan = card(&g, TITAN);
    assert!(in_gy(&g, P1, titan));
    cast_hand(&mut g, P0, "Necromantic Selection");
    assert!(in_gy(&g, P1, titan), "that Titan was not put into the graveyard this way");
    assert_eq!(places(&g, c), 1);
}

// ================================================================== token copies made by abilities (707.9b)
#[test]
#[ignore = "adv: Kiki-Jiki's token loses the copy exceptions, open"]
fn kiki_jikis_copy_of_a_spark_doubled_legend_is_not_legendary() {
    let mut g = game();
    perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let d = cast_hand(&mut g, P0, "Spark Double");
    let dm = the(&g, P0, d);
    assert!(!legendary(&g, dm));
    let k = perm(&mut g, P0, "Kiki-Jiki, Mirror Breaker");
    g.perm_mut(k).sick = false;
    // Kiki-Jiki targets the nonlegendary copy
    assert!(perform(&mut g, P0, &kiki(k, dm)).unwrap());
    sim_core::engine::life::check_state(&mut g).unwrap();
    let toks: Vec<PermId> =
        tokens(&g, P0).into_iter().filter(|&t| face(&g, t) == "Sheoldred, the Apocalypse").collect();
    assert_eq!(toks.len(), 1, "the token copies \"it isn't legendary\" too");
}

fn kiki(k: PermId, t: PermId) -> sim_core::hooks::Action {
    let mut probe = game();
    let kk = perm(&mut probe, P0, "Kiki-Jiki, Mirror Breaker");
    probe.perm_mut(kk).sick = false;
    perm(&mut probe, P0, TITAN);
    let o = opts(&mut probe, kk, P0, Some(false)).remove(0);
    match o.act.unwrap() {
        sim_core::hooks::Action::Ability { f, .. } => sim_core::hooks::Action::Ability { src: k, f, arg: t.0 as i64 },
        a => panic!("{a:?}"),
    }
}

#[test]
#[ignore = "adv: Kiki-Jiki's token loses the copy exceptions, open"]
fn kiki_jikis_copy_of_a_mockingbird_is_a_bird() {
    let mut g = game();
    let a = perm(&mut g, P0, ANGEL);
    let b = cast_with(&mut g, P0, "Mockingbird", Ctx { x: 5, target: Some(a), ..Ctx::default() });
    let bm = the(&g, P0, b);
    let k = perm(&mut g, P0, "Kiki-Jiki, Mirror Breaker");
    g.perm_mut(k).sick = false;
    assert!(perform(&mut g, P0, &kiki(k, bm)).unwrap());
    let t = tokens(&g, P0).into_iter().find(|&t| face(&g, t) == ANGEL).expect("the token");
    assert!(has_type(&g, t, "bird"), "Mockingbird's Bird is a copiable value");
}

// ================================================================== what entered this turn
#[test]
#[ignore = "adv: an amassed Army is not recorded as entered, open"]
fn protege_can_choose_an_army_made_this_turn() {
    let mut g = game();
    zones::amass(&mut g, P1, 6).unwrap();
    let army = g.player(P1).perms[0];
    assert!(g.perm(army).army);
    let h = person(&mut g, "Army");
    let c = take(&mut g, P0, "Sakashima's Protege");
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    assert!(!copy_questions(&h).is_empty(), "the Army entered this turn");
}

// ================================================================== the Phantasmal Image trigger
/// "Volcanic Torrent deals X damage to each creature and planeswalker your opponents control": it targets nothing
#[test]
#[ignore = "adv: damage to each creature sacrifices an Image as if it were targeted, open"]
fn volcanic_torrent_does_not_target_an_image() {
    let mut g = game();
    let m = image_of(&mut g, P1, "Llanowar Elves");
    g.perm_mut(m).data.set(DataKey::Indestr, Val::Bool(true)); // (so the damage itself does nothing)
    g.player_mut(P0).library.clear();
    cast_hand(&mut g, P0, "Volcanic Torrent");
    assert!(g.perm(m).on_bf, "an indestructible Image was sacrificed to a spell with no target");
}

/// how many times the Image's trigger went on the stack while f ran
fn image_triggers(g: &mut Game, f: impl FnOnce(&mut Game)) -> usize {
    g.log = Some(vec![]);
    f(g);
    g.log.take().unwrap().iter().filter(|l| l.contains("Phantasmal Image became a target")).count()
}

#[test]
fn an_opponents_removal_spell_sacrifices_the_image_once() {
    for spell in ["Swords to Plowshares", "Unsummon", "Lightning Bolt"] {
        let mut g = game();
        let m = image_of(&mut g, P1, TITAN);
        let c = hand(&mut g, P0, &[spell])[0];
        lands(&mut g, P0, "Plains", 1, false);
        lands(&mut g, P0, "Island", 1, false);
        lands(&mut g, P0, "Mountain", 1, false);
        let life = g.player(P1).life;
        let n = image_triggers(&mut g, |g| {
            sim_core::ai::brain::cast_removal(g, P0, c, &[m], 0, None).unwrap();
            stack::settle_stack(g).unwrap();
        });
        assert_eq!((n, g.perm(m).on_bf), (1, false), "{spell}");
        assert_eq!(g.player(P1).life, life, "{spell}: sacrificed, not exiled by the spell (no life from Swords)");
        let i = card(&g, IMAGE);
        assert!(in_gy(&g, P1, i), "{spell}: the Image card is in the graveyard, not in exile or hand");
    }
}

/// a wipe or an edict targets no creature
#[test]
fn a_wipe_and_an_edict_are_no_target() {
    let mut g = game();
    let m = image_of(&mut g, P1, "Blightsteel Colossus");
    let n = image_triggers(&mut g, |g| {
        cast_hand(g, P0, "Damnation");
    });
    assert_eq!((n, g.perm(m).on_bf), (0, true), "Damnation: the copied indestructible holds");
}

/// a triggered ability that targets it (Ravenous Chupacabra), and two in a row
#[test]
fn a_triggered_ability_that_targets_the_image_sacrifices_it_once() {
    let mut g = game();
    let m = image_of(&mut g, P1, TITAN);
    let n = image_triggers(&mut g, |g| {
        let c = take(g, P0, "Ravenous Chupacabra");
        zones::enter(g, P0, c, Enter { was_cast: true, ..Enter::default() }).unwrap();
        stack::settle_stack(g).unwrap();
    });
    assert_eq!((n, g.perm(m).on_bf), (1, false));
}

/// equipping it is targeting it
#[test]
fn a_person_equipping_the_image_sacrifices_it_once() {
    let mut g = game();
    let m = image_of(&mut g, P0, TITAN);
    let e = perm(&mut g, P0, "Lightning Greaves");
    let n = image_triggers(&mut g, |g| {
        let _ = sim_core::dsl::equip(g, P0, e, m, 0);
    });
    assert_eq!((n, g.perm(m).on_bf), (1, false));
}

// ================================================================== Rhystic Study
#[test]
fn two_studies_ask_a_person_twice_and_draw_only_for_what_is_unpaid() {
    let mut g = game();
    perm(&mut g, P1, "Rhystic Study");
    person_at(&mut g, P1, "Rhystic Study");
    cast_hand(&mut g, P1, "Copy Enchantment");
    g.humans = sim_core::control::Humans::none();
    assert_eq!(named(&g, P1, "Rhystic Study").len(), 2);
    let h = person(&mut g, "no such word");
    let before = g.player(P1).hand.len();
    lands(&mut g, P0, "Forest", 5, false);
    cast_hand(&mut g, P0, "Llanowar Elves");
    let asked = h.asked().iter().filter(|r| r.prompt.contains("pay {1}?")).count();
    let drawn = g.player(P1).hand.len() - before;
    let paid = g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert_eq!(asked, 2, "{:?}", h.asked().iter().map(|r| r.prompt.clone()).collect::<Vec<_>>());
    assert_eq!(drawn + paid, 2, "each trigger is paid or draws: drew {drawn}, paid {paid}");
}

/// the last card is drawn by the first trigger: the game ends or the player loses, and nothing panics
#[test]
fn a_study_player_that_decks_itself_stops() {
    let mut g = game();
    perm(&mut g, P1, "Rhystic Study");
    person_at(&mut g, P1, "Rhystic Study");
    cast_hand(&mut g, P1, "Copy Enchantment");
    g.humans = sim_core::control::Humans::none();
    let one = g.player(P1).library[0];
    g.player_mut(P1).library = vec![one].into_iter().collect();
    cast_hand(&mut g, P0, "Llanowar Elves");
    assert!(g.player(P1).library.is_empty());
}

// ================================================================== chains of copies
/// Every order of four copy cards over Serra Angel: the last one has every exception of the ones before (707.9b)
#[test]
fn the_exceptions_pile_up_in_every_order() {
    let cards = [IMAGE, "Phyrexian Metamorph", "Sakashima's Student", "Flesh Duplicate"];
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                if a == b || b == c || a == c {
                    continue;
                }
                let mut g = game();
                let mut last = perm(&mut g, P0, ANGEL);
                for i in [a, b, c] {
                    let m = {
                        let cc = cast_hand(&mut g, P0, cards[i]);
                        the(&g, P0, cc)
                    };
                    zones::leave(&mut g, last).unwrap();
                    last = m;
                }
                let has = |i: usize| [a, b, c].contains(&i);
                let what = [a, b, c].map(|i| cards[i]).join(" > ");
                assert_eq!(face(&g, last), ANGEL, "{what}");
                assert!(has_type(&g, last, "angel"), "{what}");
                assert_eq!(has_type(&g, last, "illusion"), has(0), "{what}");
                assert_eq!(g.perm(last).exc.shy, has(0), "{what}");
                assert_eq!(
                    sim_core::engine::values::ptypes(&g, last).has(sim_core::cards::Types::ARTIFACT),
                    has(1),
                    "{what}"
                );
                assert_eq!(has_type(&g, last, "ninja"), has(2), "{what}");
                assert_eq!(g.perm(last).data.int(DataKey::Vanish), if has(3) { 3 } else { 0 }, "{what}");
                assert_eq!((epow(&g, last), etgh(&g, last)), (4, 4), "{what}");
                assert!(!legendary(&g, last), "{what}");
            }
        }
    }
}

/// Spark Double ("isn't legendary") and Sakashima ("is legendary") in both orders: the later effect decides
#[test]
fn the_later_exception_decides_whether_it_is_legendary() {
    let mut g = game();
    let s = perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let d = cast_hand(&mut g, P0, "Spark Double");
    let dm = the(&g, P0, d);
    zones::leave(&mut g, s).unwrap();
    person(&mut g, "Sheoldred");
    let k = cast_hand(&mut g, P0, SAKASHIMA);
    let km = the(&g, P0, k);
    assert!(legendary(&g, km) && !legendary(&g, dm));
    assert_eq!(g.perm(km).name, SAKASHIMA);
    zones::leave(&mut g, dm).unwrap();
    let e = cast_hand(&mut g, P0, "Clone");
    // a Clone of Sakashima's copy has its name: one of the two goes
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(find_card(&g, P0, e).is_some() as u8 + g.perm(km).on_bf as u8, 1);
}

// ================================================================== a temporary copy over a lasting one
/// Sculpting Steel as Cursed Mirror as an Angel: until end of turn; then it is a copy of Cursed Mirror, and the Steel
/// card wherever it goes
fn steel_mirror() -> (Game, CardId, PermId) {
    let mut g = game();
    perm(&mut g, P0, "Cursed Mirror");
    perm(&mut g, P1, ANGEL);
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let w = if r.prompt.contains("Sculpting Steel") { "Cursed Mirror" } else { ANGEL };
        r.choices.iter().position(|c| c.contains(w)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), ANGEL);
    g.humans = sim_core::control::Humans::none();
    (g, c, m)
}

#[test]
fn a_steel_mirror_reverts_to_a_mirror_and_leaves_as_the_steel() {
    let (mut g, c, m) = steel_mirror();
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!((face(&g, m).as_str(), g.is_creature(m)), ("Cursed Mirror", false));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c) && places(&g, c) == 1);

    let (mut g, c, m) = steel_mirror();
    zones::bounce(&mut g, m).unwrap();
    assert!(g.player(P0).hand.contains(&c) && places(&g, c) == 1);

    // stolen for good and reverted under the thief: it goes home as the Steel
    let (mut g, c, m) = steel_mirror();
    assert!(gain_control(&mut g, P1, m, Duration::Permanent));
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!((face(&g, m).as_str(), g.perm(m).owner), ("Cursed Mirror", P1));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c) && places(&g, c) == 1);

    // blinked: a new object, and the revert that was due leaves it alone
    let (mut g, c, m) = steel_mirror();
    let n = sim_core::impls::t2::blink(&mut g, P0, m).unwrap();
    assert_eq!(places(&g, c), 1);
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!(places(&g, c), 1);
    let _ = n;
}

/// a Clone made of it before the end of the turn is an Angel for good
#[test]
fn a_clone_of_a_steel_mirror_angel_stays_an_angel() {
    let (mut g, _, m) = steel_mirror();
    for a in named(&g, P1, ANGEL) {
        zones::leave(&mut g, a).unwrap();
    }
    let c = cast_hand(&mut g, P0, "Clone");
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    let cm = the(&g, P0, c);
    assert_eq!((face(&g, cm).as_str(), face(&g, m).as_str()), (ANGEL, "Cursed Mirror"));
    assert_eq!((epow(&g, cm), etgh(&g, cm)), (4, 4));
}

// ================================================================== the physical card through every exit
#[test]
fn a_copy_is_its_own_card_through_every_exit() {
    for card_name in ["Clone", IMAGE, "Phyrexian Metamorph", "Sculpting Steel", "Clever Impersonator", SAKASHIMA] {
        let of = if card_name == "Sculpting Steel" { "Wurmcoil Engine" } else { ANGEL };
        for exit in ["destroy", "exile", "bounce", "tuck", "top"] {
            let mut g = game();
            perm(&mut g, P1, of);
            person(&mut g, name_part(of));
            let c = cast_hand(&mut g, P0, card_name);
            let m = the(&g, P0, c);
            g.humans = sim_core::control::Humans::none();
            assert!(gain_control(&mut g, P1, m, Duration::Permanent));
            removal::apply_removal_rest(&mut g, None, m, exit, None).unwrap();
            assert!(!g.perm(m).on_bf, "{card_name} {exit}");
            assert_eq!(places(&g, c), 1, "{card_name} {exit}: the card is in one place");
            let p = g.player(P0);
            let there = match exit {
                "destroy" => p.gy.contains(&c),
                "exile" => p.exile.contains(&c),
                "bounce" => p.hand.contains(&c),
                _ => p.library.contains(&c),
            };
            assert!(there, "{card_name} {exit}: with its owner");
        }
    }
}

/// a token copy of a copy leaves no card anywhere
#[test]
fn a_token_copy_of_a_clone_leaves_no_card() {
    for exit in ["destroy", "exile", "bounce", "tuck"] {
        let mut g = game();
        let a = perm(&mut g, P0, ANGEL);
        let c = cast_hand(&mut g, P0, "Clone");
        let m = the(&g, P0, c);
        zones::leave(&mut g, a).unwrap();
        cast_with(&mut g, P0, PHOTO, Ctx { target: Some(m), ..Ctx::default() });
        let t = tokens(&g, P0)[0];
        let angel = card(&g, ANGEL);
        let n = (places(&g, c), places(&g, angel));
        removal::apply_removal_rest(&mut g, None, t, exit, None).unwrap();
        assert!(!g.perm(t).on_bf);
        assert_eq!((places(&g, c), places(&g, angel)), n, "{exit}");
    }
}

/// a commander that is a copy card and leaves as a copy is still the commander (903.3)
#[test]
fn a_commander_copy_card_goes_back_to_the_command_zone() {
    let mut g = game();
    set_commander(&mut g, P0, SAKASHIMA);
    perm(&mut g, P1, TITAN);
    person(&mut g, TITAN);
    let cmd = g.player(P0).cmd;
    cast::cast_card(&mut g, P0, cmd, "cmd", Ctx::default()).unwrap();
    let m = the(&g, P0, cmd);
    assert!(g.perm(m).is_cmd && face(&g, m) == TITAN);
    g.humans = sim_core::control::Humans::none();
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.player(P0).cmd_in_zone && !in_gy(&g, P0, cmd));
    assert!(!in_gy(&g, P0, card(&g, TITAN)));
}

// ================================================================== the Godo line
const REBUILD: &str = "Godo already out, Hammer out: Cursed Mirror";

fn rebuild(mirror_out: bool, other: Option<&str>) -> Game {
    rebuild_seeded(1, mirror_out, other)
}

fn rebuild_seeded(seed: u64, mirror_out: bool, other: Option<&str>) -> Game {
    let mut g = table_with(&["godo", "seph"], seed, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    perm(&mut g, P0, "Hammer of Nazahn");
    perm(&mut g, P0, "Godo, Bandit Warlord");
    for h in named(&g, P0, "Helm of the Host") {
        zones::leave(&mut g, h).unwrap();
        let c = card(&g, "Helm of the Host");
        g.player_mut(P0).library.push(c);
    }
    if mirror_out {
        perm(&mut g, P0, "Cursed Mirror");
        hand(&mut g, P0, &["Sculpting Steel"]);
    } else {
        hand(&mut g, P0, &["Cursed Mirror"]);
    }
    if let Some(o) = other {
        perm(&mut g, P1, o);
    }
    lands(&mut g, P0, "Mountain", 3, false);
    g
}

fn attempt(g: &mut Game, line: &str) {
    let i = combos::combo_index(line).unwrap();
    assert!(combos::ready(g, P0, i), "{line} is ready");
    combos::attempt(g, P0, i as i64).unwrap();
}

#[test]
fn the_rebuild_wins_with_a_mirror_whatever_else_there_is_to_copy() {
    for other in [None, Some(TITAN), Some("Blightsteel Colossus")] {
        let mut g = rebuild(false, other);
        attempt(&mut g, REBUILD);
        assert_eq!(g.winner, Some(P0), "{other:?}");
    }
}

/// Sculpting Steel copies the Cursed Mirror, which becomes a copy of Godo: a better artifact on the other side is no
/// reason to copy that in the middle of the line
#[test]
#[ignore = "adv: the Godo line's Sculpting Steel copies the best artifact, not the Cursed Mirror, open"]
fn the_rebuild_wins_with_sculpting_steel_whatever_else_there_is_to_copy() {
    for other in [None, Some("Wurmcoil Engine"), Some("Blightsteel Colossus")] {
        let mut g = rebuild(true, other);
        attempt(&mut g, REBUILD);
        assert_eq!(
            g.winner,
            Some(P0),
            "{other:?}: {:?}",
            all_perms(&g, P0).iter().map(|&m| face(&g, m)).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_countered_mirror_wins_nothing_and_leaves_a_sane_board() {
    let mut countered = 0;
    for seed in 0..12 {
        let mut g = rebuild_seeded(seed, false, None);
        lands(&mut g, P1, "Island", 2, false);
        hand(&mut g, P1, &["Counterspell"]);
        attempt(&mut g, REBUILD);
        let c = card(&g, "Cursed Mirror");
        assert_eq!(places(&g, c), 1);
        if in_gy(&g, P0, c) && !g.over {
            countered += 1;
            assert!(named(&g, P0, "Helm of the Host").is_empty());
            assert_eq!(named(&g, P0, "Godo, Bandit Warlord").len(), 1);
        }
    }
    assert!(countered >= 1, "never countered: the test shows nothing");
}

// ================================================================== token copy spells
#[test]
fn heat_shimmer_on_ones_own_commander_leaves_the_commander() {
    let mut g = game();
    let s = commander(&mut g, P0, "Sheoldred, the Apocalypse");
    cast_with(&mut g, P0, "Heat Shimmer", Ctx { target: Some(s), ..Ctx::default() });
    sim_core::engine::life::check_state(&mut g).unwrap();
    let left = named(&g, P0, "Sheoldred, the Apocalypse");
    assert_eq!(left, vec![s], "the AI keeps the real one");
}

#[test]
fn a_token_copy_spell_whose_target_left_does_nothing() {
    for spell in ["Heat Shimmer", PHOTO, "Electroduplicate", "Molten Duplication"] {
        let mut g = game();
        let a = perm(&mut g, P0, TITAN);
        let keep = perm(&mut g, P0, ANGEL);
        zones::leave(&mut g, a).unwrap();
        let n = tokens(&g, P0).len();
        let c = cast_with(&mut g, P0, spell, Ctx { target: Some(a), ..Ctx::default() });
        assert_eq!(tokens(&g, P0).len(), n, "{spell}");
        assert!(in_gy(&g, P0, c) && g.perm(keep).on_bf, "{spell}");
    }
}

/// Parallel Lives and the like: two tokens, both with the copied exceptions
#[test]
fn doubled_token_copies_all_have_the_exceptions() {
    let mut g = game();
    perm(&mut g, P0, "Doubling Season");
    let a = perm(&mut g, P0, ANGEL);
    let b = cast_with(&mut g, P0, "Mockingbird", Ctx { x: 5, target: Some(a), ..Ctx::default() });
    let bm = the(&g, P0, b);
    cast_with(&mut g, P0, "Molten Duplication", Ctx { target: Some(bm), ..Ctx::default() });
    let t = tokens(&g, P0);
    assert_eq!(t.len(), 2);
    for m in t {
        assert!(has_type(&g, m, "bird") && !g.perm(m).sick);
        assert!(sim_core::engine::values::ptypes(&g, m).has(sim_core::cards::Types::ARTIFACT));
        assert!(g.perm(m).data.truthy(DataKey::EotSac));
    }
}

#[test]
fn a_copy_of_a_face_down_creature_made_by_a_token_spell_is_a_2_2() {
    let mut g = game();
    let a = perm(&mut g, P0, ANGEL);
    g.perm_mut(a).data.set(DataKey::Facedown, Val::Bool(true));
    (g.perm_mut(a).pow, g.perm_mut(a).tgh) = (2, 2);
    cast_with(&mut g, P0, "Heat Shimmer", Ctx { target: Some(a), ..Ctx::default() });
    let t = tokens(&g, P0);
    assert_eq!(t.len(), 1);
    assert_eq!((epow(&g, t[0]), etgh(&g, t[0])), (2, 2));
}

// ================================================================== Mockingbird
#[test]
fn mockingbird_put_in_or_paid_too_little_is_itself() {
    let mut g = game();
    perm(&mut g, P0, ANGEL);
    let (_, m) = enters(&mut g, P0, "Mockingbird");
    assert_eq!(face(&g, m), "Mockingbird", "no mana was spent");
    // a person who pays X = 3 (four mana): the Angel (mana value 5) is not offered, the Elves are
    let mut g = game();
    perm(&mut g, P1, ANGEL);
    perm(&mut g, P1, "Llanowar Elves");
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.prompt.contains("choose X") { Answer::Pick(r.choices.len() - 1) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = hand(&mut g, P0, &["Mockingbird"])[0];
    g.player_mut(P0).pool.add('U', 4);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    let q = h.asked().into_iter().find(|r| r.prompt.contains("Mockingbird enters")).expect("the question");
    assert!(!q.choices.iter().any(|x| x.contains("Serra")), "{:?}", q.choices);
    assert_eq!(face(&g, the(&g, P0, c)), "Llanowar Elves");
}

#[test]
fn mockingbird_declined_is_a_bird() {
    let mut g = game();
    perm(&mut g, P1, "Llanowar Elves");
    decliner(&mut g);
    let c = hand(&mut g, P0, &["Mockingbird"])[0];
    g.player_mut(P0).pool.add('U', 4);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    let m = the(&g, P0, c);
    assert_eq!((face(&g, m).as_str(), g.perm(m).phys), ("Mockingbird", None));
}

/// a free cast right after a paid one, with the paid spell's mana still in the record: no mana was spent on it
#[test]
fn a_free_mockingbird_after_a_paid_spell_is_itself() {
    let mut g = game();
    perm(&mut g, P1, ANGEL);
    lands(&mut g, P0, "Island", 6, false);
    // a paid Mockingbird first (it copies the Angel)
    let a = hand(&mut g, P0, &["Mockingbird"])[0];
    let o = hand_opts(&mut g, a, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(act(&mut g, P0, &o[0]));
    let am = the(&g, P0, a);
    assert_eq!(face(&g, am), ANGEL);
    zones::leave(&mut g, am).unwrap();
    // ... then one cast for nothing
    let b = cast_hand(&mut g, P0, "Mockingbird");
    assert_eq!(face(&g, the(&g, P0, b)), "Mockingbird");
}

// ================================================================== the look-ahead
/// a copied game asks nobody, and leaves the real game as it was
#[test]
fn a_copied_game_plays_copies_without_asking_or_touching_the_real_one() {
    let mut g = game();
    perm(&mut g, P0, "Cursed Mirror");
    perm(&mut g, P1, TITAN);
    perm(&mut g, P1, "Rhystic Study");
    let h = person(&mut g, TITAN);
    let c = hand(&mut g, P0, &["Clone"])[0];
    let before = (g.rng.clone(), all_perms(&g, P0), all_perms(&g, P1), g.player(P0).hand.clone());
    let mut g2 = g.clone();
    g2.humans = sim_core::control::Humans::none();
    cast::cast_card(&mut g2, P0, c, "hand", Ctx::default()).unwrap();
    assert!(find_card(&g2, P0, c).is_some());
    assert!(h.asked().is_empty());
    assert!(before == (g.rng.clone(), all_perms(&g, P0), all_perms(&g, P1), g.player(P0).hand.clone()));
}

// ================================================================== more physical cards and Aura copies
/// Skyclave Apparition: "X is the mana value of the exiled card": a Flesh Duplicate's is 2, whatever it was a copy of
#[test]
#[ignore = "adv: Skyclave Apparition notes the copied card, not the exiled one, open"]
fn the_apparitions_illusion_has_the_copy_cards_mana_value() {
    let mut g = game();
    let e = perm(&mut g, P1, "Beast Whisperer");
    let c = cast_hand(&mut g, P1, "Flesh Duplicate");
    zones::leave(&mut g, e).unwrap();
    assert_eq!(face(&g, the(&g, P1, c)), "Beast Whisperer");
    let a = cast_hand(&mut g, P0, "Skyclave Apparition");
    let am = the(&g, P0, a);
    assert!(g.player(P1).exile.contains(&c), "the Apparition exiled the copy");
    zones::die(&mut g, am, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    let t = tokens(&g, P1);
    assert_eq!(t.iter().map(|&m| epow(&g, m)).collect::<Vec<_>>(), [2]);
}

/// a triggered ability that targets the Image without removing it: Frost Titan taps it
#[test]
#[ignore = "adv: a triggered ability that only taps an Image does not sacrifice it, open"]
fn frost_titans_tap_sacrifices_the_image() {
    let mut g = game();
    let m = image_of(&mut g, P1, TITAN);
    let c = take(&mut g, P0, "Frost Titan");
    zones::enter(&mut g, P0, c, Enter { was_cast: true, ..Enter::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!(g.perm(m).on_bf && g.perm(m).tapped), "tapped by an ability that targets it, and still there");
}

/// a person at seat 0 whose Copy Enchantment copies `aura` and enchants the permanent named `host`
fn aura_copy_on(g: &mut Game, aura: &'static str, host: &'static str) -> (CardId, Vec<Request>) {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let w = if r.prompt.contains("enchant what") { host } else { aura };
        r.choices.iter().position(|c| c.contains(w)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = cast_hand(g, P0, "Copy Enchantment");
    g.humans = sim_core::control::Humans::none();
    (c, h.asked().into_iter().filter(|r| r.prompt.contains("enchant what")).collect())
}

/// Darksteel Mutation / Kenrith's Transformation as copies: attached to a creature, whose abilities are gone, and back
/// in the owner's graveyard as the copy card when the creature leaves
#[test]
fn a_copied_lock_aura_falls_with_its_host() {
    for aura in ["Darksteel Mutation", "Kenrith's Transformation"] {
        let mut g = game();
        let own = perm(&mut g, P0, ANGEL);
        cast_with(&mut g, P1, aura, Ctx { target: Some(own), ..Ctx::default() });
        let t = perm(&mut g, P1, TITAN);
        let (c, _) = aura_copy_on(&mut g, aura, TITAN);
        let m = the(&g, P0, c);
        assert_eq!((face(&g, m).as_str(), g.perm(m).attached), (aura, Some(t)));
        assert!(g.perm(t).neutered, "{aura}");
        zones::die(&mut g, t, "sac").unwrap();
        assert!(!g.perm(m).on_bf, "{aura}: the Aura stays without a host");
        assert!(in_gy(&g, P0, c) && places(&g, c) == 1, "{aura}: the Copy Enchantment card");
    }
}

/// a token is a legal host, and the Aura goes when the token does
#[test]
fn a_copied_aura_may_enchant_a_token() {
    let mut g = game();
    let own = perm(&mut g, P0, ANGEL);
    cast_with(&mut g, P1, "Darksteel Mutation", Ctx { target: Some(own), ..Ctx::default() });
    let c0 = take(&mut g, P1, TITAN);
    let t = zones::enter_token_copy(&mut g, P1, c0).unwrap().unwrap();
    let (c, _) = aura_copy_on(&mut g, "Darksteel Mutation", TITAN);
    assert_eq!(g.perm(the(&g, P0, c)).attached, Some(t));
    zones::exile_perm(&mut g, t).unwrap();
    assert!(in_gy(&g, P0, c));
}

/// protection from the Aura's colour (Baneslayer: Demons and Dragons only; Vampire Nighthawk equipped with a Sword of
/// Feast and Famine: from green and black) keeps the creature off the list; hexproof does not (nothing is targeted)
#[test]
fn a_copied_aura_may_not_enchant_a_protected_creature_but_may_a_hexproof_one() {
    let mut g = game();
    let own = perm(&mut g, P0, ANGEL);
    cast_with(&mut g, P1, "Song of the Dryads", Ctx { target: Some(own), ..Ctx::default() });
    let n = perm(&mut g, P1, "Vampire Nighthawk");
    let sword = perm(&mut g, P1, "Sword of Feast and Famine");
    g.perm_mut(sword).attached = Some(n);
    let green = sim_core::cards::Colors::from_letters("G");
    if !sim_core::engine::values::protected_from(&g, n, green) {
        panic!("the set-up gives no protection from green");
    }
    perm(&mut g, P1, "Invisible Stalker");
    let (_, asked) = aura_copy_on(&mut g, "Song of the Dryads", "Invisible Stalker");
    assert_eq!(asked.len(), 1);
    assert!(!asked[0].choices.iter().any(|c| c.contains("Nighthawk")), "{:?}", asked[0].choices);
    assert!(asked[0].choices.iter().any(|c| c.contains("Stalker")), "{:?}", asked[0].choices);
}

/// the spell itself, for comparison: the land an Imprisoned in the Moon made leaves, and the Aura goes (704.5m)
#[test]
#[ignore = "adv: a land Aura stays when its land leaves, open"]
fn a_cast_land_aura_falls_with_its_land() {
    let mut g = game();
    let own = perm(&mut g, P0, ANGEL);
    let a = cast_with(&mut g, P1, "Imprisoned in the Moon", Ctx { target: Some(own), ..Ctx::default() });
    let l = g.player(P0).lands[0];
    sim_core::engine::turn::remove_land(&mut g, P0, l, Some(zones::Zone::Gy));
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(
        find_card(&g, P1, a).is_none(),
        "the Aura is still on the battlefield: {:?}",
        g.perm(the(&g, P1, a)).attached
    );
}

/// a token copy of an Aura (a person's Flash Photography)
#[test]
fn a_token_copy_of_an_aura_is_attached_or_gone() {
    for aura in ["Darksteel Mutation", "Imprisoned in the Moon"] {
        let mut g = game();
        let own = perm(&mut g, P0, ANGEL);
        let a = cast_with(&mut g, P1, aura, Ctx { target: Some(own), ..Ctx::default() });
        let am = the(&g, P1, a);
        perm(&mut g, P1, TITAN);
        cast_with(&mut g, P0, PHOTO, Ctx { target: Some(am), ..Ctx::default() });
        for t in tokens(&g, P0) {
            let h = g.perm(t).attached.unwrap_or_else(|| panic!("{aura}: a token Aura on nothing"));
            assert!(g.perm(h).on_bf, "{aura}");
        }
    }
}

// ================================================================== the legend rule, look-alikes
/// a copied commander: the copy is the one that goes for the AI, and it is not in the command zone
#[test]
fn the_ais_cursed_mirror_does_not_copy_its_own_legend() {
    let mut g = game();
    commander(&mut g, P0, "Sheoldred, the Apocalypse");
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), "Cursed Mirror");
}

/// Kiki-Jiki's token of a Phantasmal Image: the Image is a target, so nothing is copied
#[test]
fn kiki_jiki_targeting_an_image_copies_nothing() {
    let mut g = game();
    let m = image_of(&mut g, P0, TITAN);
    let k = perm(&mut g, P0, "Kiki-Jiki, Mirror Breaker");
    g.perm_mut(k).sick = false;
    let before = named(&g, P0, TITAN).len();
    perform(&mut g, P0, &kiki(k, m)).unwrap();
    assert!(!g.perm(m).on_bf);
    assert_eq!(named(&g, P0, TITAN).len(), before - 1);
}

/// a token copy of a Clone of a transformed Kuja shows the back face and cannot turn
#[test]
fn a_token_of_a_clone_of_a_back_face_is_that_face() {
    let kuja = "Kuja, Genome Sorcerer // Trance Kuja, Fate Defied";
    let mut g = game();
    let k = perm(&mut g, P1, kuja);
    {
        let x = g.perm_mut(k);
        x.data.set(DataKey::Flipped, Val::Bool(true));
        (x.pow, x.tgh) = (4, 6);
    }
    person(&mut g, "Kuja");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    g.humans = sim_core::control::Humans::none();
    assert_eq!((epow(&g, m), etgh(&g, m)), (4, 6));
    zones::leave(&mut g, k).unwrap();
    assert!(gain_control(&mut g, P1, m, Duration::Permanent));
    cast_with(&mut g, P0, PHOTO, Ctx { target: Some(m), ..Ctx::default() });
    let t = tokens(&g, P0);
    assert_eq!(t.len(), 1);
    assert_eq!((epow(&g, t[0]), etgh(&g, t[0])), (4, 6));
    assert!(g.perm(t[0]).data.truthy(DataKey::Flipped) && !g.perm(t[0]).can_transform());
}

/// Cascade and the rest of the turn: a person's copy choice for Protege includes a land that entered, once
#[test]
fn protege_does_not_offer_what_left_or_entered_last_turn() {
    let mut g = game();
    let old = perm(&mut g, P1, ANGEL);
    let _ = old;
    let gone = perm(&mut g, P1, "Llanowar Elves");
    zones::leave(&mut g, gone).unwrap();
    let h = person(&mut g, "Serra");
    let c = take(&mut g, P0, "Sakashima's Protege");
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    let q = copy_questions(&h);
    assert_eq!(q.len(), 1);
    for r in q {
        assert!(!r.choices.iter().any(|x| x.contains("Llanowar")), "{:?}", r.choices);
    }
}

// ================================================================== more token copy spells
/// Flash Photography on an animated land: the token is the land, not a creature for good (707.2)
#[test]
fn a_token_copy_of_an_animated_land_is_the_land() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    let body = g.player(P0).perms.iter().copied().find(|&m| g.is_creature(m)).unwrap();
    cast_with(&mut g, P0, PHOTO, Ctx { target: Some(body), ..Ctx::default() });
    let t: Vec<PermId> = g.player(P0).lands.iter().copied().filter(|&m| g.perm(m).token).collect();
    assert_eq!(t.len(), 1);
    assert!(!g.is_creature(t[0]) && face(&g, t[0]) == "Mutavault");
    // the token leaves nothing behind
    let c = card(&g, "Mutavault");
    let n = places(&g, c);
    sim_core::engine::turn::remove_land(&mut g, P0, t[0], Some(zones::Zone::Gy));
    assert_eq!(places(&g, c), n);
}

/// a person casts Electroduplicate: asked for the target among their own creatures only
#[test]
fn a_persons_token_copy_spell_offers_only_legal_targets() {
    let mut g = game();
    perm(&mut g, P0, ANGEL);
    perm(&mut g, P1, "Shivan Dragon");
    let h = person(&mut g, "Serra");
    let c = hand(&mut g, P0, &["Electroduplicate"])[0];
    g.player_mut(P0).pool.add('R', 3);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert_eq!(tokens(&g, P0).len(), 1);
    for r in h.asked() {
        assert!(!r.choices.iter().any(|x| x.contains("Shivan")), "{} {:?}", r.prompt, r.choices);
    }
}

/// a person's Heat Shimmer on their own Image: sacrificed, no token, the cards in the graveyard once
#[test]
fn a_persons_heat_shimmer_on_an_image_makes_nothing() {
    let mut g = game();
    let m = image_of(&mut g, P1, "Shivan Dragon");
    person(&mut g, "Shivan");
    let c = hand(&mut g, P0, &["Heat Shimmer"])[0];
    g.player_mut(P0).pool.add('R', 3);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(!g.perm(m).on_bf && tokens(&g, P0).is_empty());
    let i = card(&g, IMAGE);
    assert!(in_gy(&g, P1, i) && in_gy(&g, P0, c));
}

/// a person declines the Mirror's copy, or takes something else: the Godo line does not win on it
#[test]
fn a_person_who_declines_the_mirror_does_not_win() {
    let mut g = rebuild(false, None);
    decliner(&mut g);
    let c = g.player(P0).hand[0];
    g.player_mut(P0).pool.add('R', 3);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert_eq!(face(&g, the(&g, P0, c)), "Cursed Mirror");
    assert!(g.winner.is_none() && named(&g, P0, "Helm of the Host").is_empty());
}

/// Tidebinder on the copied Godo's enters trigger: nothing is fetched, one Godo and the Mirror card are left
#[test]
fn a_countered_copied_trigger_leaves_a_sane_board() {
    let mut g = rebuild(false, None);
    lands(&mut g, P1, "Island", 3, false);
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    attempt(&mut g, REBUILD);
    let c = card(&g, "Cursed Mirror");
    assert_eq!((g.winner, places(&g, c)), (None, 1));
    assert!(named(&g, P0, "Helm of the Host").is_empty());
    assert_eq!(named(&g, P0, "Godo, Bandit Warlord").len(), 1, "the legend rule");
}

// ================================================================== Study leaves between its triggers
/// Seat 1 has two Studies and seat 0 pays for none: two cards, whoever answers
#[test]
fn an_ai_study_player_draws_for_each_and_a_person_may_decline() {
    let two = |g: &mut Game| {
        perm(g, P1, "Rhystic Study");
        person_at(g, P1, "Rhystic Study");
        cast_hand(g, P1, "Copy Enchantment");
        g.humans = sim_core::control::Humans::none();
    };
    let mut g = game();
    two(&mut g);
    let n = g.player(P1).hand.len();
    cast_hand(&mut g, P0, "Llanowar Elves");
    assert_eq!(g.player(P1).hand.len(), n + 2);

    // the person who controls them declines both ("you may draw")
    let mut g = game();
    two(&mut g);
    let n = g.player(P1).hand.len();
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.prompt.contains("Study") { Answer::Pick(r.choices.len() - 1) } else { Answer::Pick(0) }
    }));
    g.humans.add(P1, h.clone());
    h.set_autopass("all");
    cast_hand(&mut g, P0, "Llanowar Elves");
    let asked = h.asked().iter().filter(|r| r.kind != "priority" && r.prompt.contains("Study")).count();
    assert_eq!(
        (asked, g.player(P1).hand.len()),
        (2, n),
        "{:?}",
        h.asked().iter().map(|r| r.prompt.clone()).collect::<Vec<_>>()
    );
}
