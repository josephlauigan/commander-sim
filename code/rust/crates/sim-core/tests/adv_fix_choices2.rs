//! Second adversarial review of the cEDH card-choice fixes: the repair commits (branch fix-choices-2026-12-22).
//! Oracle text: code/data/scryfall_cache.json. A test marked `adv: ..., open` fails for a real defect.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, mana, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn yard(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

/// p's library, the top card last
fn library(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<CardId> {
    let cards: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards.clone();
    cards
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

/// cast a card with nothing paid for it
fn free(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).any(|&m| g.perm(m).name == name)
}

/// A person: for each request, the first unused rule whose key is in the prompt picks the first choice that holds its
/// value ("" the last choice, the way out). Yes/no is yes unless the rule says "no". Priority passes. Else the first.
fn person(g: &mut Game, p: PlayerId, rules: &[(&str, &str)]) -> Arc<ScriptHuman> {
    let rules: Vec<(String, String)> = rules.iter().map(|&(a, b)| (a.into(), b.into())).collect();
    let mut used = vec![false; rules.len()];
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let hit = rules.iter().enumerate().find(|(i, x)| !used[*i] && r.prompt.contains(&x.0));
        if let Some((i, (_, want))) = hit {
            used[i] = true;
            if r.choices.is_empty() {
                return if want == "no" { Answer::No } else { Answer::Yes };
            }
            if want.is_empty() {
                return Answer::Pick(r.choices.len() - 1);
            }
            if let Some(k) = r.choices.iter().position(|c| c.contains(want.as_str())) {
                return Answer::Pick(k);
            }
            panic!("no choice holds {want:?}: {} {:?}", r.prompt, r.choices);
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h
}

fn saw(h: &ScriptHuman, needle: &str) -> bool {
    h.asked().iter().any(|r| r.prompt.contains(needle) || r.choices.iter().any(|c| c.contains(needle)))
}

/// the questions asked, priority aside
fn questions(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().filter(|r| r.kind != "priority").map(|r| format!("{} {:?}", r.prompt, r.choices)).collect()
}

fn use_perm(g: &mut Game, p: PlayerId, m: PermId) -> Option<String> {
    let index = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"use", "perm":index})).unwrap()
}

/// the page's "cast this card from your hand"
fn play(g: &mut Game, p: PlayerId, c: CardId) -> Option<String> {
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"cast", "card":i})).unwrap()
}

const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const SISAY: &str = "sisay-legends-toolbox";
const HOSERS: [&str; 4] = ["Vexing Bauble", "Lavinia, Azorius Renegade", "Boromir, Warden of the Tower", "Void Mirror"];

fn options(g: &mut Game, p: PlayerId) -> Vec<(String, f64)> {
    brain::main_options(g, p, false).unwrap().iter().map(|o| (o.label.to_string(), o.utility)).collect()
}

/// perform p's option whose label holds `needle`
fn go(g: &mut Game, p: PlayerId, needle: &str) -> bool {
    let o = brain::main_options(g, p, false).unwrap();
    let all: Vec<_> = o.iter().map(|o| o.label.to_string()).collect();
    let o = o.into_iter().find(|o| o.label.contains(needle)).unwrap_or_else(|| panic!("no {needle}: {all:?}"));
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

/// the option of card c's own hand code whose label holds `needle`, carried out
fn hand_go(g: &mut Game, p: PlayerId, c: CardId, post: Option<bool>, needle: &str) -> Option<bool> {
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let o = f(g, c, p, post).unwrap().into_iter().find(|o| o.label.contains(needle))?;
    Some(sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap())
}

/// the zones of P that hold card c, once for each copy there
fn places(g: &Game, c: CardId) -> Vec<&'static str> {
    let mut v = vec![];
    for q in g.players.iter().filter(|q| q.id == P) {
        for (zone, n) in [
            ("hand", q.hand.iter().filter(|&&x| x == c).count()),
            ("library", q.library.iter().filter(|&&x| x == c).count()),
            ("graveyard", q.gy.iter().filter(|&&x| x == c).count()),
            ("exile", q.exile.iter().filter(|&&x| x == c).count()),
            ("command", usize::from(q.cmd_zone_of(c))),
            ("battlefield", q.perms.iter().chain(&q.lands).filter(|&&m| g.perm(m).cd == Some(c)).count()),
        ] {
            v.extend(std::iter::repeat_n(zone, n));
        }
    }
    v
}

// ================================================================== 1. the record of mana spent: paid spells go through
#[test]
fn a_paid_spell_passes_every_hoser_for_the_ai_and_a_person() {
    for hoser in HOSERS {
        for human in [false, true] {
            let mut g = game();
            perm(&mut g, Q, hoser);
            lands(&mut g, P, "Forest", 3, false);
            let c = hand(&mut g, P, &["Llanowar Elves"])[0];
            if human {
                person(&mut g, P, &[]);
                pool(&mut g, P, "G");
                assert_eq!(play(&mut g, P, c), None);
            } else {
                assert!(brain::do_cast(&mut g, P, c, None).unwrap());
            }
            assert!(has(&g, P, "Llanowar Elves"), "{hoser}, human {human}");
            assert_eq!((g.mana_spent, g.mana_colored), (0, false), "{hoser}: nothing left over");
        }
    }
}

#[test]
fn a_paid_commander_with_tax_passes_vexing_bauble() {
    for hoser in HOSERS {
        for human in [false, true] {
            let mut g = game();
            perm(&mut g, Q, hoser);
            set_commander(&mut g, P, "Kinnan, Bonder Prodigy");
            g.player_mut(P).tax = 2;
            lands(&mut g, P, "Breeding Pool", 6, false);
            if human {
                person(&mut g, P, &[]);
                pool(&mut g, P, "GUUU");
                let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap();
                assert_eq!(why, None);
            } else {
                let c = card(&g, "Kinnan, Bonder Prodigy");
                let done = brain::do_cast(&mut g, P, c, Some("cmd"));
                assert!(done.unwrap());
            }
            assert!(has(&g, P, "Kinnan, Bonder Prodigy"), "{hoser}, human {human}");
        }
    }
}

#[test]
fn a_free_commander_goes_back_to_the_command_zone_when_countered() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let c = take(&mut g, P, "Ragavan, Nimble Pilferer");
    set_commander(&mut g, P, "Ragavan, Nimble Pilferer");
    g.player_mut(P).set_cmd_zone(c, false);
    cast::cast_card(&mut g, P, c, "cmd", Ctx::default()).unwrap();
    assert_eq!(places(&g, c), ["command"]);
}

/// Ragavan or Jaxis as a commander, bounced to hand, dashed/blitzed and countered by Chalice of the Void: its owner may
/// put it into the command zone (CR 903.9a)
#[test]
#[ignore = "adv: a countered commander cast by card code stays in the graveyard, open"]
fn a_dashed_or_blitzed_commander_that_is_countered_may_go_to_the_command_zone() {
    for (name, way, pips, x) in
        [("Ragavan, Nimble Pilferer", "dash", "RR", 1), ("Jaxis, the Troublemaker", "blitz", "RRRR", 4)]
    {
        let mut g = game();
        let ch = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(x));
        let c = take(&mut g, P, name);
        set_commander(&mut g, P, name);
        g.player_mut(P).set_cmd_zone(c, false);
        g.player_mut(P).hand.push(c);
        hand(&mut g, P, &["Forest"]);
        pool(&mut g, P, pips);
        let h = person(&mut g, P, &[("which?", way)]);
        play(&mut g, P, c);
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert!(!has(&g, P, name), "{name}: setup: countered {:?}", questions(&h));
        assert_eq!(places(&g, c), ["command"], "{name}: {:?}", questions(&h));
    }
}

#[test]
fn x_kicked_and_escape_casts_that_were_paid_pass_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    person(&mut g, P, &[("choose X", "X = 1")]);
    pool(&mut g, P, "UU");
    let c = hand(&mut g, P, &["Walking Ballista"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(has(&g, P, "Walking Ballista"));
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let c = yard(&mut g, P, "Uro, Titan of Nature's Wrath");
    for n in ["Forest", "Island", "Swamp", "Plains", "Mountain"] {
        yard(&mut g, P, n);
    }
    pool(&mut g, P, "GGUU");
    let n = g.player(P).life;
    let h = person(&mut g, P, &[]);
    let i = g.player(P).gy.iter().position(|&x| x == c).unwrap();
    let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"gy", "card":i})).unwrap();
    assert_eq!((why, g.player(P).life), (None, n + 3), "escaped and entered {:?}", questions(&h));
}

/// X counts in the mana value of a spell on the stack (CR 202.3e)
#[test]
#[ignore = "adv: Chalice ignores X in a spell's mana value, open"]
fn chalice_on_zero_does_not_counter_an_x_spell_cast_for_one() {
    let mut g = game();
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(0));
    person(&mut g, P, &[("choose X", "X = 1")]);
    pool(&mut g, P, "UU");
    let c = hand(&mut g, P, &["Walking Ballista"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(has(&g, P, "Walking Ballista"), "its mana value is 2 on the stack, Chalice has 0 counters");
}

#[test]
#[ignore = "adv: Chalice ignores X in a spell's mana value, open"]
fn chalice_on_two_counters_an_x_spell_cast_for_one() {
    let mut g = game();
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(2));
    person(&mut g, P, &[("choose X", "X = 1")]);
    pool(&mut g, P, "UU");
    let c = hand(&mut g, P, &["Walking Ballista"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!has(&g, P, "Walking Ballista"), "its mana value is 2 on the stack");
}

/// a face-down spell has no mana cost: mana value 0 (CR 708.4)
#[test]
#[ignore = "adv: Chalice reads a face-down spell by its card's mana value, open"]
fn chalice_reads_a_face_down_spell_as_mana_value_zero() {
    for (n, enters) in [(2, true), (0, false)] {
        let mut g = game();
        let ch = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(n));
        person(&mut g, P, &[("which?", "face down")]);
        pool(&mut g, P, "WWW");
        let c = hand(&mut g, P, &["Whipcorder"])[0];
        let k = g.player(P).perms.len();
        assert_eq!(play(&mut g, P, c), None);
        assert_eq!(g.player(P).perms.len() > k, enters, "Chalice with {n}");
    }
}

/// Fertile Footsteps ({2}{G}) is a mana value 3 spell on the stack; Beanstalk Giant ({6}{G}) is 7
#[test]
#[ignore = "adv: Chalice reads an adventure by the creature's mana value, open"]
fn chalice_reads_an_adventure_by_its_own_mana_value() {
    for (n, resolves) in [(7, true), (3, false)] {
        let mut g = game();
        let name = "Beanstalk Giant // Fertile Footsteps";
        if sim_core::testkit::db().id(name).is_none() {
            return;
        }
        let ch = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(n));
        g.active = Some(P);
        let c = hand(&mut g, P, &[name])[0];
        lands(&mut g, P, "Forest", 3, false);
        library(&mut g, P, &["Forest", "Forest", "Forest"]); // (after `lands`, which takes its cards from there)
        let k = g.player(P).lands.len();
        assert_eq!(hand_go(&mut g, P, c, Some(false), "Footsteps"), Some(true));
        assert_eq!(g.player(P).lands.len() > k, resolves, "Chalice with {n}");
    }
}

/// an instant or sorcery is cast while the record still holds mana paid for something else (an ability, Rhystic Study)
#[test]
#[ignore = "adv: a sacrificed-for Flare of Duplication keeps earlier mana as its own, open"]
fn flare_of_duplication_for_a_creature_is_free_after_ability_mana() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    perm(&mut g, P, "Imperial Recruiter");
    lands(&mut g, P, "Island", 2, false);
    let c = hand(&mut g, P, &["Flare of Duplication"])[0];
    let spell = take(&mut g, P, "Jeska's Will");
    g.log = Some(Default::default());
    assert!(mana::pay(&mut g, P, 2, "", false).unwrap(), "an activated ability was paid for earlier");
    cast::on_cast(&mut g, P, spell).unwrap();
    assert!(g.player(P).gy.contains(&c), "setup: Flare was cast for the creature");
    let log = g.log.as_ref().unwrap().join("\n");
    assert!(log.contains("Flare of Duplication is countered as it is cast"), "{log}");
}

// ================================================================== the AI and its free casts
/// two cards for nothing: the AI must not evoke into a permanent that counters free spells (Endurance was fixed)
#[test]
#[ignore = "adv: the AI evokes Solitude into a free-spell hoser, open"]
fn the_ai_does_not_evoke_solitude_into_a_free_spell_hoser() {
    let mut bad = vec![];
    for hoser in HOSERS {
        let mut g = game();
        perm(&mut g, Q, hoser);
        perm(&mut g, Q, "Archon of Cruelty");
        g.player_mut(P).hand.clear();
        let c = hand(&mut g, P, &["Solitude", "Swords to Plowshares"])[0];
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let o = f(&mut g, c, P, None).unwrap();
        if !o.is_empty() {
            bad.push(hoser);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn control_the_ai_evokes_solitude_with_no_hoser() {
    let mut g = game();
    let t = perm(&mut g, Q, "Archon of Cruelty");
    g.player_mut(P).hand.clear();
    let c = hand(&mut g, P, &["Solitude", "Swords to Plowshares"])[0];
    assert_eq!(hand_go(&mut g, P, c, None, "evoke"), Some(true));
    assert!(!g.perm(t).on_bf);
}

#[test]
#[ignore = "adv: the AI casts free removal into a free-spell hoser, open"]
fn the_ai_does_not_cast_a_free_removal_spell_into_vexing_bauble() {
    let mut bad = vec![];
    for (name, land, bauble) in [
        ("Deadly Rollick", "Swamp", false),
        ("Snuff Out", "Swamp", false),
        ("Deadly Rollick", "Swamp", true),
        ("Snuff Out", "Swamp", true),
    ] {
        let mut g = game();
        if bauble {
            perm(&mut g, Q, "Vexing Bauble");
        }
        set_commander(&mut g, P, "Kinnan, Bonder Prodigy");
        let k = card(&g, "Kinnan, Bonder Prodigy");
        g.player_mut(P).set_cmd_zone(k, false);
        let m = zones::enter(&mut g, P, k, zones::Enter::default()).unwrap();
        g.perm_mut(m).is_cmd = true;
        lands(&mut g, P, land, 1, true);
        let t = perm(&mut g, Q, "Eternal Witness");
        let c = hand(&mut g, P, &[name])[0];
        let cast = brain::cast_removal(&mut g, P, c, &[t], 0, None).unwrap();
        if bauble {
            if cast || !g.player(P).hand.contains(&c) {
                bad.push(name); // it is countered: a card for nothing
            }
        } else {
            assert!(cast && !g.perm(t).on_bf, "{name}: setup: cast free with no Bauble");
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv: the AI casts Beseech's find free into a free-spell hoser, open"]
fn the_ai_does_not_cast_beseechs_find_free_into_vexing_bauble() {
    let mut g = table(&["seph", KRAUM]);
    perm(&mut g, Q, "Vexing Bauble");
    perm(&mut g, P, "Sol Ring");
    let x = library(&mut g, P, &["Rhystic Study"])[0];
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    g.mana_spent = 4;
    g.mana_colored = true;
    cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert_eq!(places(&g, x), ["hand"], "cast free it is countered: into the hand instead");
}

#[test]
#[ignore = "adv: the AI's free X spell from Beseech keeps an old X, open"]
fn the_ais_free_x_spell_from_beseech_has_x_zero() {
    let mut g = table(&["seph", KRAUM]);
    perm(&mut g, P, "Sol Ring");
    let x = library(&mut g, P, &["Walking Ballista"])[0];
    g.last_x = 6; // an X spell was cast before
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    g.mana_spent = 4;
    g.mana_colored = true;
    cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!has(&g, P, "Walking Ballista"), "X is 0: it dies as a 0/0 ({:?})", places(&g, x));
}

/// Angel's Grace is a mana value 1 spell: split second stops no triggered ability, so Chalice counters it
#[test]
#[ignore = "adv: the AI's Angel's Grace is never cast: no hoser, no cast trigger, open"]
fn chalice_on_one_counters_the_ais_angels_grace() {
    for (n, alive) in [(2, true), (1, false)] {
        let mut g = table(&["dack-fayden-white-stax", SISAY]);
        lands(&mut g, P, "Plains", 2, false);
        hand(&mut g, P, &["Angel's Grace"]);
        let ch = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(n));
        g.player_mut(P).life = 0;
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert_eq!(g.player(P).alive, alive, "Chalice with {n}");
    }
}

// ================================================================== 2. countered as it is cast: the right zone, once
#[test]
#[ignore = "adv: a countered escaped Sentinel's Eyes is exiled, open"]
fn an_escaped_sentinels_eyes_that_is_countered_goes_to_the_graveyard() {
    let mut g = game();
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(1));
    perm(&mut g, P, "Llanowar Elves");
    let c = yard(&mut g, P, "Sentinel's Eyes");
    let extra = [yard(&mut g, P, "Forest"), yard(&mut g, P, "Island")];
    lands(&mut g, P, "Plains", 1, false);
    let f = g.registry.get(c).unwrap().gy_options.unwrap();
    let o = f(&mut g, c, P, Some(false)).unwrap();
    let o = o.into_iter().next().expect("offered");
    sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
    assert!(extra.iter().all(|&x| places(&g, x) == ["exile"]), "the cost stays paid");
    assert_eq!(places(&g, c), ["graveyard"], "escape exiles nothing afterwards (CR 702.138, no exile)");
}

/// by a counterspell: the AI doesn't cast it into a Chalice
#[test]
#[ignore = "adv: the AI's countered Teferi's Protection is exiled, open"]
fn a_countered_teferis_protection_goes_to_the_graveyard() {
    let (mut countered, mut wrong) = (0, 0);
    for seed in 0..20 {
        let mut g = table_with(&T6, seed, 40);
        g.active = Some(P);
        lands(&mut g, P, "Plains", 3, false);
        lands(&mut g, Q, "Island", 3, false);
        g.player_mut(P).hand.clear();
        g.player_mut(Q).hand.clear();
        let c = hand(&mut g, P, &["Teferi's Protection"])[0];
        hand(&mut g, Q, &["Counterspell"]);
        if zones::cast_teferis_protection_then(&mut g, P, 9.0, &mut |_| Ok(())).unwrap() {
            continue;
        }
        countered += 1;
        wrong += usize::from(places(&g, c) != ["graveyard"]);
    }
    assert!(countered > 0, "setup");
    assert_eq!(wrong, 0, "of {countered}: it exiles itself only as it resolves");
}

// ================================================================== 3. searches of a person
const AGENT: &str = "Opposition Agent";

/// a person (P) searches while Q controls Opposition Agent: Q gets the card, P doesn't
fn agent_gets(name: &str, setup: impl Fn(&mut Game)) {
    let mut g = game();
    perm(&mut g, Q, AGENT);
    g.player_mut(Q).hand.clear();
    g.player_mut(P).hand.clear();
    setup(&mut g);
    assert_eq!(g.player(Q).hand.len(), 1, "{name}: Opposition Agent takes the card found");
}

#[test]
#[ignore = "adv: Opposition Agent misses a person's basic land searches, open"]
fn agent_takes_the_land_of_a_persons_basic_land_ramp() {
    agent_gets("land_ramp", |g| {
        library(g, P, &["Sol Ring", "Forest", "Sol Ring"]);
        person(g, P, &[]);
        zones::land_ramp(g, P, 1, true).unwrap();
    });
}

#[test]
#[ignore = "adv: Opposition Agent misses a person's basic land searches, open"]
fn agent_takes_the_land_of_a_persons_basic_land_to_hand() {
    agent_gets("land_to_hand", |g| {
        library(g, P, &["Sol Ring", "Forest", "Sol Ring"]);
        person(g, P, &[]);
        zones::land_to_hand(g, P).unwrap();
    });
}

#[test]
#[ignore = "adv: Opposition Agent misses a person's Birthing Pod, open"]
fn agent_takes_the_creature_of_a_persons_birthing_pod() {
    agent_gets("Birthing Pod", |g| {
        library(g, P, &["Sol Ring", "Eternal Witness", "Sol Ring"]);
        person(g, P, &[]);
        perm(g, P, "Kinnan, Bonder Prodigy");
        let pod = perm(g, P, "Birthing Pod");
        g.player_mut(P).hand.clear();
        pool(g, P, "GGGG");
        assert_eq!(use_perm(g, P, pod), None);
    });
}

#[test]
fn control_agent_takes_the_card_of_a_persons_other_searches() {
    for name in ["Demonic Tutor", "Crop Rotation", "Beseech the Mirror", "Nature's Lore", "Vampiric Tutor", "Gamble"] {
        agent_gets(name, |g| {
            library(g, P, &["Forest", "Forest", "Forest"]);
            person(g, P, &[]);
            lands(g, P, "Island", 1, false);
            free(g, P, name);
        });
    }
}

/// the AI and a person: the same tutor searches once, so Archivist of Oghma draws once
#[test]
#[ignore = "adv: a person's failed or basic-land search is no search and no shuffle, open"]
fn archivist_sees_each_search_of_a_person_exactly_once() {
    let mut bad = vec![];
    for name in [
        "Demonic Tutor",
        "Crop Rotation",
        "Beseech the Mirror",
        "Nature's Lore",
        "Vampiric Tutor",
        "Mystical Tutor",
        "Gamble",
        "Intuition",
        "Green Sun's Zenith",
        "Cultivate",
        "Rampant Growth",
        "Sowing Mycospawn",
    ] {
        for found in [true, false] {
            let mut g = game();
            perm(&mut g, Q, "Archivist of Oghma");
            let lib: &[&str] = if found { &["Forest", "Brainstorm", "Llanowar Elves", "Forest"] } else { &["Ponder"] };
            library(&mut g, P, lib);
            person(&mut g, P, &[]);
            lands(&mut g, P, "Island", 1, false);
            let n = g.player(Q).hand.len();
            free(&mut g, P, name);
            sim_core::engine::life::check_state(&mut g).unwrap();
            if g.player(Q).hand.len() != n + 1 {
                bad.push(format!("{name}, a card to find {found}: {} searches", g.player(Q).hand.len() - n));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn mindcensor_limits_a_persons_search_to_the_top_four() {
    let mut g = game();
    perm(&mut g, Q, "Aven Mindcensor");
    library(&mut g, P, &["Rhystic Study", "Forest", "Island", "Swamp", "Plains"]);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Demonic Tutor");
    assert!(!saw(&h, "Rhystic Study") && saw(&h, "Forest"), "{:?}", questions(&h));
}

#[test]
#[ignore = "adv: a person may find nothing with an unrestricted tutor, open"]
fn a_person_may_fail_to_find_a_restricted_card_and_not_an_unrestricted_one() {
    let mut g = game();
    library(&mut g, P, &["Forest", "Island"]);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Demonic Tutor");
    let q = h.asked().into_iter().find(|r| r.kind != "priority").unwrap();
    assert!(!q.choices.iter().any(|c| c.contains("nothing")), "CR 701.23: any card must be found: {:?}", q.choices);
}

// ================================================================== 4-5. transmute, channel, Derevi
const TRANSMUTERS: [(&str, &str); 3] =
    [("Drift of Phantasms", "Rhystic Study"), ("Dizzy Spell", "Sol Ring"), ("Muddle the Mixture", "Demonic Tutor")];

/// transmute discards the card: Bone Miser ("whenever you discard a noncreature, nonland card, draw a card"; a creature
/// card makes a Zombie)
#[test]
#[ignore = "adv: transmuting Dizzy Spell or Muddle is no discard, open"]
fn transmute_is_a_discard() {
    let mut bad = vec![];
    for (name, find) in TRANSMUTERS {
        for human in [false, true] {
            let mut g = game();
            perm(&mut g, P, "Bone Miser");
            g.player_mut(P).hand.clear();
            library(&mut g, P, &["Forest", find, "Island", "Island"]);
            lands(&mut g, P, "Island", 3, false);
            let c = hand(&mut g, P, &[name])[0];
            let k = g.player(P).perms.len();
            if human {
                pool(&mut g, P, "UUU");
                person(&mut g, P, &[("which?", "transmute")]);
                assert_eq!(play(&mut g, P, c), None);
            } else if hand_go(&mut g, P, c, Some(false), "ransmute").is_none() {
                continue; // the AI does not want it here
            }
            sim_core::engine::life::check_state(&mut g).unwrap();
            assert!(g.player(P).gy.contains(&c), "{name}: setup");
            let paid = g.player(P).hand.len() + (g.player(P).perms.len() - k);
            if paid != 2 {
                bad.push(format!("{name}, human {human}")); // the card found and Bone Miser's payoff
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv: the AI never answers transmute: importance 3, open"]
fn an_ai_tidebinder_answers_a_transmute_that_finds_a_combo_piece() {
    let mut g = game();
    library(&mut g, P, &["Underworld Breach", "Underworld Breach", "Underworld Breach"]);
    lands(&mut g, P, "Island", 3, false);
    lands(&mut g, Q, "Island", 3, false);
    let t = hand(&mut g, Q, &["Tishana's Tidebinder"])[0];
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    let _ = hand_go(&mut g, P, c, Some(false), "transmute");
    assert!(!g.player(Q).hand.contains(&t), "a tutor is worth the Tidebinder");
}

/// a person who casts Tishana's Tidebinder at the first priority they get, against the ability of `name`
fn tidebinder(g: &mut Game, p: PlayerId, name: &'static str) {
    g.player_mut(p).hand.clear();
    hand(g, p, &["Tishana's Tidebinder"]);
    pool(g, p, "UUU");
    let mut sent = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            let first = !std::mem::replace(&mut sent, true);
            return Answer::Action(if first {
                serde_json::json!({"do":"cast", "card":0})
            } else {
                serde_json::json!({"do":"pass"})
            });
        }
        let at = r.choices.iter().position(|c| c.contains(name));
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(at.unwrap_or(0)) }
    }));
    g.humans.add(p, h);
}

#[test]
fn a_person_counters_transmute_and_channel_with_tidebinder() {
    for (name, way) in [
        ("Drift of Phantasms", "transmute"),
        ("Dizzy Spell", "transmute"),
        ("Muddle the Mixture", "transmute"),
        ("Touch the Spirit Realm", "channel"),
    ] {
        for answered in [false, true] {
            let mut g = game();
            let w = perm(&mut g, P, "Eternal Witness");
            g.player_mut(P).hand.clear();
            g.player_mut(P).gy.clear();
            pool(&mut g, P, if way == "channel" { "WW" } else { "UUU" });
            person(&mut g, P, &[("which?", way)]);
            let c = hand(&mut g, P, &[name])[0];
            library(&mut g, P, &["Rhystic Study", "Sol Ring", "Dark Confidant"]);
            if answered {
                tidebinder(&mut g, Q, name);
            }
            assert_eq!(play(&mut g, P, c), None, "{name}");
            assert_eq!(has(&g, Q, "Tishana's Tidebinder"), answered, "{name}: setup");
            assert_eq!(places(&g, c), ["graveyard"], "{name}: the cost stays paid");
            if way == "channel" {
                assert_eq!(g.perm(w).on_bf, answered, "{name}");
            } else {
                assert_eq!(g.player(P).hand.len(), usize::from(!answered), "{name}");
                assert_eq!(g.player(P).library.len(), 2 + usize::from(answered), "{name}");
            }
        }
    }
}

fn derevi_table() -> Game {
    let mut g = game();
    take(&mut g, P, "Derevi, Empyrial Tactician");
    set_commander(&mut g, P, "Derevi, Empyrial Tactician");
    g.player_mut(P).hand.clear();
    g
}

#[test]
fn derevis_ability_is_no_cast_costs_no_tax_and_works_under_cast_locks() {
    for lock in ["", "Drannith Magistrate", "Rule of Law", "Vexing Bauble", "Lavinia, Azorius Renegade"] {
        let mut g = derevi_table();
        if !lock.is_empty() {
            perm(&mut g, Q, lock);
        }
        g.player_mut(P).tax = 6;
        g.active = Some(Q);
        pool(&mut g, P, "CGWU");
        person(&mut g, P, &[]);
        let casts = g.player(P).spells_this_turn;
        let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap();
        assert!(has(&g, P, "Derevi, Empyrial Tactician"), "{lock}: {why:?}");
        assert_eq!((g.player(P).tax, g.player(P).spells_this_turn), (6, casts), "{lock}");
        assert_eq!(g.player(P).pool.total(), 0);
    }
}

#[test]
fn derevis_ability_is_stopped_by_pithing_needle_and_not_offered_without_mana() {
    for (mana, needle) in [("CGW", false), ("CGWU", true)] {
        let mut g = derevi_table();
        g.player_mut(P).tax = 6;
        g.active = Some(Q);
        pool(&mut g, P, mana);
        if needle {
            let c = card(&g, "Derevi, Empyrial Tactician");
            let n = perm(&mut g, Q, "Pithing Needle");
            g.perm_mut(n).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
        }
        person(&mut g, P, &[]);
        let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap();
        assert!(why.is_some() && !has(&g, P, "Derevi, Empyrial Tactician"), "{mana}");
        assert_eq!(g.player(P).pool.total() as usize, mana.len(), "nothing paid");
    }
}

#[test]
fn the_ai_uses_derevis_ability_under_tax_and_is_not_charged_for_it() {
    let mut g = derevi_table();
    g.player_mut(P).tax = 4;
    lands(&mut g, P, "Command Tower", 4, false);
    let casts = g.player(P).spells_this_turn;
    assert!(go(&mut g, P, "Derevi"));
    assert!(has(&g, P, "Derevi, Empyrial Tactician"));
    assert_eq!((g.player(P).tax, g.player(P).spells_this_turn), (4, casts));
    let c = card(&g, "Derevi, Empyrial Tactician");
    assert_eq!(places(&g, c), ["battlefield"]);
}

/// Drannith Magistrate or a one-spell lock: the ability is the only way in, tax or not
#[test]
#[ignore = "adv: the AI ignores Derevi's ability when casting is forbidden, open"]
fn the_ai_uses_derevis_ability_when_it_may_not_cast_it() {
    let mut g = derevi_table();
    perm(&mut g, Q, "Drannith Magistrate");
    lands(&mut g, P, "Command Tower", 4, false);
    let o = options(&mut g, P);
    assert!(o.iter().any(|x| x.0.contains("Derevi")), "{o:?}");
}

#[test]
fn derevis_countered_ability_leaves_it_in_the_command_zone() {
    let mut g = derevi_table();
    g.player_mut(P).tax = 4;
    lands(&mut g, P, "Command Tower", 4, false);
    tidebinder(&mut g, Q, "Derevi");
    assert!(go(&mut g, P, "Derevi"));
    assert!(has(&g, Q, "Tishana's Tidebinder"), "setup");
    let c = card(&g, "Derevi, Empyrial Tactician");
    assert_eq!(places(&g, c), ["command"]);
    assert_eq!(g.player(P).tax, 4);
}

// ================================================================== 6. silenced opponents
/// the same table after Silence, Orim's Chant or Ranger-Captain: opponents can't answer with a noncreature spell
#[test]
#[ignore = "adv: the AI doesn't see Silence or Orim's Chant as silencing, open"]
fn silence_mutes_the_opponents_in_the_ais_reading() {
    for name in ["Silence", "Orim's Chant"] {
        let mut g = table(&[KRAUM, SISAY]);
        g.active = Some(P);
        hand(&mut g, Q, &["Counterspell", "Mana Drain", "Force of Will", "Brainstorm"]);
        lands(&mut g, Q, "Island", 4, false);
        let before = sim_core::ai::t6_table::stop_chance(&g, Q);
        assert!(before > 0.0, "setup");
        free(&mut g, P, name);
        let after = sim_core::ai::t6_table::stop_chance(&g, Q);
        assert!(sim_core::ai::t6_table::muted(&g, Q) && after < before, "{name}: {before} then {after}");
    }
}

#[test]
fn looking_ahead_at_a_silenced_table_leaves_no_silence_behind() {
    let mut g = table(&[KRAUM, SISAY]);
    perm(&mut g, P, "Ranger-Captain of Eos");
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Command Tower", 4, false);
    hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation"]);
    hand(&mut g, Q, &["Counterspell"]);
    lands(&mut g, Q, "Island", 2, false);
    let (rng, locks) = (format!("{:?}", g.rng), g.locks_used);
    options(&mut g, P);
    assert_eq!((g.silence, g.locks_used), (None, locks));
    let _ = rng;
}

#[test]
fn ranger_captain_is_not_wasted_on_a_creature_counter_or_ability() {
    // the only answers left are ones the Captain doesn't stop: the line is weighed with them still counted
    let mut g = table(&[KRAUM, SISAY]);
    g.silence = Some((g.turn_stamp(), P));
    let deck: Vec<CardId> = ["Mystic Snake"; 60].iter().map(|n| card(&g, n)).collect();
    g.player_mut(Q).deck_names = deck.clone().into();
    g.player_mut(Q).library = deck.clone();
    g.player_mut(Q).hand = deck[..5].to_vec();
    lands(&mut g, Q, "Breeding Pool", 5, false);
    let s = sim_core::ai::t6_table::stop_chance(&g, Q);
    assert!(s > 0.0, "creature counterspells still count: {s}");
}

/// what a spell with X, or kicked, costs: an AI that pays for X is not casting it free
#[test]
#[ignore = "adv: the AI takes a paid X or kicked spell for a free one, open"]
fn the_ai_still_casts_paid_x_and_kicked_spells_under_vexing_bauble() {
    let mut bad = vec![];
    for (name, bauble) in [
        ("Walking Ballista", false),
        ("Hangarback Walker", false),
        ("Everflowing Chalice", false),
        ("Walking Ballista", true),
        ("Hangarback Walker", true),
        ("Everflowing Chalice", true),
    ] {
        let mut g = game();
        g.player_mut(P).hand.clear();
        if bauble {
            perm(&mut g, Q, "Vexing Bauble");
        }
        lands(&mut g, P, "Command Tower", 6, false);
        hand(&mut g, P, &[name]);
        let o = options(&mut g, P);
        if !o.iter().any(|x| x.0.contains(name)) {
            bad.push(format!("{name}, Bauble {bauble}: {o:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
#[ignore = "adv: the AI protects with a free spell a hoser counters, open"]
fn the_ai_does_not_protect_with_a_free_spell_vexing_bauble_counters() {
    for bauble in [false, true] {
        let mut g = game();
        g.player_mut(P).hand.clear();
        if bauble {
            perm(&mut g, Q, "Vexing Bauble");
        }
        take(&mut g, P, "Kinnan, Bonder Prodigy");
        set_commander(&mut g, P, "Kinnan, Bonder Prodigy");
        let k = card(&g, "Kinnan, Bonder Prodigy");
        g.player_mut(P).set_cmd_zone(k, false);
        let m = zones::enter(&mut g, P, k, zones::Enter::default()).unwrap();
        g.perm_mut(m).is_cmd = true;
        for _ in 0..3 {
            perm(&mut g, P, "Eternal Witness");
        }
        g.player_mut(P).hand.clear();
        let c = hand(&mut g, P, &["Flawless Maneuver"])[0];
        g.mana_spent = 4;
        g.mana_colored = true;
        let w = hand(&mut g, Q, &["Wrath of God"])[0];
        cast::cast_card(&mut g, Q, w, "hand", Ctx::default()).unwrap();
        if bauble {
            assert!(g.player(P).hand.contains(&c), "it would be countered: a card for nothing");
        } else {
            assert!(!g.player(P).hand.contains(&c) && g.perm(m).on_bf, "setup: cast free with no Bauble");
        }
    }
}

/// Fertile Footsteps, Rampant Growth, Wrath of God ...: a spell the AI pays for passes, whatever the route
#[test]
fn paid_spells_of_card_code_pass_the_free_spell_hosers() {
    let mut offered = 0;
    // (card, lands, option)
    for (name, land, n, needle) in [
        ("Beanstalk Giant // Fertile Footsteps", "Forest", 3, "Footsteps"),
        ("Everflowing Chalice", "Command Tower", 4, "Chalice"),
        ("Ragavan, Nimble Pilferer", "Mountain", 2, "dash"),
        ("Jaxis, the Troublemaker", "Mountain", 2, "blitz"),
    ] {
        for hoser in HOSERS {
            let mut g = game();
            g.active = Some(P);
            g.player_mut(P).hand.clear();
            let c = hand(&mut g, P, &[name, "Forest"])[0];
            lands(&mut g, P, land, n, false);
            library(&mut g, P, &["Forest", "Forest", "Forest", "Forest"]);
            perm(&mut g, Q, hoser);
            let f = g.registry.get(c).unwrap().hand_options.unwrap();
            let o = f(&mut g, c, P, Some(false)).unwrap().into_iter().find(|o| o.label.contains(needle));
            // (Void Mirror, a kicked Chalice: `the_ai_still_casts_paid_x_and_kicked_spells_under_vexing_bauble`)
            let Some(o) = o else { continue };
            offered += 1;
            g.log = Some(vec![]);
            sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
            let log = g.log.as_ref().unwrap().join("\n");
            assert!(!log.contains("is countered as it is cast"), "{name}, {hoser}: {log}");
        }
    }
    assert!(offered >= 6, "setup: {offered} offered");
}

#[test]
fn free_casts_leave_no_record_and_are_countered_after_a_paid_spell() {
    // paid spell, then a copy, a rebound and a zero-cost spell: each is cast without mana
    for hoser in ["Vexing Bauble", "Void Mirror"] {
        let mut g = game();
        perm(&mut g, Q, hoser);
        lands(&mut g, P, "Island", 4, false);
        assert!(mana::pay(&mut g, P, 2, "UU", false).unwrap());
        let c = take(&mut g, P, "Night's Whisper");
        let _ = c;
        let n = g.player(P).hand.len();
        cast::cast_spell_copy(&mut g, P, c, None).unwrap();
        assert_eq!(g.player(P).hand.len(), n, "{hoser}: a copy cast without paying");
        assert!(places(&g, c).is_empty(), "{hoser}: a copy ceases to exist");
        assert_eq!((g.mana_spent, g.mana_colored), (0, false));
    }
}

#[test]
fn cast_triggers_happen_and_costs_stay_paid_when_the_spell_is_countered_as_it_is_cast() {
    // Whipcorder face down (card code) and Llanowar Elves (`cast_card`), under Chalice of the Void
    for (name, way, n, mana) in [("Whipcorder", "face down", 0, "WWW"), ("Llanowar Elves", "", 1, "G")] {
        let mut g = game();
        let ch = perm(&mut g, Q, "Chalice of the Void");
        // (the face-down spell is read as mana value 2 for now: both values, so the test is about the trigger)
        let n = if n == 0 { 2 } else { n };
        g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(n));
        perm(&mut g, Q, "Rhystic Study");
        let h = person(&mut g, P, &[("which?", way)]);
        pool(&mut g, P, mana);
        let c = hand(&mut g, P, &[name])[0];
        let (cards, casts) = (g.player(Q).hand.len(), g.player(P).spells_this_turn);
        assert_eq!(play(&mut g, P, c), None);
        assert_eq!(places(&g, c), ["graveyard"], "{name}: {:?}", questions(&h));
        assert_eq!(g.player(P).pool.total(), 0, "{name}: paid");
        assert_eq!(g.player(P).spells_this_turn, casts + 1, "{name}: cast once");
        assert_eq!(g.player(Q).hand.len(), cards + 1, "{name}: Rhystic Study drew");
    }
}

/// a person's Hydroid Krasis: "when you cast this spell, you gain half X life and draw half X cards"
#[test]
#[ignore = "adv: a person's Hydroid Krasis does nothing, open"]
fn a_persons_hydroid_krasis_does_what_it_says() {
    let mut g = game();
    person(&mut g, P, &[("choose X", "X = 4")]);
    pool(&mut g, P, "GUUUUU");
    let c = hand(&mut g, P, &["Hydroid Krasis"])[0];
    let (n, l) = (g.player(P).hand.len(), g.player(P).life);
    assert_eq!(play(&mut g, P, c), None);
    assert_eq!((g.player(P).hand.len(), g.player(P).life), (n - 1 + 2, l + 2));
    assert!(has(&g, P, "Hydroid Krasis"), "with four +1/+1 counters");
}

#[test]
#[ignore = "adv: bargaining a token permanent is no sacrifice, open"]
fn bargaining_a_token_is_a_sacrifice() {
    let mut g = game();
    perm(&mut g, Q, "Mayhem Devil");
    let t = token(&mut g, P, 1);
    g.perm_mut(t).ttypes = vec!["artifact"];
    library(&mut g, P, &["Forest"]);
    pool(&mut g, P, "BBBB");
    let h = person(&mut g, P, &[("bargain", "token")]);
    g.log = Some(vec![]);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!g.perm(t).on_bf, "setup: bargained: {:?}", questions(&h));
    let log = g.log.as_ref().unwrap().join("\n");
    assert!(log.contains("Mayhem Devil"), "Mayhem Devil sees the sacrifice: {log}");
}

// ================================================================== 7. the most dangerous spells
/// the share of games (of 40 seeds) in which the AI at Q, holding Counterspell and the mana, counters P's spell
fn countered(keys: &[&str], setup: impl Fn(&mut Game) -> (CardId, Ctx)) -> usize {
    (0..40)
        .filter(|&seed| {
            let mut g = table_with(keys, seed, 40);
            g.active = Some(P);
            g.step = Step::Main1;
            g.player_mut(P).hand.clear();
            g.player_mut(Q).hand.clear();
            let (c, ctx) = setup(&mut g);
            let ctr = hand(&mut g, Q, &["Counterspell"])[0];
            lands(&mut g, Q, "Island", 3, false);
            (g.mana_spent, g.mana_colored) = (2, true);
            cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
            g.player(Q).gy.contains(&ctr)
        })
        .count()
}

const T6: [&str; 2] = [KRAUM, SISAY];

#[test]
#[ignore = "adv: a winning Thassa's Oracle is let through, open"]
fn a_cedh_opponent_counters_thassas_oracle_on_an_empty_library() {
    let n = countered(&T6, |g| {
        g.player_mut(P).library.clear();
        (hand(g, P, &["Thassa's Oracle"])[0], Ctx::default())
    });
    assert_eq!(n, 40, "it wins as it resolves");
}

#[test]
#[ignore = "adv: a winning Thassa's Oracle is let through, open"]
fn any_opponent_counters_thassas_oracle_on_an_empty_library() {
    let n = countered(&[KRAUM, "yshtola"], |g| {
        g.player_mut(P).library.clear();
        (hand(g, P, &["Thassa's Oracle"])[0], Ctx::default())
    });
    assert!(n >= 36, "an empty library is public: {n} of 40");
}

#[test]
#[ignore = "adv: the winning exile spell is let through, open"]
fn a_cedh_opponent_counters_the_exile_spell_with_oracle_on_the_battlefield() {
    for name in ["Demonic Consultation", "Tainted Pact"] {
        let n = countered(&T6, |g| {
            perm(g, P, "Thassa's Oracle");
            (hand(g, P, &[name])[0], Ctx::default())
        });
        assert_eq!(n, 40, "{name}: the win");
    }
}

#[test]
#[ignore = "adv: a winning Underworld Breach is let through, open"]
fn a_cedh_opponent_counters_breach_with_led_on_the_battlefield() {
    let n = countered(&T6, |g| {
        perm(g, P, "Lion's Eye Diamond");
        for _ in 0..12 {
            yard(g, P, "Island");
        }
        yard(g, P, "Brain Freeze");
        (hand(g, P, &["Underworld Breach"])[0], Ctx::default())
    });
    assert_eq!(n, 40, "Breach, Lion's Eye Diamond and Brain Freeze in the graveyard: all public");
}

#[test]
#[ignore = "adv: Intuition is worth 0 and never countered, open"]
fn a_cedh_opponent_counters_intuition_sometimes() {
    let n = countered(&T6, |g| (hand(g, P, &["Intuition"])[0], Ctx::default()));
    assert!(n > 0, "an instant three-card tutor is rated 0 and never countered");
}

#[test]
#[ignore = "adv: Doomsday is rated an ordinary spell, open"]
fn a_cedh_opponent_counters_doomsday() {
    let n = countered(&T6, |g| (hand(g, P, &["Doomsday"])[0], Ctx::default()));
    assert!(n >= 30, "Doomsday is the win unless it is answered: {n} of 40");
}

#[test]
#[ignore = "adv: an extra turn is rated an ordinary spell, open"]
fn a_cedh_opponent_counters_an_extra_turn() {
    let n = countered(&T6, |g| (hand(g, P, &["Temporal Trespass"])[0], Ctx::default()));
    assert!(n >= 20, "{n} of 40");
}

#[test]
fn a_cedh_opponent_counters_ad_nauseam_every_time() {
    assert_eq!(countered(&T6, |g| (hand(g, P, &["Ad Nauseam"])[0], Ctx::default())), 40);
}

/// the importance of a spell on the stack is read by the opponents: it must not depend on the caster's hidden hand
#[test]
#[ignore = "adv: a spell's importance reads the caster's hidden hand, open"]
fn a_spells_importance_does_not_leak_the_casters_hand() {
    let mut g = table(&T6);
    g.player_mut(P).hand.clear();
    let c = hand(&mut g, P, &["Demonic Consultation"])[0];
    let a = cast::spell_imp(&g, P, c, &Ctx::default()).0;
    hand(&mut g, P, &["Thassa's Oracle"]);
    let b = cast::spell_imp(&g, P, c, &Ctx::default()).0;
    assert_eq!(a, b, "Thassa's Oracle in hand is hidden");
}

// ================================================================== 9. look-ahead
#[test]
fn options_and_copies_leave_the_real_game_and_its_random_numbers_alone() {
    let mut g = derevi_table();
    g.player_mut(P).tax = 4;
    lands(&mut g, P, "Command Tower", 6, false);
    library(&mut g, P, &["Rhystic Study", "Sol Ring", "Demonic Tutor", "Talon Gates of Madara"]);
    perm(&mut g, P, "Ranger-Captain of Eos");
    perm(&mut g, Q, "Archon of Cruelty");
    let cards = ["Drift of Phantasms", "Dizzy Spell", "Muddle the Mixture", "Touch the Spirit Realm", "Endurance"];
    g.player_mut(P).hand.clear();
    hand(&mut g, P, &cards);
    let h = person(&mut g, Q, &[]);
    let asked = h.asked().len();
    let mut twin = sim_core::ai::search::clone(&mut g);
    let state = |g: &Game| {
        let pl = |p: PlayerId| {
            let q = g.player(p);
            (q.hand.clone(), q.library.clone(), q.gy.clone(), q.exile.clone(), q.perms.clone(), q.lands.clone())
        };
        (pl(P), pl(Q), g.silence, g.mana_spent, g.stack.len(), g.player(P).life)
    };
    let before = state(&g);
    let n = brain::main_options(&mut g, P, false).unwrap().len();
    for i in 0..n {
        let mut s = sim_core::ai::search::clone(&mut g);
        let o = brain::main_options(&mut s, P, false).unwrap();
        if let Some(a) = o.get(i).and_then(|o| o.act.as_ref()) {
            let _ = sim_core::ai::act::perform(&mut s, P, a);
        }
    }
    assert!(n > 3, "setup");
    assert_eq!(state(&g), before);
    assert_eq!(h.asked().len(), asked, "nobody was asked");
    assert_eq!(g.rng.random(), twin.rng.random(), "the random stream is where it was");
}

// ================================================================== copies of the abilities, more seats
#[test]
fn a_persons_copied_transmute_finds_two_cards() {
    for (name, find) in TRANSMUTERS {
        let mut g = game();
        perm(&mut g, P, "Rings of Brighthearth");
        g.player_mut(P).hand.clear();
        pool(&mut g, P, "UUUUUUU");
        person(&mut g, P, &[("which?", "transmute")]);
        let c = hand(&mut g, P, &[name])[0];
        library(&mut g, P, &["Forest", find, find, "Island"]);
        assert_eq!(play(&mut g, P, c), None);
        assert_eq!(g.player(P).hand.len(), 2, "{name}: the ability and its copy each find one");
        assert_eq!(g.player(P).library.len(), 2, "{name}");
        assert_eq!(places(&g, c), ["graveyard"], "{name}: discarded once");
    }
}

#[test]
fn a_copied_derevi_ability_puts_one_derevi_onto_the_battlefield() {
    let mut g = derevi_table();
    perm(&mut g, P, "Rings of Brighthearth");
    g.active = Some(Q);
    pool(&mut g, P, "CGWUUU");
    person(&mut g, P, &[]);
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap(), None);
    let c = card(&g, "Derevi, Empyrial Tactician");
    assert_eq!(places(&g, c), ["battlefield"]);
}

#[test]
fn a_person_may_still_cast_derevi_and_backing_out_costs_nothing() {
    for (way, paid) in [("cast Derevi", true), ("", false)] {
        let mut g = derevi_table();
        g.active = Some(P);
        g.step = Step::Main1;
        pool(&mut g, P, "CGWUCC");
        let h = person(&mut g, P, &[("Tactician: which?", way)]);
        let casts = g.player(P).spells_this_turn;
        human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap();
        assert_eq!(has(&g, P, "Derevi, Empyrial Tactician"), paid, "{:?}", questions(&h));
        assert_eq!(g.player(P).spells_this_turn - casts, u32::from(paid));
        assert_eq!(g.player(P).tax, if paid { 2 } else { 0 });
        assert_eq!(g.player(P).pool.total(), if paid { 3 } else { 6 });
    }
}

/// a person at Q answers the AI's transmute: Azorius Guildmage's {2}{U} counters the ability
#[test]
fn the_ais_transmute_asks_a_person_and_a_copied_game_does_not() {
    let mut g = game();
    perm(&mut g, Q, "Azorius Guildmage");
    lands(&mut g, Q, "Island", 3, false);
    lands(&mut g, P, "Island", 3, false);
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    library(&mut g, P, &["Rhystic Study", "Rhystic Study"]);
    let h = person(&mut g, Q, &[]);
    let mut s = sim_core::ai::search::clone(&mut g);
    assert_eq!(hand_go(&mut s, P, c, Some(false), "transmute"), Some(true));
    assert!(h.asked().is_empty(), "the copy asked");
    assert_eq!(hand_go(&mut g, P, c, Some(false), "transmute"), Some(true));
    assert_eq!(h.asked().iter().filter(|r| r.kind == "priority").count(), 1);
}
