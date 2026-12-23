//! Adversarial tests of the "enter as a copy" cards, written against their Oracle text and CR 707 (not by the author of
//! the cards' code). A test marked `#[ignore = "adv: ..., open"]` fails for a real defect; the others are attacks that held.
//! Seat 0 holds the copy card, seat 1 the other side.

use sim_core::cards::Types;
use sim_core::control::{Answer, Request};
use sim_core::engine::cast;
use sim_core::engine::control::{Duration, gain_control, return_borrowed};
use sim_core::engine::values::{epow, etgh, has_type, ptypes};
use sim_core::engine::zones::{self, Enter, Tokens};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, t6_copies};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SAKASHIMA: &str = "Sakashima the Impostor";
const TITAN: &str = "Grave Titan";
const ELVES: &str = "Llanowar Elves";
const KUJA: &str = "Kuja, Genome Sorcerer // Trance Kuja, Fate Defied";

/// every card under test, with what it is when nothing is copied: does it stay on the battlefield?
const ALL: [(&str, bool); 16] = [
    ("Clone", false),
    (SAKASHIMA, true),
    ("Clever Impersonator", false),
    ("Phantasmal Image", false),
    ("Flesh Duplicate", false),
    ("Copy Artifact", true),
    ("Mirrormade", true),
    ("Sculpting Steel", true),
    ("Mockingbird", true),
    ("Copy Enchantment", true),
    ("Spark Double", false),
    ("Phyrexian Metamorph", false),
    ("Sakashima's Protege", true),
    ("Sakashima's Student", false),
    ("Estrid's Invocation", true),
    ("Cursed Mirror", true),
];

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

// ================================================================== a copy of a copy (707.9b)
#[test]
fn a_copy_of_a_copy_keeps_the_exceptions() {
    // Phantasmal Image: an Illusion that is sacrificed when targeted
    let (mut g, _, _) = copied("Phantasmal Image", "Serra Angel");
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    let c = cast_hand(&mut g, P1, "Clone");
    let m = the(&g, P1, c);
    assert_eq!(face(&g, m), "Serra Angel");
    assert!(has_type(&g, m, "illusion") && has_type(&g, m, "angel"));
    assert!(t6_copies::image_targeted(&mut g, m).unwrap());
    assert!(in_gy(&g, P1, c));

    // Spark Double: "it isn't legendary" is copied, the extra counter is not
    let mut g = game();
    let s = perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let d = cast_hand(&mut g, P0, "Spark Double");
    let dm = the(&g, P0, d);
    assert!(!legendary(&g, dm) && g.perm(dm).plus == 1 && g.perm(s).on_bf);
    zones::die(&mut g, s, "destroy").unwrap();
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert!(!legendary(&g, m) && g.perm(m).plus == 0 && g.perm(dm).on_bf);

    // Flesh Duplicate: vanishing 3, and the copy enters with its own three time counters
    let (mut g, _, f) = copied("Flesh Duplicate", "Serra Angel");
    g.perm_mut(f).data.set(DataKey::Vanish, Val::Int(1));
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    let c = cast_hand(&mut g, P1, "Clone");
    let m = the(&g, P1, c);
    assert_eq!((g.perm(m).exc.vanishing, g.perm(m).data.int(DataKey::Vanish)), (3, 3));
}

#[test]
fn a_copy_of_a_cursed_mirror_copy_stays_and_has_haste() {
    let (mut g, _, mirror) = copied("Cursed Mirror", "Serra Angel");
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    let c = cast_hand(&mut g, P1, "Clone");
    let m = the(&g, P1, c);
    assert!(!g.perm(m).sick, "haste is copiable");
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!((face(&g, mirror).as_str(), face(&g, m).as_str()), ("Cursed Mirror", "Serra Angel"));
}

/// Mockingbird's Bird, Phantasmal Image's Illusion: "in addition" exceptions pile up through a chain of copies
#[test]
#[ignore = "adv: copy chains lose earlier added subtypes, open"]
fn a_third_copy_keeps_every_added_creature_type() {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    let b = cast_with(&mut g, P0, "Mockingbird", Ctx { x: 5, target: Some(a), ..Ctx::default() });
    let bm = the(&g, P0, b);
    zones::die(&mut g, a, "destroy").unwrap();
    let i = cast_hand(&mut g, P0, "Phantasmal Image");
    let im = the(&g, P0, i);
    assert!(has_type(&g, im, "bird") && has_type(&g, im, "illusion"), "the second copy has both");
    zones::die(&mut g, bm, "destroy").unwrap();
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert!(has_type(&g, m, "illusion"));
    assert!(has_type(&g, m, "bird"), "the Bird type was a copiable value of the Image: {:?}", g.perm(m).ttypes);
}

// ================================================================== tokens
#[test]
fn a_token_copy_of_a_card_and_an_artifact_token_are_copied() {
    let mut g = game();
    let c = take(&mut g, P1, TITAN);
    zones::enter_token_copy(&mut g, P1, c).unwrap();
    person(&mut g, TITAN);
    let k = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, k);
    assert_eq!(face(&g, m), TITAN);
    assert!(!g.perm(m).token);
    zones::bounce(&mut g, m).unwrap();
    assert!(g.player(P0).hand.contains(&k));

    // a Thopter: an artifact creature with flying
    let mut g = game();
    let mut data = sim_core::state::PermData::default();
    data.set(DataKey::Artifact, Val::Bool(true));
    let spec = Tokens { fly: true, types: vec!["thopter"], data, ..Tokens::new(1, 1) };
    zones::make_tokens(&mut g, P1, spec).unwrap();
    let k = cast_hand(&mut g, P0, "Sculpting Steel");
    let m = the(&g, P0, k);
    assert!(g.is_creature(m) && g.perm(m).fly && ptypes(&g, m).has(Types::ARTIFACT) && has_type(&g, m, "thopter"));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, k));
}

/// an Army is a 0/0 with +1/+1 counters: counters aren't copied, so the copy is a 0/0 and dies (704.5f)
#[test]
#[ignore = "adv: zero toughness Army copies survive, open"]
fn a_copy_of_an_army_is_a_0_0_and_dies() {
    let mut g = game();
    zones::amass(&mut g, P1, 4).unwrap();
    let army = sim_core::engine::values::army_of(&g, P1).unwrap();
    assert_eq!(epow(&g, army), 4);
    let word = g.perm(army).name;
    person(&mut g, word);
    let c = cast_hand(&mut g, P0, "Clone");
    sim_core::engine::life::check_state(&mut g).unwrap();
    let left = find_card(&g, P0, c).map(|m| (g.perm(m).name, epow(&g, m), etgh(&g, m)));
    assert!(in_gy(&g, P0, c), "a 0/0 stays: {left:?}");
}

// ================================================================== commanders
#[test]
fn a_copy_of_a_commander_is_no_commander() {
    let mut g = game();
    let k = commander(&mut g, P1, "Mikaeus, the Unhallowed");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert!(!g.perm(m).is_cmd);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c), "to its owner's graveyard, not a command zone");
    assert!(g.perm(k).on_bf && !g.player(P1).cmd_in_zone && g.player(P1).tax == 0);

    // a copy of your own commander: still no commander, wherever it goes
    for zone in ["gy", "hand", "exile"] {
        let mut g = game();
        let k = commander(&mut g, P0, "Sheoldred, the Apocalypse");
        let c = cast_hand(&mut g, P0, "Spark Double");
        let m = the(&g, P0, c);
        assert!(g.perm(k).on_bf && !g.perm(m).is_cmd);
        match zone {
            "gy" => zones::die(&mut g, m, "destroy").unwrap(),
            "hand" => zones::bounce(&mut g, m).unwrap(),
            _ => zones::exile_perm(&mut g, m).unwrap(),
        }
        assert!(!g.player(P0).cmd_in_zone, "{zone}");
        let there = match zone {
            "gy" => in_gy(&g, P0, c),
            "hand" => g.player(P0).hand.contains(&c),
            _ => g.player(P0).exile.contains(&c),
        };
        assert!(there, "{zone}");
    }
}

// ================================================================== face down, transformed, animated, phased, counters
#[test]
fn a_copy_of_a_face_down_creature_is_an_abilityless_2_2() {
    let mut g = game();
    let f = take(&mut g, P1, "Kitchen Finks");
    let fd = sim_core::impls::galadriel::enter_face_down(&mut g, P1, f).unwrap();
    // mana value 0: a Mockingbird put onto the battlefield may copy it
    assert!(g.perm(fd).data.truthy(DataKey::Facedown));
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert_eq!((epow(&g, m), etgh(&g, m)), (2, 2));
    assert!(!has_type(&g, m, "ouphe"));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c), "no persist: it has no abilities");
}

/// CR 707.2: a transformed permanent's copiable values are its back face's.
#[test]
#[ignore = "adv: copies use the front of transformed permanents, open"]
fn a_copy_of_a_transformed_creature_is_its_back_face() {
    let mut g = game();
    let k = perm(&mut g, P1, KUJA);
    {
        // as `kuja_end` transforms him
        let x = g.perm_mut(k);
        x.data.set(DataKey::Flipped, Val::Bool(true));
        (x.pow, x.tgh) = (4, 6);
    }
    person(&mut g, "Kuja");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (4, 6), "Trance Kuja is a 4/6");
    assert!(sim_core::impls::kuja::trance(&g, m));
}

/// A Clone is not a double-faced card, so an instruction to transform it does nothing.
#[test]
#[ignore = "adv: a single faced copy can transform, open"]
fn a_clone_of_a_double_faced_card_cannot_transform() {
    let mut g = game();
    perm(&mut g, P1, KUJA);
    person(&mut g, "Kuja");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    let wiz = Tokens { types: vec!["wizard"], ..Tokens::new(4, 1) };
    zones::make_tokens(&mut g, P0, wiz).unwrap();
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(g.perm(m).on_bf);
    assert!(!sim_core::impls::kuja::trance(&g, m), "a Clone card has no back face");
}

/// "until end of turn it becomes a 2/2 creature" is not copiable: the Clone is the land Mutavault
#[test]
#[ignore = "adv: animated lands are copied as proxy creatures, open"]
fn a_copy_of_an_animated_land_is_the_land() {
    let mut g = game();
    let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
    sim_core::impls::lands::animate(&mut g, P1, l, 2, 2, &[], false);
    let h = person(&mut g, "Mutavault");
    let c = cast_hand(&mut g, P0, "Clone");
    assert_eq!(copy_questions(&h).len(), 1);
    let m = the(&g, P0, c);
    assert!(!g.is_creature(m), "a permanent {}/{} creature named {}", epow(&g, m), etgh(&g, m), g.perm(m).name);
    assert!(g.player(P0).lands.contains(&m));
    assert_eq!(face(&g, m), "Mutavault");
}

#[test]
fn a_copy_of_an_animated_artifact_is_not_a_creature() {
    let mut g = game();
    let r = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(r).data.set(DataKey::Anim, Val::Bool(true));
    (g.perm_mut(r).pow, g.perm_mut(r).tgh) = (5, 5);
    assert!(g.is_creature(r));
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), "Sol Ring");
    assert!(!g.is_creature(m) && g.perm(m).on_bf);
}

#[test]
fn phased_out_permanents_are_no_choice_and_counters_and_damage_are_not_copied() {
    let mut g = game();
    let t = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(t).phased = true;
    let h = person(&mut g, "Serra");
    let c = cast_hand(&mut g, P0, "Clone");
    assert!(copy_questions(&h).is_empty() && in_gy(&g, P0, c));

    let mut g = game();
    let t = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(t).plus = 5;
    g.perm_mut(t).tapped = true;
    g.perm_mut(t).eot_pt = (3, 3);
    g.perm_mut(t).neutered = true;
    g.mark_damaged(t);
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert_eq!((epow(&g, m), etgh(&g, m)), (4, 4));
    assert!(!g.perm(m).tapped && !g.perm(m).neutered && g.perm(m).fly);
    assert!(!g.was_damaged_now(m));
}

// ================================================================== planeswalkers and Sagas
#[test]
fn planeswalker_copies_enter_with_the_printed_loyalty() {
    let mut g = game();
    let w = perm(&mut g, P1, "Teferi, Time Raveler");
    let printed = g.perm(w).loyalty.unwrap();
    g.perm_mut(w).loyalty = Some(1);
    person(&mut g, "Teferi");
    let c = cast_hand(&mut g, P0, "Clever Impersonator");
    assert_eq!(g.perm(the(&g, P0, c)).loyalty, Some(printed));

    let mut g = game();
    let w = perm(&mut g, P0, "Teferi, Time Raveler");
    g.perm_mut(w).loyalty = Some(1);
    person(&mut g, "Teferi");
    let c = cast_hand(&mut g, P0, "Spark Double");
    let m = the(&g, P0, c);
    assert_eq!(g.perm(m).loyalty, Some(printed + 1));
    assert!(g.perm(w).on_bf && !legendary(&g, m), "both stay");
}

#[test]
fn a_saga_copy_starts_at_chapter_one() {
    let mut g = game();
    perm(&mut g, P0, "The Eldest Reborn");
    perm(&mut g, P1, ELVES);
    let before = g.player(P1).perms.len();
    person(&mut g, "Eldest");
    let c = cast_hand(&mut g, P0, "Mirrormade");
    let m = the(&g, P0, c);
    assert_eq!(g.perm(m).data.int(DataKey::Lore), 1);
    assert_eq!(g.player(P1).perms.len(), before - 1, "chapter one: each opponent sacrifices a creature, once");
}

// ================================================================== the legend rule
#[test]
fn the_person_chooses_which_legend_to_keep() {
    for keep_copy in [false, true] {
        let mut g = game();
        let s = perm(&mut g, P0, "Sheoldred, the Apocalypse");
        let k = usize::from(keep_copy);
        let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            if r.kind == "priority" {
                Answer::Action(serde_json::json!({"do": "pass"}))
            } else if r.prompt.contains("legend rule") {
                Answer::Pick(k)
            } else {
                Answer::Pick(0)
            }
        }));
        g.humans.add(P0, h.clone());
        h.set_autopass("all");
        let c = cast_hand(&mut g, P0, "Clone");
        assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("legend rule")).count(), 1);
        assert_eq!(g.perm(s).on_bf, !keep_copy);
        assert_eq!(in_gy(&g, P0, c), !keep_copy);
        assert_eq!(find_card(&g, P0, c).is_some(), keep_copy);
    }
}

#[test]
fn sakashima_never_clashes_with_the_legend_it_copies_but_does_with_its_own_name() {
    let mut g = game();
    let s = perm(&mut g, P0, "Sheoldred, the Apocalypse");
    person(&mut g, "Sheoldred");
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the(&g, P0, c);
    assert!(g.perm(s).on_bf && g.perm(m).on_bf, "two names");
    // a Clone of the Sakashima copy is a second legendary Sakashima
    let h = person(&mut g, SAKASHIMA);
    cast_hand(&mut g, P0, "Clone");
    assert!(h.asked().iter().any(|r| r.prompt.contains("legend rule")));
    let left = all_perms(&g, P0).into_iter().filter(|&x| g.perm(x).name == SAKASHIMA).count();
    assert_eq!(left, 1);
    assert!(g.perm(s).on_bf);
}

/// Sakashima has the abilities of what it copies, whatever its name is ("You can't lose the game")
#[test]
#[ignore = "adv: Sakashima loses abilities dispatched by its copied name, open"]
fn sakashima_as_platinum_angel_keeps_its_player_in_the_game() {
    for card in ["Clone", SAKASHIMA] {
        let mut g = game();
        perm(&mut g, P1, "Platinum Angel");
        person(&mut g, "Platinum");
        let c = cast_hand(&mut g, P0, card);
        assert_eq!(face(&g, the(&g, P0, c)), "Platinum Angel");
        g.player_mut(P0).life = -3;
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert!(g.player(P0).alive, "{card} as Platinum Angel");
    }
}

// ================================================================== X and counters
#[test]
fn a_clone_of_an_x_creature_has_x_zero_and_a_clone_of_triskelion_its_counters() {
    for name in ["Walking Ballista", "Hangarback Walker"] {
        let mut g = game();
        let b = perm_with_counters(&mut g, P1, name, 4);
        person(&mut g, name_part(name));
        let c = cast_hand(&mut g, P0, "Clone");
        assert!(in_gy(&g, P0, c), "a 0/0 {name} dies");
        assert_eq!(g.perm(b).plus, 4);
    }
    let mut g = game();
    perm(&mut g, P0, "Triskelion");
    person(&mut g, "Triskelion");
    let c = cast_hand(&mut g, P0, "Clone");
    assert_eq!(g.perm(the(&g, P0, c)).plus, 3);
    let d = cast_hand(&mut g, P0, "Spark Double");
    assert_eq!(g.perm(the(&g, P0, d)).plus, 4);
}

/// a card whose printed body is a 0/0, alive with n +1/+1 counters
fn perm_with_counters(g: &mut Game, p: PlayerId, name: &str, n: i32) -> PermId {
    let c = take(g, p, name);
    let m = zones::enter(g, p, c, Enter { sick: false, plus: n, ..Enter::default() }).unwrap();
    assert!(g.perm(m).on_bf, "{name} is out");
    m
}

/// the X of an earlier spell (the AI's own Walking Ballista) has nothing to do with the Clone cast after it
#[test]
fn a_clone_of_walking_ballista_does_not_read_the_x_of_an_earlier_spell() {
    let mut g = game();
    let ball = hand(&mut g, P0, &["Walking Ballista"])[0];
    lands(&mut g, P0, "Island", 6, false);
    assert!(sim_core::ai::brain::do_cast(&mut g, P0, ball, None).unwrap());
    let b = named(&g, P0, "Walking Ballista")[0];
    assert!(g.perm(b).plus > 0);
    let c = hand(&mut g, P0, &["Clone"])[0];
    lands(&mut g, P0, "Island", 4, false);
    assert!(sim_core::ai::brain::do_cast(&mut g, P0, c, None).unwrap());
    let m = find_card(&g, P0, c);
    assert!(in_gy(&g, P0, c), "X is 0: it dies; it has {:?} counters", m.map(|m| g.perm(m).plus));
}

/// 107.3m: the permanent a Mockingbird cast with X = 4 becomes enters with X = 4 of the copied card's counters
#[test]
fn mockingbirds_x_is_the_x_of_the_card_it_copies() {
    let mut g = game();
    let b = perm_with_counters(&mut g, P1, "Hangarback Walker", 1);
    let c = cast_with(&mut g, P0, "Mockingbird", Ctx { x: 4, target: Some(b), ..Ctx::default() });
    assert_eq!(g.perm(the(&g, P0, c)).plus, 4);
}

#[test]
#[ignore = "adv: copied Walking Ballista ignores the entering spells X, open"]
fn mockingbirds_x_is_the_x_of_a_copied_walking_ballista() {
    let mut g = game();
    let b = perm_with_counters(&mut g, P1, "Walking Ballista", 1);
    let c = cast_with(&mut g, P0, "Mockingbird", Ctx { x: 4, target: Some(b), ..Ctx::default() });
    let n = find_card(&g, P0, c).map(|m| g.perm(m).plus);
    assert_eq!(n, Some(4));
}

// ================================================================== the AI's choices
/// the size of a creature that is all counters is not copied: the AI must not trade its Clone for a dead 0/0
#[test]
#[ignore = "adv: AI values counters that are not copied, open"]
fn the_ai_does_not_copy_a_creature_that_is_only_counters() {
    let mut g = game();
    perm_with_counters(&mut g, P1, "Walking Ballista", 12);
    perm(&mut g, P1, "Serra Angel");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = find_card(&g, P0, c);
    assert_eq!(m.map(|m| face(&g, m)), Some("Serra Angel".to_string()), "the Clone died as a 0/0");
}

#[test]
#[ignore = "adv: AI values counters that are not copied, open"]
fn the_ai_does_not_cast_a_clone_with_only_a_counter_creature_to_copy() {
    let mut g = game();
    perm_with_counters(&mut g, P1, "Walking Ballista", 12);
    let c = hand(&mut g, P0, &["Clone"])[0];
    assert_eq!(sim_core::ai::pool::generic_prio(&g, P0, c), 0, "the copy would be a 0/0");
}

#[test]
#[ignore = "adv: AI values counters that are not copied, open"]
fn the_ai_prefers_the_better_card_over_the_one_with_counters() {
    let mut g = game();
    let e = perm(&mut g, P1, ELVES);
    g.perm_mut(e).plus = 14;
    perm(&mut g, P1, TITAN);
    let c = cast_hand(&mut g, P0, "Clone");
    assert_eq!(face(&g, the(&g, P0, c)), TITAN, "a 1/1 Elves was copied for the counters on it");
}

#[test]
#[ignore = "adv: AI copies an unpayable Mox Diamond, open"]
fn the_ai_does_not_lose_sculpting_steel_to_a_mox_diamond_it_cannot_pay_for() {
    let mut g = game();
    perm_direct(&mut g, P1, "Mox Diamond");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    assert!(!in_gy(&g, P0, c), "no land card to discard: the copy goes to the graveyard; it could stay itself");
}

/// Put the source Mox on the battlefield with a land available to pay its discard replacement.
fn perm_direct(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    hand(g, p, &["Swamp"]);
    let m = perm(g, p, name);
    assert!(g.perm(m).on_bf, "{name} is out");
    m
}

#[test]
fn the_ai_with_only_its_own_legend_to_copy_keeps_a_noncreature_copy_card_and_its_legend() {
    let mut g = game();
    let s = perm(&mut g, P0, "Sheoldred, the Apocalypse");
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    assert!(g.perm(s).on_bf);
    assert_eq!(face(&g, the(&g, P0, c)), "Cursed Mirror");
    let k = hand(&mut g, P0, &["Clone"])[0];
    assert_eq!(sim_core::ai::pool::generic_prio(&g, P0, k), 0, "a Clone of its own legend is a wasted card");
}

// ================================================================== entering: tapped, triggers once
#[test]
fn a_clone_enters_tapped_under_authority_of_the_consuls() {
    let mut g = game();
    perm(&mut g, P1, "Authority of the Consuls");
    perm(&mut g, P1, "Serra Angel");
    let life = g.player(P1).life;
    let c = cast_hand(&mut g, P0, "Clone");
    assert!(g.perm(the(&g, P0, c)).tapped);
    assert_eq!(g.player(P1).life, life + 1, "its trigger, once");
}

#[test]
fn the_copied_enters_trigger_happens_once() {
    for name in
        ["Clone", SAKASHIMA, "Phantasmal Image", "Flesh Duplicate", "Clever Impersonator", "Phyrexian Metamorph"]
    {
        let mut g = game();
        perm(&mut g, P1, TITAN);
        person(&mut g, TITAN);
        let c = cast_hand(&mut g, P0, name);
        the(&g, P0, c);
        assert_eq!(g.player(P0).perms.len(), 3, "{name}: itself and two Zombies");
    }
}

#[test]
fn a_copy_of_a_land_is_one_landfall_and_no_land_drop() {
    let mut g = game();
    perm(&mut g, P0, "Rampaging Baloths"); // landfall: a 4/4 Beast
    lands(&mut g, P1, "Seat of the Synod", 1, false);
    let drops = g.player(P0).lands_played;
    person(&mut g, "Seat");
    let before = g.player(P0).perms.len();
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    let m = the(&g, P0, c);
    assert!(g.player(P0).lands.contains(&m));
    assert_eq!(g.player(P0).perms.len(), before + 1, "one Beast");
    assert_eq!(g.player(P0).lands_played, drops);
}

#[test]
fn two_clones_entering_together_do_not_see_each_other() {
    let mut g = game();
    let a = take(&mut g, P0, "Clone");
    let b = take(&mut g, P0, "Sakashima's Student");
    let how = Enter::default();
    zones::enter_together(&mut g, &[(P0, a, how), (P0, b, how)]).unwrap();
    assert!(in_gy(&g, P0, a) && in_gy(&g, P0, b));
}

// ================================================================== leaving
#[test]
fn a_copy_leaves_as_its_own_card() {
    for zone in ["die", "bounce", "exile"] {
        let (mut g, c, m) = copied("Clone", "Serra Angel");
        match zone {
            "die" => zones::die(&mut g, m, "sac").unwrap(),
            "bounce" => zones::bounce(&mut g, m).unwrap(),
            _ => zones::exile_perm(&mut g, m).unwrap(),
        }
        let pl = g.player(P0);
        let at = (pl.gy.contains(&c), pl.hand.contains(&c), pl.exile.contains(&c));
        assert_eq!(at, (zone == "die", zone == "bounce", zone == "exile"), "{zone}");
        let angel = card(&g, "Serra Angel");
        assert!(!pl.gy.contains(&angel) && !pl.hand.contains(&angel) && !pl.exile.contains(&angel));
    }
}

/// Chaos Warp: "the owner of target permanent shuffles it into their library"
#[test]
#[ignore = "adv: physical copies ignore library destinations, open"]
fn a_copy_shuffled_into_the_library_is_in_the_library() {
    let (mut g, c, m) = copied("Clone", "Serra Angel");
    let n = g.player(P0).library.len();
    zones::tuck(&mut g, m).unwrap();
    assert!(!in_gy(&g, P0, c), "it went to the graveyard");
    assert!(g.player(P0).library.contains(&c) && g.player(P0).library.len() == n + 1);
}

#[test]
#[ignore = "adv: physical copies ignore library destinations, open"]
fn a_copy_put_on_top_of_the_library_is_there() {
    let (mut g, c, m) = copied("Clone", "Serra Angel");
    zones::leave(&mut g, m).unwrap();
    zones::to_zone_card(&mut g, m, zones::Zone::Top);
    assert_eq!(g.player(P0).library.last(), Some(&c));
}

#[test]
fn undying_and_persist_return_the_clone_with_a_new_choice() {
    for (name, plus) in [("Young Wolf", 1), ("Kitchen Finks", -1)] {
        let (mut g, c, m) = copied("Clone", name);
        perm(&mut g, P1, "Serra Angel");
        person(&mut g, "Serra");
        zones::die(&mut g, m, "destroy").unwrap();
        let n = the(&g, P0, c);
        assert_ne!(n, m);
        assert_eq!((face(&g, n).as_str(), g.perm(n).plus), ("Serra Angel", plus), "{name}");
        assert_eq!(g.perm(n).phys, Some(c));
    }
}

#[test]
fn mikaeus_returns_the_clone_card() {
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    perm(&mut g, P1, "Serra Angel");
    person(&mut g, "Serra");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    zones::die(&mut g, m, "destroy").unwrap();
    let n = the(&g, P0, c);
    assert_eq!((g.perm(n).phys, g.perm(n).plus), (Some(c), 1));
}

/// Perigee Beckoner, "when that creature dies, return it to the battlefield tapped": it is the Clone card that returns
#[test]
#[ignore = "adv: death return grants return the copied card, open"]
fn a_clone_returned_by_an_until_end_of_turn_grant_is_the_clone_card() {
    let (mut g, c, m) = copied("Clone", "Serra Angel");
    sim_core::impls::sheoldred::grant_eot(&mut g, m, "ret_dies_tapped");
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    zones::die(&mut g, m, "destroy").unwrap();
    let angels = named(&g, P0, "Serra Angel");
    assert!(angels.is_empty(), "nothing to copy: no Serra Angel card came from anywhere");
    assert!(in_gy(&g, P0, c), "the Clone returned as a 0/0 and died");
}

/// Every blink returns the Clone card, which may copy something else (or nothing)
#[test]
fn a_blinked_clone_returns_as_the_clone_t2() {
    let (mut g, c, m) = copied("Clone", "Serra Angel");
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    sim_core::impls::t2::blink(&mut g, P0, m).unwrap();
    assert!(in_gy(&g, P0, c) && named(&g, P0, "Serra Angel").is_empty());
}

#[test]
#[ignore = "adv: blink paths return the copied card instead of its physical card, open"]
fn a_blinked_clone_returns_as_the_clone_mine() {
    let (mut g, c, m) = copied("Clone", "Serra Angel");
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    sim_core::impls::mine::t2_blink(&mut g, P0, m).unwrap();
    assert!(named(&g, P0, "Serra Angel").is_empty(), "a Serra Angel card came from nowhere");
    assert!(in_gy(&g, P0, c));
}

/// the AI answers removal with Ephemerate: the Clone comes back as the Clone card
#[test]
#[ignore = "adv: blink paths return the copied card instead of its physical card, open"]
fn a_clone_saved_by_ephemerate_returns_as_the_clone() {
    let mut g = game();
    perm(&mut g, P1, TITAN);
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    hand(&mut g, P0, &["Ephemerate"]);
    lands(&mut g, P0, "Plains", 2, false);
    let swords = card(&g, "Swords to Plowshares");
    sim_core::engine::removal::apply_removal(&mut g, Some(P1), m, "exile", Some(swords)).unwrap();
    assert!(!g.perm(m).on_bf, "answered or exiled");
    assert!(!g.player(P0).exile.contains(&c), "the AI answered with Ephemerate");
    let n = named(&g, P0, TITAN);
    assert_eq!(n.len(), 1);
    assert_eq!(g.perm(n[0]).phys, Some(c), "it is a Grave Titan card now, the Clone is gone");
}

#[test]
fn a_stolen_clone_goes_home_and_to_its_owners_graveyard() {
    let (mut g, c, m) = copied("Clone", "Serra Angel");
    assert!(gain_control(&mut g, P1, m, Duration::EndOfTurn));
    assert_eq!(g.perm(m).owner, P1);
    return_borrowed(&mut g, P1);
    assert!(g.player(P0).perms.contains(&m) && !g.player(P1).perms.contains(&m));
    gain_control(&mut g, P1, m, Duration::Permanent);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c) && !in_gy(&g, P1, c));
}

#[test]
fn a_stolen_land_copy_that_is_destroyed_is_gone_from_every_list() {
    let mut g = game();
    lands(&mut g, P1, "Seat of the Synod", 1, false);
    person(&mut g, "Seat");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    let m = the(&g, P0, c);
    gain_control(&mut g, P1, m, Duration::Permanent);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c));
    for p in [P0, P1] {
        assert!(!g.player(p).perms.contains(&m) && !g.player(p).lands.contains(&m));
    }
}

// ================================================================== Sakashima's return
fn sakashima_out(g: &mut Game) -> (CardId, PermId) {
    perm(g, P1, "Serra Angel");
    person(g, "Serra");
    let c = cast_hand(g, P0, SAKASHIMA);
    let m = the(g, P0, c);
    (c, m)
}

fn activate_return(g: &mut Game, m: PermId) {
    g.player_mut(P0).pool.add('U', 4);
    let a = sim_core::human::abilities::permanent_abilities(g, P0, m);
    let ret = a.iter().find(|a| a.label.contains("next end step")).expect("the return ability");
    assert_eq!((ret.act)(g, P0, m).unwrap(), None);
}

#[test]
fn sakashimas_return_twice_stolen_or_without_abilities() {
    // twice: it goes back once
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    activate_return(&mut g, m);
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.iter().filter(|&&x| x == c).count(), 1);

    // stolen afterwards: to its owner's hand
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    gain_control(&mut g, P1, m, Duration::Permanent);
    assert!(!sim_core::human::abilities::permanent_abilities(&g, P0, m).iter().any(|a| a.label.contains("next end")));
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.contains(&c) && !g.player(P1).perms.contains(&m));

    // it lost its abilities after the activation: the delayed trigger is already set up
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    g.perm_mut(m).neutered = true;
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.contains(&c));

    // without abilities it has no return ability
    let mut g = game();
    let (_, m) = sakashima_out(&mut g);
    g.perm_mut(m).neutered = true;
    assert!(!sim_core::human::abilities::permanent_abilities(&g, P0, m).iter().any(|a| a.label.contains("next end")));
}

#[test]
fn sakashimas_return_finds_the_same_object_only() {
    // it left and came back: a new object, not returned
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    sim_core::impls::t2::blink(&mut g, P0, m).unwrap();
    let n = the(&g, P0, c);
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(g.perm(n).on_bf);

    // phased out at that end step: it stays, and the next end step does not return it either
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    g.perm_mut(m).phased = true;
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    g.perm_mut(m).phased = false;
    sim_core::engine::turn::end_step(&mut g, P1).unwrap();
    assert!(g.perm(m).on_bf && !g.player(P0).hand.contains(&c));

    // activated on the opponent's turn: at that turn's end step
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    g.active = Some(P1);
    activate_return(&mut g, m);
    sim_core::engine::turn::end_step(&mut g, P1).unwrap();
    assert!(g.player(P0).hand.contains(&c));
}

// ================================================================== Cursed Mirror
#[test]
fn a_reverted_mirror_is_only_a_cursed_mirror() {
    // it copied a Sakashima copy: no name, supertype or ability of it is left
    let mut g = game();
    let (_, s) = sakashima_out(&mut g);
    person(&mut g, SAKASHIMA);
    gain_control(&mut g, P1, s, Duration::Permanent); // (no clash of names)
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    let m = the(&g, P0, c);
    assert_eq!(g.perm(m).name, SAKASHIMA);
    g.perm_mut(m).tapped = true;
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!(g.perm(m).name, "Cursed Mirror");
    assert!(!legendary(&g, m) && !g.is_creature(m) && g.perm(m).tapped && !g.perm(m).fly);
    assert!(!sim_core::human::abilities::permanent_abilities(&g, P0, m).iter().any(|a| a.label.contains("next end")));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c));
}

#[test]
#[ignore = "adv: Mirror reversion leaves inherited creature types, open"]
fn a_reverted_mirror_has_none_of_the_copied_creature_types() {
    let (mut g, _, _) = copied("Phantasmal Image", "Serra Angel");
    let gone = named(&g, P1, "Serra Angel")[0];
    zones::die(&mut g, gone, "destroy").unwrap();
    let c = cast_hand(&mut g, P0, "Cursed Mirror");
    let m = the(&g, P0, c);
    assert!(has_type(&g, m, "illusion"));
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert!(!has_type(&g, m, "illusion"), "an artifact Illusion: {:?}", g.perm(m).ttypes);
}

#[test]
fn a_mirror_that_died_as_a_creature_is_the_mirror_card() {
    let (mut g, c, m) = copied("Cursed Mirror", TITAN);
    assert!(!g.perm(m).sick, "haste");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_gy(&g, P0, c));
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert!(!g.perm(m).on_bf);
}

/// Copy Artifact's "an enchantment in addition" is not Cursed Mirror's until-end-of-turn effect: it stays
#[test]
#[ignore = "adv: Mirror reversion removes an independent copy exception, open"]
fn copy_artifact_as_a_reverted_mirror_is_still_an_enchantment() {
    let mut g = game();
    perm(&mut g, P1, "Cursed Mirror");
    perm(&mut g, P1, "Serra Angel");
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let word = if r.prompt.starts_with("Copy Artifact") { "Cursed Mirror" } else { "Serra" };
        r.choices.iter().position(|c| c.contains(word)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = cast_hand(&mut g, P0, "Copy Artifact");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), "Serra Angel");
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert_eq!(face(&g, m), "Cursed Mirror");
    assert!(ptypes(&g, m).has(Types::ENCHANTMENT), "the copy of the Mirror is an enchantment too");
}

// ================================================================== lands, Mox Diamond, Auras, Equipment
#[test]
fn a_land_copy_leaves_as_the_copy_card_on_every_land_path() {
    for to in [zones::Zone::Gy, zones::Zone::Hand, zones::Zone::Exile] {
        let mut g = game();
        lands(&mut g, P1, "Seat of the Synod", 1, false);
        person(&mut g, "Seat");
        let c = cast_hand(&mut g, P0, "Copy Artifact");
        let m = the(&g, P0, c);
        assert!(ptypes(&g, m).has(Types::ENCHANTMENT) && ptypes(&g, m).has(Types::LAND));
        assert!(sim_core::engine::turn::remove_land(&mut g, P0, m, Some(to)));
        let pl = g.player(P0);
        assert_eq!(
            (pl.gy.contains(&c), pl.hand.contains(&c), pl.exile.contains(&c)),
            (to == zones::Zone::Gy, to == zones::Zone::Hand, to == zones::Zone::Exile)
        );
    }
}

#[test]
fn a_copy_of_mox_diamond_discards_a_land_or_is_put_into_the_graveyard() {
    let mut g = game();
    perm_direct(&mut g, P1, "Mox Diamond");
    let land = hand(&mut g, P0, &["Island"])[0];
    person(&mut g, "Mox Diamond");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    assert!(find_card(&g, P0, c).is_some() || in_gy(&g, P0, c));
    assert_eq!(find_card(&g, P0, c).is_some(), in_gy(&g, P0, land), "it stays exactly when a land was discarded");

    let mut g = game();
    perm_direct(&mut g, P1, "Mox Diamond");
    person(&mut g, "Mox Diamond");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    assert!(in_gy(&g, P0, c), "no land card in hand");
}

#[test]
fn an_equipment_copy_is_unattached() {
    let mut g = game();
    let e = perm(&mut g, P1, "Skullclamp");
    let host = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(e).attached = Some(host);
    person(&mut g, "Skullclamp");
    let c = cast_hand(&mut g, P0, "Copy Artifact");
    let m = the(&g, P0, c);
    assert_eq!((face(&g, m).as_str(), g.perm(m).attached), ("Skullclamp", None));
}

/// 303.4g: an Aura with nothing legal to enchant goes to its owner's graveyard: the card is Copy Enchantment
#[test]
#[ignore = "adv: hostless copied Aura puts the wrong card into the graveyard, open"]
fn a_copied_aura_with_no_host_is_the_copy_card_in_the_graveyard() {
    let mut g = game();
    let host = perm(&mut g, P1, "Serra Angel");
    let r = perm(&mut g, P1, "Kaya's Ghostform");
    assert_eq!(g.perm(r).attached, Some(host));
    // It enchants a creature or planeswalker YOU control: P0 has no legal host.
    person(&mut g, "Ghostform");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    let ghostform = card(&g, "Kaya's Ghostform");
    assert!(!in_gy(&g, P0, ghostform), "a Ghostform card came from nowhere");
    assert!(in_gy(&g, P0, c));
}

/// A legal pre-existing Aura can be copied even when its normal cast has a special path.
fn check_cast_only_aura_copy(aura: &'static str) {
    let mut g = game();
    let host = perm(&mut g, P1, "Serra Angel");
    let a = take(&mut g, P1, aura);
    let m = g.new_perm(P1, Some(a), "Token", 0, 0);
    g.perm_mut(m).on_bf = true;
    g.perm_mut(m).attached = Some(host);
    g.player_mut(P1).perms.push(m);
    g.auras.push(m);
    person(&mut g, name_part(aura));
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    if let Some(k) = find_card(&g, P0, c) {
        assert!(g.perm(k).attached.is_some(), "{aura}: an Aura on the battlefield enchanting nothing");
    } else {
        assert!(in_gy(&g, P0, c), "no legal host: the Copy Enchantment card goes to the graveyard");
    }
}

#[test]
#[ignore = "adv: cast only Aura copies remain unattached, open"]
fn a_copy_of_darksteel_mutation_is_attached_or_gone() {
    check_cast_only_aura_copy("Darksteel Mutation");
}

#[test]
#[ignore = "adv: cast only Aura copies remain unattached, open"]
fn a_copy_of_animate_dead_is_attached_or_gone() {
    check_cast_only_aura_copy("Animate Dead");
}

// ================================================================== Mockingbird
/// the copy is chosen as it enters, so after every player had the chance to respond to the spell
#[test]
#[ignore = "adv: Mockingbird chooses before spell responses, open"]
fn mockingbirds_creature_is_chosen_as_it_enters_not_as_it_is_cast() {
    let mut g = game();
    perm(&mut g, P1, ELVES);
    let log: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let (a, b) = (log.clone(), log.clone());
    let h0 = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.prompt.contains("Mockingbird enters") || r.prompt.contains("enter as a copy") {
            a.lock().unwrap().push("copy choice");
        }
        if r.prompt.contains("choose X") { Answer::Pick(r.choices.len() - 1) } else { Answer::Pick(0) }
    }));
    let h1 = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            b.lock().unwrap().push("response");
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h0);
    g.humans.add(P1, h1);
    lands(&mut g, P1, "Island", 2, false);
    hand(&mut g, P1, &["Counterspell"]);
    let c = hand(&mut g, P0, &["Mockingbird"])[0];
    g.player_mut(P0).pool.add('U', 4);
    let why = sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap();
    assert_eq!(why, None);
    let log = log.lock().unwrap().clone();
    assert!(log.contains(&"copy choice") && log.contains(&"response"), "{log:?}");
    let last_response = log.iter().rposition(|x| *x == "response").unwrap();
    let choice = log.iter().position(|x| *x == "copy choice").unwrap();
    assert!(choice > last_response, "the opponent knows the choice before it may respond: {log:?}");
}

#[test]
fn mockingbirds_limit_is_the_mana_spent() {
    // {X}{U} with four blue in the pool: at most mana value 4 is offered
    let mut g = game();
    perm(&mut g, P1, "Elvish Visionary"); // 2
    perm(&mut g, P1, "Solemn Simulacrum"); // 4
    perm(&mut g, P1, "Serra Angel"); // 5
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
    let q = h.asked().into_iter().find(|r| r.prompt.contains("Mockingbird enters")).expect("a copy question");
    assert_eq!(q.choices.len(), 3, "two creatures and itself: {:?}", q.choices);
}

#[test]
fn the_ais_mockingbird_pays_enough_for_what_it_copies() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    hand(&mut g, P0, &["Mockingbird"]);
    lands(&mut g, P0, "Island", 4, false);
    let label = |g: &mut Game| {
        let o = sim_core::ai::brain::main_options(g, P0, false).unwrap();
        o.iter().map(|o| o.label.clone()).find(|l| l.contains("Mockingbird"))
    };
    assert_eq!(label(&mut g), None, "four mana do not reach mana value 5");
    lands(&mut g, P0, "Island", 1, false);
    assert!(label(&mut g).is_some_and(|l| l.contains("X = 4")));
}

// ================================================================== declining and nothing to copy
#[test]
fn declining_leaves_every_card_as_itself() {
    for (name, stays) in ALL {
        let mut g = game();
        perm(&mut g, P0, "Serra Angel");
        perm(&mut g, P0, "Sol Ring");
        perm(&mut g, P0, "Rhystic Study");
        let h = decliner(&mut g);
        let c = hand(&mut g, P0, &[name])[0];
        let how = Enter { was_cast: name != "Mockingbird", ..Enter::default() };
        token(&mut g, P1, 1); // (mana value 0, for the Mockingbird nobody paid for)
        g.player_mut(P0).hand.retain(|&x| x != c);
        zones::enter(&mut g, P0, c, how).unwrap();
        assert_eq!(copy_questions(&h).len(), 1, "{name} asks once");
        match find_card(&g, P0, c) {
            Some(m) => {
                assert!(stays, "{name} is a 0/0");
                assert_eq!(face(&g, m), name);
                assert!(
                    sim_core::human::abilities::permanent_abilities(&g, P0, m).is_empty() || name == "Cursed Mirror"
                );
            }
            None => assert!(!stays && in_gy(&g, P0, c), "{name}"),
        }
    }
}

#[test]
fn with_nothing_to_copy_nobody_is_asked() {
    for human in [false, true] {
        for (name, stays) in ALL {
            let mut g = game();
            // Cascade must not create something to copy in this empty-board attack.
            let island = card(&g, "Island");
            g.player_mut(P0).library = vec![island; 5];
            let h = human.then(|| person(&mut g, "x"));
            let c = cast_hand(&mut g, P0, name);
            if let Some(h) = h {
                assert!(copy_questions(&h).is_empty(), "{name}: {:?}", copy_questions(&h));
            }
            assert_eq!(find_card(&g, P0, c).is_some(), stays, "{name}");
            assert_eq!(in_gy(&g, P0, c), !stays, "{name}");
        }
    }
}

/// every legal choice and no illegal one, on one board, for each card
#[test]
fn the_person_is_offered_exactly_the_legal_choices() {
    // seat 0: Serra Angel, Sol Ring, Rhystic Study; seat 1: a commander, a token, a legendary walker, an artifact land, a
    // basic, an artifact, a phased-out creature
    let want = [
        ("Clone", 3 + 1),
        (SAKASHIMA, 3 + 1),
        ("Clever Impersonator", 7 + 1),
        ("Phantasmal Image", 3 + 1),
        ("Flesh Duplicate", 3 + 1),
        ("Copy Artifact", 3 + 1),
        ("Mirrormade", 4 + 1),
        ("Sculpting Steel", 3 + 1),
        ("Copy Enchantment", 1 + 1),
        ("Spark Double", 1 + 1),
        ("Phyrexian Metamorph", 6 + 1),
        ("Sakashima's Student", 3 + 1),
        ("Estrid's Invocation", 1 + 1),
        ("Cursed Mirror", 3 + 1),
    ];
    for (name, n) in want {
        let mut g = game();
        perm(&mut g, P0, "Serra Angel");
        perm(&mut g, P0, "Sol Ring");
        perm(&mut g, P0, "Rhystic Study");
        commander(&mut g, P1, "Mikaeus, the Unhallowed");
        token(&mut g, P1, 2);
        perm(&mut g, P1, "Teferi, Time Raveler");
        perm(&mut g, P1, "Skullclamp");
        lands(&mut g, P1, "Seat of the Synod", 1, false);
        lands(&mut g, P1, "Island", 1, false);
        let ph = perm(&mut g, P1, ELVES);
        g.perm_mut(ph).phased = true;
        let h = decliner(&mut g);
        cast_hand(&mut g, P0, name);
        let q = copy_questions(&h);
        assert_eq!(q.len(), 1, "{name}");
        assert_eq!(q[0].choices.len(), n, "{name}: {:?}", q[0].choices);
        let creatures = ["Serra Angel", "Mikaeus, the Unhallowed", "Token"];
        let artifacts = ["Sol Ring", "Skullclamp", "Seat of the Synod"];
        let mut expected: Vec<&str> = match name {
            "Spark Double" => vec!["Serra Angel"],
            "Copy Enchantment" | "Estrid's Invocation" => vec!["Rhystic Study"],
            "Copy Artifact" | "Sculpting Steel" => artifacts.to_vec(),
            "Mirrormade" => artifacts.into_iter().chain(["Rhystic Study"]).collect(),
            "Clever Impersonator" => creatures
                .into_iter()
                .chain(["Sol Ring", "Skullclamp", "Rhystic Study", "Teferi, Time Raveler"])
                .collect(),
            "Phyrexian Metamorph" => creatures.into_iter().chain(artifacts).collect(),
            _ => creatures.to_vec(),
        };
        expected.push(if name == "Cursed Mirror" { "no" } else { "don't copy" });
        for legal in expected {
            assert!(
                q[0].choices.iter().any(|choice| choice.contains(legal)),
                "{name} omitted {legal}: {:?}",
                q[0].choices
            );
        }
        assert!(!q[0].choices.iter().any(|choice| choice.contains(ELVES)), "phased out");
    }
}

// ================================================================== Sakashima's Protege, Estrid's Invocation
#[test]
#[ignore = "adv: Protege cannot see fresh tokens or ordinary lands, open"]
fn protege_may_copy_a_land_or_a_token_that_entered_this_turn() {
    let mut g = game();
    perm(&mut g, P1, TITAN);
    g.entered.clear();
    let l = take(&mut g, P0, "Swamp");
    sim_core::engine::turn::play_land_card(&mut g, P0, l, "plays").unwrap();
    token(&mut g, P1, 3);
    let h = decliner(&mut g);
    let c = hand(&mut g, P0, &["Sakashima's Protege"])[0];
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    let q = copy_questions(&h);
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].choices.len(), 3, "the Swamp, the token, or decline: {:?}", q[0].choices);
}

#[test]
fn protege_cascades_once_when_cast_and_not_when_put_in() {
    let mut g = game();
    let sol = card(&g, "Sol Ring");
    let isl = card(&g, "Island");
    g.player_mut(P0).library = vec![isl, isl, sol, isl];
    let c = cast_hand(&mut g, P0, "Sakashima's Protege");
    assert_eq!(named(&g, P0, "Sol Ring").len(), 1, "cascade found the Ring");
    assert_eq!(g.player(P0).library.len(), 3);
    the(&g, P0, c);
    let mut g = game();
    g.player_mut(P0).library = vec![isl, isl, sol, isl];
    let c = take(&mut g, P0, "Sakashima's Protege");
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    assert_eq!(g.player(P0).library.len(), 4);
}

#[test]
fn estrids_copy_blinks_to_its_owner_and_only_a_copy_has_the_ability() {
    // stolen: its controller's upkeep, back under its owner's control
    let mut g = game();
    perm(&mut g, P0, "Phyrexian Arena");
    person(&mut g, "Arena");
    let c = cast_hand(&mut g, P0, "Estrid's Invocation");
    let m = the(&g, P0, c);
    person_at(&mut g, P1, "yes");
    gain_control(&mut g, P1, m, Duration::Permanent);
    t6_copies::vanishing_upkeep(&mut g, P1).unwrap();
    assert!(!g.perm(m).on_bf, "the person accepted the upkeep blink");
    assert!(find_card(&g, P0, c).is_some() && find_card(&g, P1, c).is_none());
    // declined: a plain Invocation has no such ability
    let mut g = game();
    perm(&mut g, P0, "Phyrexian Arena");
    let h = decliner(&mut g);
    let c = cast_hand(&mut g, P0, "Estrid's Invocation");
    let n = h.asked().len();
    t6_copies::vanishing_upkeep(&mut g, P0).unwrap();
    assert_eq!(h.asked().len(), n);
    the(&g, P0, c);
}

// ================================================================== Phantasmal Image
/// "When this creature becomes the target of a spell or ability, sacrifice it": your own pump spell too
#[test]
#[ignore = "adv: Image does not sacrifice to pump or Aura targets, open"]
fn phantasmal_image_is_sacrificed_when_a_pump_spell_targets_it() {
    let (mut g, c, m) = copied("Phantasmal Image", "Serra Angel");
    let p = hand(&mut g, P0, &["Sure Strike"])[0];
    cast::cast_card(&mut g, P0, p, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    assert!(in_gy(&g, P0, c), "the Image lived through being targeted ({}/{})", epow(&g, m), etgh(&g, m));
}

// ================================================================== the combo lines
const KCOPY: &str = "Godo + Basalt Monolith + a copied Kinnan";
const KINNAN: &str = "Kinnan, Bonder Prodigy";
const REBUILD: &str = "Godo already out, Hammer out: Cursed Mirror";

fn attempt(g: &mut Game, line: &str) {
    let i = combos::combo_index(line).unwrap();
    assert!(combos::ready(g, P0, i), "{line} is ready");
    combos::attempt(g, P0, i as i64).unwrap();
}

fn kinnan_table(seed: u64) -> Game {
    let mut g = table_with(&["godo", "kinnan-bonder-mana-combo"], seed, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    perm(&mut g, P0, "Basalt Monolith");
    commander(&mut g, P1, KINNAN);
    hand(&mut g, P0, &["Cursed Mirror"]);
    lands(&mut g, P0, "Mountain", 3, false);
    g
}

#[test]
fn the_kinnan_line_copies_a_commander_kinnan_and_dies_with_its_mirror() {
    let mut g = kinnan_table(1);
    // a bigger creature must not distract the Mirror from the Kinnan the line names
    perm(&mut g, P1, TITAN);
    attempt(&mut g, KCOPY);
    assert_eq!(g.winner, Some(P0));

    let mut countered = 0;
    for seed in 0..12 {
        let mut g = kinnan_table(seed);
        lands(&mut g, P1, "Island", 2, false);
        hand(&mut g, P1, &["Counterspell"]);
        attempt(&mut g, KCOPY);
        let mirror = card(&g, "Cursed Mirror");
        if in_gy(&g, P0, mirror) {
            countered += 1;
            assert_eq!(g.winner, None, "seed {seed}: no Kinnan, no unlimited mana");
            assert!(named(&g, P0, "Godo, Bandit Warlord").is_empty());
        }
    }
    assert!(countered >= 1);
}

/// the rebuild line says the Mirror is a copy of Godo: it can't be a copy of something else that same time
#[test]
#[ignore = "adv: Godo rebuild fetches Helm without a Godo copy, open"]
fn the_godo_rebuild_does_not_use_a_mirror_that_copied_something_else() {
    let mut g = table(&["godo", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    perm(&mut g, P0, "Hammer of Nazahn");
    perm(&mut g, P0, "Godo, Bandit Warlord");
    let helm = named(&g, P0, "Helm of the Host")[0];
    zones::die(&mut g, helm, "sac").unwrap();
    let c = card(&g, "Helm of the Host");
    g.player_mut(P0).gy.retain(|&x| x != c);
    g.player_mut(P0).library.push(c);
    commander(&mut g, P1, "Kozilek, the Great Distortion");
    hand(&mut g, P0, &["Cursed Mirror"]);
    lands(&mut g, P0, "Mountain", 3, false);
    attempt(&mut g, REBUILD);
    let helm_out = !named(&g, P0, "Helm of the Host").is_empty();
    let other_copy = !named(&g, P0, "Kozilek, the Great Distortion").is_empty();
    assert!(!(helm_out && other_copy), "the Mirror became Kozilek and still fetched Helm as a Godo");
}

#[test]
fn mockingbird_asks_again_if_the_earlier_choice_left() {
    let mut g = game();
    let gone = perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P1, ELVES);
    zones::die(&mut g, gone, "destroy").unwrap();
    let h = person(&mut g, ELVES);
    g.mana_spent = 2;
    let c = cast_with(&mut g, P0, "Mockingbird", Ctx { x: 1, target: Some(gone), ..Ctx::default() });
    assert_eq!(copy_questions(&h).len(), 1);
    assert_eq!(face(&g, the(&g, P0, c)), ELVES);
}

#[test]
fn mockingbird_ai_counts_mana_after_reductions_and_taxes() {
    for (changer, expected_x) in [("Sapphire Medallion", 5), ("Sphere of Resistance", 3)] {
        let mut g = game();
        perm(&mut g, P0, changer);
        perm(&mut g, P1, "Serra Angel");
        hand(&mut g, P0, &["Mockingbird"]);
        lands(&mut g, P0, "Island", 5, false);
        let options = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
        let option = options.iter().find(|o| o.label.starts_with("Mockingbird")).expect("five mana pays for a copy");
        assert!(option.label.contains(&format!("X = {expected_x}")), "{}", option.label);
    }
}

#[test]
fn mockingbird_person_counts_mana_after_reductions_and_taxes() {
    for changer in ["Sapphire Medallion", "Sphere of Resistance"] {
        let mut g = game();
        perm(&mut g, P0, changer);
        perm(&mut g, P1, "Solemn Simulacrum"); // mana value 4
        perm(&mut g, P1, "Serra Angel"); // mana value 5
        let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do": "pass"}));
            }
            if r.prompt.contains("choose X") { Answer::Pick(r.choices.len() - 1) } else { Answer::Pick(0) }
        }));
        g.humans.add(P0, h.clone());
        h.set_autopass("all");
        g.player_mut(P0).pool.add('U', 4);
        let c = hand(&mut g, P0, &["Mockingbird"])[0];
        assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
        assert_eq!(g.player(P0).pool.total(), 0);
        let q = h.asked().into_iter().find(|r| r.prompt.contains("Mockingbird enters")).expect("copy question");
        assert!(q.choices.iter().any(|s| s.contains("Solemn")), "{changer}: {:?}", q.choices);
        assert!(!q.choices.iter().any(|s| s.contains("Serra")), "only four mana spent: {changer}: {:?}", q.choices);
    }
}

#[test]
fn a_person_can_decline_mox_diamonds_discard_after_choosing_to_copy_it() {
    let mut g = game();
    perm_direct(&mut g, P1, "Mox Diamond");
    let island = hand(&mut g, P0, &["Island"])[0];
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.prompt.contains("copy") { Answer::Pick(0) } else { Answer::Pick(r.choices.len() - 1) }
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = cast_hand(&mut g, P0, "Sculpting Steel");
    assert!(in_gy(&g, P0, c));
    assert!(g.player(P0).hand.contains(&island));
}

#[test]
#[ignore = "adv: AI offers Metamorph with nothing to copy, open"]
fn metamorph_ai_does_not_cast_with_nothing_to_copy() {
    let mut g = game();
    hand(&mut g, P0, &["Phyrexian Metamorph"]);
    lands(&mut g, P0, "Island", 4, false);
    let options = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
    assert!(!labels.iter().any(|label| label.contains("Phyrexian Metamorph")), "no legal copy exists: {labels:?}");
}

#[test]
#[ignore = "adv: a copied Study adds no trigger, open"]
fn a_second_study_has_its_own_draw_trigger() {
    let mut g = game();
    perm(&mut g, P0, "Rhystic Study");
    person(&mut g, "Rhystic");
    cast_hand(&mut g, P0, "Copy Enchantment");
    let before = g.player(P0).library.len();
    cast_hand(&mut g, P1, ELVES);
    assert_eq!(before - g.player(P0).library.len(), 2, "two Studies, two unpaid triggers");
}

#[test]
#[ignore = "adv: token copy spells lose copy exceptions, open"]
fn a_token_copy_spell_preserves_a_clones_exceptions() {
    let (mut g, _, m) = copied("Phantasmal Image", "Serra Angel");
    cast_with(&mut g, P0, "Heat Shimmer", Ctx { target: Some(m), ..Ctx::default() });
    let token = named(&g, P0, "Serra Angel").into_iter().find(|&x| g.perm(x).token).expect("token copy");
    assert!(has_type(&g, token, "illusion") && g.perm(token).exc.shy);
}

#[test]
#[ignore = "adv: Flash Photography cannot copy tokens, open"]
fn flash_photography_can_copy_a_token() {
    let mut g = game();
    let t = token(&mut g, P0, 6);
    cast_with(&mut g, P0, "Flash Photography", Ctx { target: Some(t), ..Ctx::default() });
    assert_eq!(g.player(P0).perms.len(), 2);
}

#[test]
fn a_copy_of_a_clone_of_a_cardless_token_keeps_its_characteristics() {
    let mut g = game();
    let t =
        zones::make_tokens(&mut g, P1, Tokens { fly: true, types: vec!["thopter"], ..Tokens::new(1, 3) }).unwrap()[0];
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    zones::die(&mut g, t, "destroy").unwrap();
    let c2 = cast_hand(&mut g, P1, "Clone");
    let m2 = the(&g, P1, c2);
    assert_eq!((epow(&g, m2), etgh(&g, m2)), (3, 3));
    assert!(g.perm(m2).fly && has_type(&g, m2, "thopter"));
    assert_eq!(g.perm(m2).name, g.perm(m).name);
    assert!(!g.perm(m2).token);
}

#[test]
fn a_reverting_mirror_stops_being_a_creature_even_when_marked_attacking() {
    let (mut g, c, m) = copied("Cursed Mirror", "Serra Angel");
    g.in_combat.push(m);
    g.perm_mut(m).tapped = true;
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    assert!(!g.is_creature(m) && g.perm(m).tapped);
    assert_eq!(g.perm(m).real_card(), c);
}

#[test]
#[ignore = "adv: Protege cannot see fresh tokens or ordinary lands, open"]
fn protege_can_choose_a_fresh_token() {
    let mut g = game();
    zones::make_tokens(&mut g, P1, Tokens::new(1, 4)).unwrap();
    let h = decliner(&mut g);
    let c = take(&mut g, P0, "Sakashima's Protege");
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    let q = copy_questions(&h);
    assert_eq!(q.len(), 1, "a fresh token is eligible");
    assert_eq!(q[0].choices.len(), 2);
}

#[test]
#[ignore = "adv: Protege cannot see fresh tokens or ordinary lands, open"]
fn protege_can_choose_a_land_played_this_turn() {
    let mut g = game();
    let l = take(&mut g, P1, "Island");
    sim_core::engine::turn::play_land_card(&mut g, P1, l, "plays").unwrap();
    let h = decliner(&mut g);
    let c = take(&mut g, P0, "Sakashima's Protege");
    zones::enter(&mut g, P0, c, Enter::default()).unwrap();
    let q = copy_questions(&h);
    assert_eq!(q.len(), 1, "a fresh land is eligible");
    assert_eq!(q[0].choices.len(), 2);
}

#[test]
fn sakashimas_return_does_not_follow_a_blinked_card() {
    let mut g = game();
    let (c, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    sim_core::impls::t2::blink(&mut g, P0, m).unwrap();
    let n = the(&g, P0, c);
    assert_ne!(n, m);
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(g.perm(n).on_bf && !g.player(P0).hand.contains(&c));
}

#[test]
#[ignore = "adv: Image does not sacrifice to pump or Aura targets, open"]
fn phantasmal_image_is_sacrificed_when_an_aura_targets_it() {
    let (mut g, c, m) = copied("Phantasmal Image", "Serra Angel");
    let aura = cast_with(&mut g, P0, "Rancor", Ctx { target: Some(m), ..Ctx::default() });
    assert!(
        in_gy(&g, P0, c),
        "the Image survived being enchanted: {:?}",
        find_card(&g, P0, aura).map(|a| g.perm(a).attached)
    );
}

#[test]
#[ignore = "adv: a face down copy incorrectly has a name, open"]
fn a_copy_of_a_face_down_creature_has_no_name() {
    let mut g = game();
    let f = take(&mut g, P1, "Kitchen Finks");
    sim_core::impls::galadriel::enter_face_down(&mut g, P1, f).unwrap();
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert!(g.perm(m).name.is_empty(), "a face-down creature has no name: {}", g.perm(m).name);
}

#[test]
fn students_ninjutsu_value_excludes_the_returned_attacker() {
    let mut g = game();
    let attacker = perm(&mut g, P0, "Serra Angel");
    let c = hand(&mut g, P0, &["Sakashima's Student"])[0];
    assert_eq!(sim_core::impls::t45_yuriko::ninja_worth(&g, P0, c, attacker), Some(-100));
    perm(&mut g, P1, TITAN);
    assert!(sim_core::impls::t45_yuriko::ninja_worth(&g, P0, c, attacker).unwrap() > 0);
}

#[test]
#[ignore = "adv: Sakashima activations collapse to one delayed trigger, open"]
fn twice_activated_sakashima_has_two_independent_delayed_triggers() {
    let mut g = game();
    let (_, m) = sakashima_out(&mut g);
    activate_return(&mut g, m);
    activate_return(&mut g, m);
    let before = g.stack_pushes;
    t6_copies::end_step_returns(&mut g).unwrap();
    assert_eq!(g.stack_pushes - before, 2, "countering one delayed trigger must leave another");
}

#[test]
#[ignore = "adv: Helm loses a copied cardless tokens body, open"]
fn helm_copies_the_body_of_a_clone_of_a_cardless_token() {
    let mut g = game();
    token(&mut g, P1, 6);
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    let helm = perm(&mut g, P0, "Helm of the Host");
    g.perm_mut(helm).attached = Some(m);
    let h = g.registry.get(card(&g, "Helm of the Host")).unwrap().combat_start.unwrap();
    let made = h(&mut g, helm, P0).unwrap();
    assert_eq!(made.len(), 1);
    assert!(g.perm(made[0]).on_bf && epow(&g, made[0]) == 6 && etgh(&g, made[0]) == 6);
}

#[test]
#[ignore = "adv: Protege cascade casts without asking the person, open"]
fn protege_person_may_decline_casting_the_cascade_card() {
    let mut g = game();
    let sol = card(&g, "Sol Ring");
    let island = card(&g, "Island");
    g.player_mut(P0).library = vec![sol, island];
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else {
            Answer::Pick(r.choices.len().saturating_sub(1))
        }
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    cast_hand(&mut g, P0, "Sakashima's Protege");
    assert!(named(&g, P0, "Sol Ring").is_empty(), "cascade casts the card without asking the person");
    assert!(g.player(P0).library.contains(&sol));
}

#[test]
fn estrids_copied_upkeep_blink_may_be_declined() {
    let mut g = game();
    perm(&mut g, P0, "Rhystic Study");
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else if r.prompt.contains("exile it and return it") {
            Answer::Pick(r.choices.len().saturating_sub(1))
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = cast_hand(&mut g, P0, "Estrid's Invocation");
    let m = the(&g, P0, c);
    t6_copies::vanishing_upkeep(&mut g, P0).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.contains("exile it and return it")));
    assert_eq!(the(&g, P0, c), m);
}
