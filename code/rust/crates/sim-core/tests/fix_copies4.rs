//! Repairs of the third adversarial round on copies (`adv_fix_copies3.rs`): the places the review proved only by
//! reading, and the further sites of each cause. Seat 0 acts, seat 1 has the other side.

use sim_core::control::{Answer, Request};
use sim_core::engine::life::check_state;
use sim_core::engine::pool::Kind;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{cast, stack, zones};

use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const ANGEL: &str = "Serra Angel";
const WARDED: &str = "Greenbelt Radical"; // 4/4, ward {2}
const RINGS: &str = "Rings of Brighthearth";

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
            if r.prompt.contains(key) {
                if *word == "no" && r.choices.is_empty() {
                    return Answer::No;
                }
                if let Some(i) = r.choices.iter().position(|c| c.contains(word)) {
                    return Answer::Pick(i);
                }
            }
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h.set_autopass("all");
    h
}

fn ward_questions(h: &ScriptHuman) -> usize {
    h.asked().iter().filter(|r| r.prompt.contains("ward {")).count()
}

fn asked(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().map(|r| r.prompt.clone()).collect()
}

fn cast_at(g: &mut Game, p: PlayerId, name: &str, t: PermId) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

// ================================================================== D1: a copy of an ability is an object of its own
/// the Rings copy and the ability each target the warded creature: ward is asked twice and, declined twice, both are
/// countered
fn declined_twice(g: &Game, h: &ScriptHuman, t: PermId) {
    assert!(asked(h).iter().any(|x| x.contains(RINGS)), "{:?}", asked(h));
    assert_eq!(ward_questions(h), 2, "{:?}", asked(h));
    assert!(g.perm(t).on_bf && etgh(g, t) == 4, "both are countered");
}

/// `dsl::activate`
#[test]
fn a_copied_compiled_ability_is_asked_for_ward_itself() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let k = perm(&mut g, P0, "Sinew Dancer");
    g.perm_mut(k).sick = false;
    perm(&mut g, P0, RINGS);
    g.player_mut(P0).mana.add(Kind::W, 12);
    let h = person_with(&mut g, P0, &[("ward {", "no"), ("", "Greenbelt Radical")]);
    assert!(sim_core::dsl::activate(&mut g, P0, k, 0).unwrap());
    stack::settle_stack(&mut g).unwrap();
    declined_twice(&g, &h, t);
    assert!(!g.perm(t).tapped);
}

/// `dsl::use_loyalty`
#[test]
fn a_copied_loyalty_ability_is_asked_for_ward_itself() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let w = perm(&mut g, P0, "Ob Nixilis, the Hate-Twisted");
    g.perm_mut(w).loyalty = Some(5);
    perm(&mut g, P0, RINGS);
    lands(&mut g, P0, "Swamp", 12, false);
    let h = person_with(&mut g, P0, &[("ward {", "no")]);
    assert!(sim_core::dsl::use_loyalty(&mut g, P0, w, 0).unwrap());
    stack::settle_stack(&mut g).unwrap();
    declined_twice(&g, &h, t);
}

/// `human::marvin_hooks`: the original no longer takes the copy's object
#[test]
fn a_copied_hand_written_ability_is_asked_for_ward_itself() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let w = perm(&mut g, P0, "Chittering Witch");
    g.perm_mut(w).sick = false;
    perm(&mut g, P0, ANGEL);
    perm(&mut g, P0, RINGS);
    g.player_mut(P0).mana.add(Kind::B, 12);
    let h = person_with(
        &mut g,
        P0,
        &[("-2/-2 on which", WARDED), ("sacrifice which", ANGEL), ("which target?", WARDED), ("ward {", "no")],
    );
    let a = sim_core::human::marvin_hooks::abilities("Chittering Witch").unwrap().remove(0);
    assert_eq!((a.act)(&mut g, P0, w).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    check_state(&mut g).unwrap();
    declined_twice(&g, &h, t);
}

/// each storm copy of Grapeshot is a spell of its own: a warded creature it kills is asked for each that reaches it
#[test]
fn each_copy_of_grapeshot_is_asked_for_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    g.perm_mut(t).plus = -3; // a 1/1: each Grapeshot alone would kill it
    g.player_mut(P0).mana.add(Kind::R, 6);
    let h = person_with(&mut g, P0, &[("ward {", "no"), ("choose a target (", WARDED), ("Storm made", "same")]);
    let first = hand(&mut g, P0, &["Sol Ring"])[0];
    cast::cast_card(&mut g, P0, first, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    hand(&mut g, P0, &["Grapeshot"]);
    sim_core::human::human::apply(&mut g, P0, &serde_json::json!({"do": "cast", "card": 0})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(ward_questions(&h), 2, "{:?}", asked(&h));
    assert!(g.perm(t).on_bf);
}

// ================================================================== D10: a trigger outlives its source
/// Wan Shi Tong, Librarian: "put a +1/+1 counter on Wan Shi Tong and draw a card": the card is drawn though the Tong
/// has left with its search still unanswered
#[test]
fn wan_shi_tong_draws_when_it_has_left() {
    let mut g = game();
    let w = perm(&mut g, P0, "Wan Shi Tong, Librarian");
    g.perm_mut(w).data.set(DataKey::T45Search, Val::Int(1));
    let f = g.registry.get(g.perm(w).cd.unwrap()).and_then(|i| i.sba).unwrap();
    sim_core::engine::zones::leave(&mut g, w).unwrap();
    let before = g.player(P0).hand.len();
    f(&mut g, w).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), before + 1);
}

// ================================================================== D5: the land Auras
const SONG: &str = "Song of the Dryads";
const MOON: &str = "Imprisoned in the Moon";

fn land_named(g: &Game, m: PermId, name: &str) -> bool {
    g.perm(m).on_bf && &*g.db.get(g.perm(m).card()).name == name && !g.is_creature(m)
}

/// seat p casts the Aura and, as a person, picks t for it
fn aura_by(g: &mut Game, p: PlayerId, name: &str, t: PermId) -> PermId {
    let host: &'static str = Box::leak(g.perm(t).name.to_string().into_boxed_str());
    person_with(g, p, Box::leak(Box::new([("enters: choose a target", host)])));
    let c = cast_at(g, p, name, t);
    g.humans = sim_core::control::Humans::none();
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(c)).unwrap()
}

fn aura_on(g: &mut Game, name: &str, t: PermId) -> PermId {
    aura_by(g, P0, name, t)
}

/// the permanent is the same one, with its counters, through the change and back
#[test]
fn a_creature_is_itself_again_with_its_counters() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    g.perm_mut(t).plus = 2;
    let a = aura_on(&mut g, SONG, t);
    assert!(land_named(&g, t, "Forest") && g.player(P1).lands.contains(&t));
    sim_core::engine::zones::die(&mut g, a, "destroy").unwrap();
    assert!(g.is_creature(t) && g.player(P1).perms.contains(&t) && !g.player(P1).lands.contains(&t));
    assert_eq!((epow(&g, t), etgh(&g, t)), (6, 6));
}

/// Imprisoned in the Moon on a Song'd creature: the later one decides, and each ends by itself
#[test]
fn of_two_land_auras_the_later_one_decides() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let song = aura_on(&mut g, SONG, t);
    let moon = aura_on(&mut g, MOON, t);
    assert!(land_named(&g, t, "Wastes"));
    sim_core::engine::zones::bounce(&mut g, moon).unwrap();
    assert!(land_named(&g, t, "Forest"), "the Song is still on it");
    sim_core::engine::zones::bounce(&mut g, song).unwrap();
    assert!(g.is_creature(t));
}

/// Song of the Dryads turns Imprisoned in the Moon into a Forest: the Moon's work ends, and when the Song leaves, the Moon
/// is an Aura on nothing (704.5m)
#[test]
fn a_land_aura_that_is_made_a_land_lets_go() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let moon = aura_on(&mut g, MOON, t);
    let moon_card = g.perm(moon).card();
    let song = aura_by(&mut g, P1, SONG, moon); // the Moon's controller's opponent makes the Moon a Forest
    check_state(&mut g).unwrap();
    assert!(g.is_creature(t), "the Angel is free");
    assert!(land_named(&g, moon, "Forest"));
    sim_core::engine::zones::die(&mut g, song, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert!(!g.perm(moon).on_bf && g.player(P0).gy.contains(&moon_card));
}

/// a phased-out Aura does nothing; phased back in, it does it again
#[test]
fn a_phased_land_aura_does_nothing_meanwhile() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let a = aura_on(&mut g, SONG, t);
    g.perm_mut(a).phased = true;
    check_state(&mut g).unwrap();
    assert!(g.is_creature(t));
    g.perm_mut(a).phased = false;
    check_state(&mut g).unwrap();
    assert!(land_named(&g, t, "Forest"));
}

/// a stolen Song stays where it is
#[test]
fn a_stolen_land_aura_stays_on_its_land() {
    use sim_core::engine::control::{Duration, gain_control};
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let a = aura_on(&mut g, SONG, t);
    assert!(gain_control(&mut g, P1, a, Duration::Permanent));
    check_state(&mut g).unwrap();
    assert!(land_named(&g, t, "Forest") && g.perm(a).attached == Some(t));
}

/// "is a Forest" is no part of what a copy copies (707.2)
#[test]
fn a_token_copy_of_a_songed_creature_is_the_creature() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    aura_on(&mut g, SONG, t);
    let toks = sim_core::engine::zones::token_copy_of(&mut g, P0, t, &[]).unwrap();
    assert_eq!(toks.len(), 1);
    assert!(g.is_creature(toks[0]) && g.perm(toks[0]).name == ANGEL);
}

// ================================================================== D7: every targeted effect is one call, `pay_ward`
/// a person at P0 uses the ability of `name` that the rules name, with no mana left for the target's ward
fn use_ability(g: &mut Game, name: &str, rules: &'static [(&'static str, &'static str)]) -> Arc<ScriptHuman> {
    let m = perm(g, P0, name);
    g.perm_mut(m).sick = false;
    if name.starts_with("Wrenn") || name.starts_with("Vraska") {
        g.perm_mut(m).loyalty = Some(6);
    }
    let h = person_with(g, P0, rules);
    let i = g.player(P0).perms.iter().position(|&x| x == m).unwrap();
    sim_core::human::human::apply(g, P0, &serde_json::json!({"do": "use", "perm": i})).unwrap();
    stack::settle_stack(g).unwrap();
    h
}

/// damage that does not kill, from a person's ability
#[test]
fn a_persons_damage_that_does_not_kill_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let h = use_ability(&mut g, "Wrenn and Six", &[("Wrenn and Six -1", WARDED), ("Wrenn and Six", "-1")]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("Wrenn and Six -1")), "{:?}", asked(&h));
    assert_eq!(sim_core::human::combos::marked(&g, t), 0, "no mana for ward {{2}}: {:?}", asked(&h));
}

#[test]
fn a_persons_vraska_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let h = use_ability(&mut g, "Vraska, Betrayal's Sting", &[("which creature becomes", WARDED), ("Vraska", "-2")]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("which creature becomes")), "{:?}", asked(&h));
    assert!(g.perm(t).on_bf && g.player(P1).tokens_there().treasures == 0, "no mana for ward {{2}}");
}

#[test]
fn the_ais_vraska_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let v = perm(&mut g, P0, "Vraska, Betrayal's Sting");
    g.perm_mut(v).loyalty = Some(6);
    let c = g.perm(v).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).unwrap();
    let o = f(&mut g, v, P0, Some(false)).unwrap();
    let x = o.iter().find(|x| x.label.contains("-2")).unwrap_or_else(|| panic!("{}", o.len()));
    sim_core::ai::act::perform(&mut g, P0, x.act.as_ref().unwrap()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(t).on_bf && g.player(P1).tokens_there().treasures == 0, "no mana for ward {{2}}");
}

#[test]
fn a_persons_fate_counter_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    g.player_mut(P0).mana.add(Kind::W, 4);
    let h = use_ability(&mut g, "Oblivion Stone", &[("fate counter on which", WARDED), ("Oblivion Stone", "fate")]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("fate counter on which")), "{:?}", asked(&h));
    assert_eq!(g.perm(t).data.int(DataKey::Fate), 0, "no mana for ward {{2}}");
}

/// "becomes the target" for an effect that is no removal: Cactarantula's draw, once
#[test]
fn a_spell_that_is_no_removal_still_makes_its_target_the_target() {
    let mut g = game();
    let t = perm(&mut g, P1, "Cactarantula");
    let before = g.player(P1).hand.len();
    cast_at(&mut g, P0, "Dizzy Spell", t);
    assert_eq!(g.player(P1).hand.len(), before + 1);
}

#[test]
fn a_persons_dismissal_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    person_with(&mut g, P0, &[]);
    cast_at(&mut g, P0, "Galadriel's Dismissal", t);
    assert!(!g.perm(t).phased, "no mana for ward {{2}}");
}

/// Bite Down that would not kill: no removal happens, the creature was targeted all the same (Cactarantula draws)
#[test]
fn a_bite_that_does_not_kill_still_targets() {
    let mut g = game();
    let t = perm(&mut g, P1, "Cactarantula");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    let before = g.player(P1).hand.len();
    let c = hand(&mut g, P0, &["Bite Down"])[0];
    let ctx = Ctx { target: Some(t), host: Some(elf), ..Ctx::default() };
    cast::cast_card(&mut g, P0, c, "hand", ctx).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(t).on_bf);
    assert_eq!(g.player(P1).hand.len(), before + 1);
}

#[test]
fn a_shrink_that_does_not_kill_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    cast_at(&mut g, P0, "Ichor Slick", t);
    assert_eq!((epow(&g, t), etgh(&g, t)), (4, 4), "no mana for ward {{2}}");
}

#[test]
fn a_cant_block_spell_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let c = hand(&mut g, P0, &["Untimely Malfunction"])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).eot_kw.contains(&"cant_block"), "no mana for ward {{2}}");
}

/// the AI's option `label` of p's `name`, taken
fn ai_use(g: &mut Game, name: &str, label: &str) {
    let m = perm(g, P0, name);
    g.perm_mut(m).sick = false;
    let c = g.perm(m).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).unwrap();
    let o = f(g, m, P0, Some(false)).unwrap();
    let x = o.iter().find(|x| x.label.contains(label)).unwrap_or_else(|| panic!("no {label} ({})", o.len()));
    sim_core::ai::act::perform(g, P0, x.act.as_ref().unwrap()).unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn the_ais_cant_block_ability_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    for _ in 0..2 {
        let a = perm(&mut g, P0, ANGEL);
        g.perm_mut(a).sick = false;
    }
    perm(&mut g, P0, "Skullclamp");
    g.player_mut(P0).mana.add(Kind::C, 1);
    ai_use(&mut g, "Pia Nalaar", "can't block");
    assert!(!g.perm(t).eot_kw.contains(&"cant_block"), "no mana for ward {{2}}");
}

#[test]
fn a_persons_liquimetal_torque_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let h = use_ability(&mut g, "Liquimetal Torque", &[("becomes an artifact?", WARDED), ("Torque", "artifact")]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("becomes an artifact?")), "{:?}", asked(&h));
    assert!(g.perm(t).data.get(DataKey::Artifact).is_none(), "no mana for ward {{2}}");
}

#[test]
fn a_persons_counter_move_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let l = lands(&mut g, P0, "Forest", 1, true)[0];
    g.perm_mut(l).plus = 2;
    g.player_mut(P0).mana.add(Kind::G, 3);
    let rules: &[(&str, &str)] = &[("counters onto which creature", WARDED), ("Black Panther", "Vibranium")];
    let h = use_ability(&mut g, "Black Panther, Wakandan King", rules);
    assert!(h.asked().iter().any(|r| r.prompt.contains("onto which creature")), "{:?}", asked(&h));
    // (the Forest keeps its two, and the one Survey the Realm put on it as Black Panther entered)
    assert_eq!((g.perm(t).plus, g.perm(l).plus), (0, 3), "no mana for ward {{2}}");
}

#[test]
fn a_persons_mirage_mirror_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    g.player_mut(P0).mana.add(Kind::C, 2);
    let h = use_ability(&mut g, "Mirage Mirror", &[("become a copy of which", WARDED)]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("become a copy of which")), "{:?}", asked(&h));
    let mirror = g.player(P0).perms[0];
    assert_eq!(g.perm(mirror).name, "Mirage Mirror", "no mana for ward {{2}}");
    assert!(g.perm(t).on_bf);
}

/// a copying effect targets too (Cosmic Cube: a noncreature permanent with ward {2})
#[test]
fn a_targeted_copy_pays_ward() {
    let mut g = game();
    perm(&mut g, P1, "Cosmic Cube");
    perm(&mut g, P0, "Astral Dragon");
    stack::settle_stack(&mut g).unwrap();
    let copies = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count();
    assert_eq!(copies, 0, "no mana for ward {{2}}");
}

/// Power Artifact (chosen as it is cast, CR 303.4a) on the Cosmic Cube (ward {2}), cast or copied, with `mana` of ward
fn artifact_aura(mana: u32, copy: bool) -> (Game, CardId) {
    let mut g = game();
    let t = perm(&mut g, P1, "Cosmic Cube");
    g.player_mut(P0).mana.add(Kind::C, mana);
    let ctx = Ctx { target: Some(t), ..Ctx::default() };
    let c;
    if copy {
        c = take(&mut g, P0, "Power Artifact");
        cast::copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    } else {
        c = hand(&mut g, P0, &["Power Artifact"])[0];
        cast::cast_card(&mut g, P0, c, "hand", ctx).unwrap();
    }
    stack::settle_stack(&mut g).unwrap();
    (g, c)
}

#[test]
fn an_aura_spell_pays_ward() {
    let (g, c) = artifact_aura(0, false);
    assert!(g.auras.is_empty(), "no mana for ward {{2}}");
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(artifact_aura(2, false).0.auras.len(), 1, "with the ward paid it is attached");
}

#[test]
fn a_copy_of_an_aura_spell_pays_ward() {
    assert!(artifact_aura(0, true).0.auras.is_empty(), "no mana for ward {{2}}");
    assert_eq!(artifact_aura(2, true).0.auras.len(), 1, "with the ward paid it is attached");
}

/// CR 608.2b / 303.4a: the countered Aura spell never enters, so nothing sees an enchantment enter
#[test]
fn a_countered_aura_spell_never_enters() {
    for (mana, drawn) in [(0, 0), (2, 1)] {
        let mut g = game();
        let t = perm(&mut g, P1, "Cosmic Cube");
        perm(&mut g, P0, "Eidolon of Blossoms"); // constellation: draws when an enchantment enters
        g.player_mut(P0).mana.add(Kind::C, mana);
        let c = hand(&mut g, P0, &["Power Artifact"])[0];
        let held = g.player(P0).hand.len();
        cast::cast_card(&mut g, P0, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.player(P0).hand.len(), held - 1 + drawn, "{mana} mana for ward {{2}}");
    }
}

/// Reality Acid (its host is picked only as it enters): the pick stands for the spell's target, ward included
#[test]
fn an_aura_whose_host_is_picked_as_it_enters_pays_ward() {
    for (mana, attached) in [(0, 0), (2, 1)] {
        let mut g = game();
        perm(&mut g, P1, "Cosmic Cube");
        g.player_mut(P0).mana.add(Kind::C, mana);
        let c = hand(&mut g, P0, &["Reality Acid"])[0];
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.auras.len(), attached, "{mana} mana for ward {{2}}");
    }
}

/// the AI casts `name` face down (five lands: nothing is left for ward {2}) and turns it face up
fn turned_up(g: &mut Game, name: &str, land: &str) {
    lands(g, P0, land, 5, false);
    hand(g, P0, &[name]);
    for what in ["(face down)", "(turn face up)"] {
        let o = sim_core::ai::brain::main_options(g, P0, false).unwrap();
        let x = o.iter().find(|x| x.label.contains(what)).unwrap_or_else(|| panic!("no {what}"));
        sim_core::ai::act::perform(g, P0, x.act.as_ref().unwrap()).unwrap();
        stack::settle_stack(g).unwrap();
    }
}

#[test]
fn an_exile_on_turning_face_up_pays_ward() {
    let mut g = table(&["cloud", "seph"]);
    g.active = Some(P0);
    let t = perm(&mut g, P1, WARDED);
    g.perm_mut(t).plus = 6; // worth an AI's removal
    turned_up(&mut g, "Unyielding Gatekeeper", "Plains");
    assert!(g.perm(t).on_bf, "no mana for ward {{2}}");
}

#[test]
fn a_bounce_on_turning_face_up_pays_ward() {
    let mut g = table(&["cloud", "seph"]);
    g.active = Some(P0);
    let t = perm(&mut g, P1, WARDED);
    g.perm_mut(t).plus = 6; // worth an AI's removal
    turned_up(&mut g, "Exit Specialist", "Island");
    assert!(g.perm(t).on_bf, "no mana for ward {{2}}");
}

/// an untap targets as well (ward {2} on the legendary Miirym)
#[test]
fn a_persons_untap_pays_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, "Miirym, Sentinel Wyrm");
    g.perm_mut(t).tapped = true;
    let own = perm(&mut g, P0, "Cloud, Midgar Mercenary");
    g.perm_mut(own).tapped = true;
    let h = use_ability(&mut g, "Ioreth of the Healing House", &[("untap which", "Miirym"), ("Ioreth", "two")]);
    assert!(h.asked().iter().any(|r| r.prompt.contains("untap which")), "{:?}", asked(&h));
    assert!(g.perm(t).tapped, "no mana for ward {{2}}");
}

// ================================================================== small items
/// 303.4f: the copy enchants something, wanted or not; it does not stay on the battlefield enchanting nothing
#[test]
fn an_ais_copy_of_animate_dead_takes_the_only_creature_card_there_is() {
    let mut g = game();
    let a = perm(&mut g, P1, "Animate Dead");
    let elf = take(&mut g, P1, "Llanowar Elves");
    g.player_mut(P1).gy.push(elf);
    let m = zones::token_copy_of(&mut g, P0, a, &[]).unwrap()[0];
    stack::settle_stack(&mut g).unwrap();
    let t = g.perm(m).attached.expect("attached to the creature");
    assert!(g.perm(m).on_bf && g.perm(t).on_bf);
    assert_eq!(g.perm(t).phys.or(g.perm(t).cd), Some(elf));
}

/// B7: a copy of Cursed Mirror may enter as a hasty copy of the best creature, which is worth more than the artifacts
/// the Mirror's own two points of rock lose to
#[test]
fn an_ais_sculpting_steel_takes_a_cursed_mirror_for_the_creature_it_would_be() {
    for other in ["Skullclamp", "Basalt Monolith"] {
        let mut g = game();
        perm(&mut g, P0, "Cursed Mirror");
        perm(&mut g, P0, other);
        perm(&mut g, P1, "Grave Titan");
        let c = hand(&mut g, P0, &["Sculpting Steel"])[0];
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).phys == Some(c)).expect("the Steel is in play");
        assert_eq!(g.perm(m).name, "Grave Titan", "with {other}");
    }
}
