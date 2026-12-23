//! "You may have ... enter as a copy" cards, by their Oracle text: a person picks what to copy (or declines), tokens,
//! commanders and your own legends are legal copies, and the exceptions of each card are part of the copy.
//! Seat 0 holds the card under test, seat 1 the other side.

use sim_core::control::{Answer, Request};
use sim_core::engine::cast;
use sim_core::engine::zones;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, Game};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// a person at seat 0 who answers a question naming `word` among its choices with that choice, and passes the rest
fn person(g: &mut Game, word: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        r.choices.iter().position(|c| c.contains(word)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

/// the copy question `h` was asked about `card`
fn copy_question(h: &ScriptHuman, card: &str) -> Request {
    h.asked()
        .into_iter()
        .find(|r| r.prompt.starts_with(card) && r.prompt.contains("copy"))
        .unwrap_or_else(|| panic!("no copy question for {card}: {:?}", h.asked()))
}

fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .chain(&g.player(p).lands)
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).name == name)
        .collect()
}

/// the permanent of p that is the card `clone` (as a copy)
fn the_copy(g: &Game, p: PlayerId, clone: CardId) -> PermId {
    g.player(p)
        .perms
        .iter()
        .chain(&g.player(p).lands)
        .copied()
        .find(|&m| g.perm(m).on_bf && g.perm(m).phys == Some(clone))
        .expect("a copy on the battlefield")
}

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

fn face(g: &Game, m: PermId) -> String {
    g.perm(m).cd.map_or_else(String::new, |c| g.db.get(c).name.to_string())
}

/// p's commander, on the battlefield
fn commander(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    set_commander(g, p, name);
    let m = perm(g, p, name);
    g.perm_mut(m).is_cmd = true;
    m
}

// ================================================================== Clone
#[test]
fn clone_ai_copies_the_best_creature_and_dies_as_clone() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the_copy(&g, P0, c);
    assert_eq!(face(&g, m), "Grave Titan");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c), "the Clone card goes to the graveyard");
}

#[test]
fn clone_person_picks_or_declines() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Llanowar Elves");
    let h = person(&mut g, "Llanowar");
    let c = cast_hand(&mut g, P0, "Clone");
    assert_eq!(copy_question(&h, "Clone").choices.len(), 5, "Titan, its two Zombies, Elves, or decline");
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Llanowar Elves");

    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    person(&mut g, "don't copy");
    let c = cast_hand(&mut g, P0, "Clone");
    assert!(in_gy(&g, P0, c), "a 0/0 Clone dies");
    assert!(named(&g, P0, "Grave Titan").is_empty());
}

#[test]
fn clone_may_copy_a_token_with_no_card() {
    let mut g = game();
    let t = token(&mut g, P1, 6);
    g.perm_mut(t).fly = true;
    g.perm_mut(t).ttypes = vec!["dragon"];
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the_copy(&g, P0, c);
    let x = g.perm(m);
    assert!(!x.token, "the copy is the Clone card, not a token");
    assert!(x.fly && g.is_creature(m));
    assert_eq!(x.name, g.perm(t).name);
    assert_eq!(sim_core::engine::values::epow(&g, m), 6);
    assert!(sim_core::engine::values::has_type(&g, m, "dragon"));
    zones::bounce(&mut g, m).unwrap();
    assert!(g.player(P0).hand.contains(&c), "it returns to hand as Clone");
}

#[test]
fn clone_may_copy_a_commander_and_your_own_legend() {
    let mut g = game();
    commander(&mut g, P1, "Grave Titan");
    let c = cast_hand(&mut g, P0, "Clone");
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Grave Titan", "an opposing commander is a legal copy");
    assert!(!g.perm(the_copy(&g, P0, c)).is_cmd);

    // a person may copy their own legend: the legend rule then has them keep one
    let mut g = game();
    perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let h = person(&mut g, "Sheoldred");
    let c = cast_hand(&mut g, P0, "Clone");
    assert_eq!(copy_question(&h, "Clone").choices.len(), 2);
    assert_eq!(named(&g, P0, "Sheoldred, the Apocalypse").len(), 1);
    assert!(in_gy(&g, P0, c) || g.player(P0).gy.len() == 1, "one of the two is gone");
}

#[test]
fn clone_of_a_clone_and_a_blinked_clone() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the_copy(&g, P0, c);
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let h = person(&mut g, "Sheoldred");
    sim_core::impls::t2::blink(&mut g, P0, m).unwrap();
    copy_question(&h, "Clone");
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Sheoldred, the Apocalypse", "a new object copies again");
}

// ================================================================== Sakashima the Impostor
const SAKASHIMA: &str = "Sakashima the Impostor";

#[test]
fn sakashima_keeps_its_name_and_is_legendary_in_addition() {
    let mut g = game();
    perm(&mut g, P0, "Grave Titan");
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the_copy(&g, P0, c);
    assert_eq!(face(&g, m), "Grave Titan");
    assert_eq!(g.perm(m).name, SAKASHIMA);
    assert!(sim_core::cardcode::is_legendary(&g, m));
    assert_eq!(named(&g, P0, "Grave Titan").len(), 1, "the original stays");
    // a copy of the copy has the name too
    let original = named(&g, P0, "Grave Titan")[0];
    zones::die(&mut g, original, "destroy").unwrap();
    let k = cast_hand(&mut g, P1, "Clone");
    let n = the_copy(&g, P1, k);
    assert_eq!(g.perm(n).name, SAKASHIMA);
    assert!(sim_core::cardcode::is_legendary(&g, n));
}

#[test]
fn sakashima_person_returns_it_at_the_next_end_step() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    let h = person(&mut g, "Grave Titan");
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    copy_question(&h, SAKASHIMA);
    let m = the_copy(&g, P0, c);
    g.player_mut(P0).pool.add('U', 4);
    let a = sim_core::human::abilities::permanent_abilities(&g, P0, m);
    let ret = a.iter().find(|a| a.label.contains("next end step")).expect("the return ability");
    assert_eq!((ret.act)(&mut g, P0, m).unwrap(), None);
    assert!(g.perm(m).on_bf, "not before the end step");
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(!g.perm(m).on_bf);
    assert!(g.player(P0).hand.contains(&c), "the Sakashima card returns to hand");
}

#[test]
fn sakashima_ai_returns_for_a_much_better_copy() {
    let mut g = game();
    token(&mut g, P1, 5);
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the_copy(&g, P0, c);
    lands(&mut g, P0, "Island", 4, false);
    let options = |g: &mut Game| sim_core::impls::t6_copies::granted_options(g, P0, Some(true)).unwrap();
    assert!(options(&mut g).is_empty(), "nothing better to copy");
    token(&mut g, P1, 12);
    assert_eq!(sim_core::engine::values::epow(&g, m), 5);
    assert_eq!(options(&mut g).len(), 1, "a 12/12 is worth returning for");
}

fn the_copy_or_body(g: &Game, c: CardId) -> PermId {
    g.player(P0)
        .perms
        .iter()
        .copied()
        .find(|&m| g.perm(m).phys == Some(c) || g.perm(m).cd == Some(c))
        .expect("Sakashima is out")
}

#[test]
fn sakashima_with_nothing_better_stays_a_3_1() {
    let mut g = game();
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the_copy_or_body(&g, c);
    assert_eq!(face(&g, m), SAKASHIMA);
    assert!(sim_core::human::abilities::permanent_abilities(&g, P0, m).is_empty(), "no copy, no return ability");
}

// ================================================================== the other clones, played by a person
#[test]
fn clever_impersonator_person_picks_any_nonland_permanent() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Sol Ring");
    lands(&mut g, P1, "Island", 1, false);
    token(&mut g, P1, 1);
    let h = person(&mut g, "Sol Ring");
    let c = cast_hand(&mut g, P0, "Clever Impersonator");
    let q = copy_question(&h, "Clever Impersonator");
    assert_eq!(q.choices.len(), 6, "Titan and its two Zombies, Ring, token, decline; not the Island: {:?}", q.choices);
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Sol Ring");
}

#[test]
fn phantasmal_image_person_picks_and_the_copy_is_sacrificed_when_targeted() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Llanowar Elves");
    let h = person(&mut g, "Llanowar");
    let c = cast_hand(&mut g, P0, "Phantasmal Image");
    copy_question(&h, "Phantasmal Image");
    let m = the_copy(&g, P0, c);
    assert!(sim_core::engine::values::has_type(&g, m, "illusion"));
    assert!(sim_core::impls::t6_copies::image_targeted(&mut g, m).unwrap());
    assert!(in_gy(&g, P0, c));
}

#[test]
fn flesh_duplicate_person_picks_and_gets_vanishing() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Llanowar Elves");
    let h = person(&mut g, "Llanowar");
    let c = cast_hand(&mut g, P0, "Flesh Duplicate");
    copy_question(&h, "Flesh Duplicate");
    let m = the_copy(&g, P0, c);
    assert_eq!(face(&g, m), "Llanowar Elves");
    assert_eq!(g.perm(m).exc.vanishing, 3);
}

#[test]
fn copy_artifact_person_picks_or_keeps_an_enchantment() {
    let mut g = game();
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P1, "Basalt Monolith");
    let h = person(&mut g, "Sol Ring");
    let c = cast_hand(&mut g, P0, "Copy Artifact");
    assert_eq!(copy_question(&h, "Copy Artifact").choices.len(), 3);
    let m = the_copy(&g, P0, c);
    assert_eq!(face(&g, m), "Sol Ring");
    let ty = sim_core::engine::values::ptypes(&g, m);
    assert!(ty.has(sim_core::cards::Types::ENCHANTMENT) && ty.has(sim_core::cards::Types::ARTIFACT));

    let mut g = game();
    perm(&mut g, P1, "Basalt Monolith");
    person(&mut g, "don't copy");
    cast_hand(&mut g, P0, "Copy Artifact");
    assert_eq!(named(&g, P0, "Copy Artifact").len(), 1, "it stays as itself");
}

#[test]
fn mirrormade_person_picks_an_artifact_or_enchantment() {
    let mut g = game();
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P1, "Rhystic Study");
    perm(&mut g, P1, "Grave Titan");
    let h = person(&mut g, "Sol Ring");
    let c = cast_hand(&mut g, P0, "Mirrormade");
    assert_eq!(copy_question(&h, "Mirrormade").choices.len(), 3);
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Sol Ring");
}

#[test]
fn sculpting_steel_copies_an_artifact_land_as_a_land() {
    let mut g = game();
    lands(&mut g, P1, "Seat of the Synod", 1, false);
    perm(&mut g, P1, "Sol Ring");
    let h = person(&mut g, "Seat of the Synod");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    copy_question(&h, "Sculpting Steel");
    let m = the_copy(&g, P0, c);
    assert!(g.player(P0).lands.contains(&m) && !g.player(P0).perms.contains(&m), "it is a land");
    assert!(sim_core::engine::mana::land_colors_now(&g, P0, m).has('U'));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.player(P0).lands.contains(&m));
    assert!(in_gy(&g, P0, c));
}

#[test]
fn mockingbird_offers_tokens_and_commanders() {
    let mut g = game();
    commander(&mut g, P1, "Grave Titan");
    token(&mut g, P1, 3);
    let h = person(&mut g, "don't copy");
    let c = hand(&mut g, P0, &["Mockingbird"])[0];
    // put onto the battlefield without being cast (no mana spent): only mana value 0
    zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    let q = copy_question(&h, "Mockingbird");
    assert_eq!(q.choices.len(), 4, "the token and the two Zombies (mana value 0), not the Titan, or decline");

    let mut g = game();
    commander(&mut g, P1, "Grave Titan");
    let t = g.player(P1).perms[0];
    let c = hand(&mut g, P0, &["Mockingbird"])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx { x: 5, target: Some(t), ..Ctx::default() }).unwrap();
    let m = the_copy(&g, P0, c);
    assert_eq!(face(&g, m), "Grave Titan");
    assert!(g.perm(m).fly && sim_core::engine::values::has_type(&g, m, "bird"));
}

#[test]
fn mockingbird_chooses_again_when_the_one_it_was_aimed_at_left() {
    let mut g = game();
    let gone = perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P1, "Llanowar Elves");
    zones::die(&mut g, gone, "destroy").unwrap();
    let h = person(&mut g, "Llanowar");
    let c = hand(&mut g, P0, &["Mockingbird"])[0];
    // the choice is made as it enters, among mana value at most the mana spent
    g.mana_spent = 2; // {1}{U}, as paying for it records
    cast::cast_card(&mut g, P0, c, "hand", Ctx { x: 1, target: Some(gone), ..Ctx::default() }).unwrap();
    copy_question(&h, "Mockingbird");
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Llanowar Elves");
}

// ================================================================== Copy Enchantment
#[test]
fn copy_enchantment_person_picks_or_declines() {
    let mut g = game();
    perm(&mut g, P1, "Rhystic Study");
    perm(&mut g, P1, "Mystic Remora");
    let h = person(&mut g, "Mystic Remora");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    assert_eq!(copy_question(&h, "Copy Enchantment").choices.len(), 3);
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Mystic Remora");

    let mut g = game();
    perm(&mut g, P1, "Rhystic Study");
    person(&mut g, "don't copy");
    cast_hand(&mut g, P0, "Copy Enchantment");
    assert_eq!(named(&g, P0, "Copy Enchantment").len(), 1);
}

#[test]
fn copy_enchantment_may_copy_an_aura_and_picks_its_host() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Rancor");
    let mine = perm(&mut g, P0, "Llanowar Elves");
    let h = person(&mut g, "Rancor");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    copy_question(&h, "Copy Enchantment");
    let a = the_copy(&g, P0, c);
    assert!(g.perm(a).attached.is_some(), "attached to a creature, not dropped: {mine:?}");
}

#[test]
fn ai_casts_copy_enchantment_when_something_is_worth_copying() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Copy Enchantment"])[0];
    assert_eq!(sim_core::ai::pool::generic_prio(&g, P0, c), 0, "nothing to copy");
    perm(&mut g, P1, "Rhystic Study");
    assert!(sim_core::ai::pool::generic_prio(&g, P0, c) > 0);
    lands(&mut g, P0, "Island", 3, false);
    g.step = sim_core::state::Step::Main1;
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    assert!(opts.iter().any(|o| o.label.contains("Copy Enchantment")), "offered: {:?}", labels(&opts));
}

fn labels(o: &[sim_core::hooks::Opt]) -> Vec<String> {
    o.iter().map(|o| o.label.clone()).collect()
}

// ================================================================== the other "enter as a copy" cards
#[test]
fn spark_double_and_metamorph_may_copy_tokens() {
    for name in ["Spark Double", "Phyrexian Metamorph"] {
        let mut g = game();
        let t = token(&mut g, P0, 4);
        let c = cast_hand(&mut g, P0, name);
        let m = the_copy(&g, P0, c);
        assert_eq!(g.perm(m).name, g.perm(t).name, "{name}");
        assert!(sim_core::engine::values::epow(&g, m) >= 4, "{name}");
    }
}

#[test]
fn cursed_mirror_copies_a_token_and_reverts() {
    let mut g = game();
    let t = token(&mut g, P1, 7);
    g.perm_mut(t).ttypes = vec!["wurm"];
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    let m = the_copy(&g, P0, c);
    assert_eq!(sim_core::engine::values::epow(&g, m), 7);
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!(face(&g, m), "Cursed Mirror");
    assert!(!g.is_creature(m) && !sim_core::engine::values::has_type(&g, m, "wurm"));
}

#[test]
fn estrids_invocation_person_picks_and_blinks() {
    let mut g = game();
    perm(&mut g, P0, "Rhystic Study");
    perm(&mut g, P0, "Mystic Remora");
    let h = person(&mut g, "Mystic Remora");
    let c = cast_hand(&mut g, P0, "Estrid's Invocation");
    copy_question(&h, "Estrid's Invocation");
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Mystic Remora");
    let before = h.asked().len();
    sim_core::impls::t6_copies::vanishing_upkeep(&mut g, P0).unwrap();
    assert!(h.asked()[before..].iter().any(|r| r.prompt.contains("exile it and return it")));
}

#[test]
fn sakashimas_protege_person_picks_what_entered_this_turn() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    g.entered.clear();
    perm(&mut g, P1, "Sol Ring");
    let h = person(&mut g, "Sol Ring");
    let c = hand(&mut g, P0, &["Sakashima's Protege"])[0];
    zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    assert_eq!(copy_question(&h, "Sakashima's Protege").choices.len(), 2, "only the Ring entered this turn");
    assert_eq!(face(&g, the_copy(&g, P0, c)), "Sol Ring");
}

// ================================================================== token-copy spells
#[test]
fn token_copy_spell_may_copy_your_commander() {
    let mut g = game();
    let t = commander(&mut g, P0, "Grave Titan");
    let c = hand(&mut g, P0, &["Electroduplicate"])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
    assert_eq!(named(&g, P0, "Grave Titan").len(), 2, "the commander and its token copy");
}

#[test]
fn token_copy_spell_offers_your_own_legend() {
    let mut g = game();
    perm(&mut g, P0, "Godo, Bandit Warlord");
    let h = person(&mut g, "Godo");
    g.player_mut(P0).pool.add('R', 3);
    let c = hand(&mut g, P0, &["Electroduplicate"])[0];
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    let asked = h.asked();
    assert!(asked.iter().any(|r| r.choices.iter().any(|s| s.contains("Godo"))), "your own legend is a legal target");
    assert!(in_gy(&g, P0, c), "the spell resolved");
    assert_eq!(named(&g, P0, "Godo, Bandit Warlord").len(), 1, "the legend rule keeps one");
}

#[test]
fn token_copy_of_a_copy_keeps_its_exceptions() {
    // Helm of the Host targets nothing, so the Image lives to be copied
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    let c = cast_hand(&mut g, P0, "Phantasmal Image");
    let m = the_copy(&g, P0, c);
    let helm = perm(&mut g, P0, "Helm of the Host");
    g.perm_mut(helm).attached = Some(m);
    let start = g.registry.get(card(&g, "Helm of the Host")).unwrap().combat_start.unwrap();
    let made = start(&mut g, helm, P0).unwrap();
    assert!(sim_core::engine::values::has_type(&g, made[0], "illusion") && g.perm(made[0]).exc.shy);
}

#[test]
fn a_token_copy_spell_that_targets_a_phantasmal_image_fizzles() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    let c = cast_hand(&mut g, P0, "Phantasmal Image");
    let m = the_copy(&g, P0, c);
    let s = hand(&mut g, P0, &["Heat Shimmer"])[0];
    cast::cast_card(&mut g, P0, s, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    assert!(!g.perm(m).on_bf && in_gy(&g, P0, c), "the Image is sacrificed as it becomes the target");
    assert!(named(&g, P0, "Serra Angel").is_empty(), "no token");
}
