//! Engine audit follow-up: a person makes every choice these cards give, and the missing clauses work.
//! Oracle text: code/data/scryfall_cache.json.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, mana, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game};
use sim_core::testkit::parts;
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

fn library(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<CardId> {
    let cards: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards.clone();
    cards
}

/// cast a card that is already paid for
fn resolve(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    let _ = cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).any(|&m| g.perm(m).name == name)
}

/// A person: for each request, the first rule whose key is in the prompt picks the first choice that holds its value
/// (an empty value: the last choice, which is the way out). A yes/no question is yes unless a rule says "no". A
/// priority request passes. Anything else takes the first choice.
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

fn use_perm(g: &mut Game, p: PlayerId, m: PermId) -> Option<String> {
    let index = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"use", "perm":index})).unwrap()
}

// ------------------------------------------------------------------ Eternal Witness, Mnemonic Wall
#[test]
fn witness_ai_returns_any_card() {
    let mut g = game();
    let c = yard(&mut g, P, "Forest");
    perm(&mut g, P, "Eternal Witness");
    assert!(g.player(P).hand.contains(&c));
}

#[test]
fn witness_ai_picks_by_value_not_by_list_order() {
    let mut g = game();
    yard(&mut g, P, "Forest");
    let cradle = yard(&mut g, P, "Gaea's Cradle");
    perm(&mut g, P, "Eternal Witness");
    assert!(g.player(P).hand.contains(&cradle), "Cradle is worth more than a basic Forest");
}

#[test]
fn witness_person_chooses_the_card() {
    let mut g = game();
    let forest = yard(&mut g, P, "Forest");
    let tutor = yard(&mut g, P, "Demonic Tutor");
    let h = person(&mut g, P, &[("Eternal Witness", "Forest")]);
    perm(&mut g, P, "Eternal Witness");
    assert!(saw(&h, "Demonic Tutor"), "every graveyard card is offered: {:?}", h.asked());
    assert!(g.player(P).hand.contains(&forest));
    assert!(g.player(P).gy.contains(&tutor));
}

#[test]
fn witness_person_may_decline() {
    let mut g = game();
    let forest = yard(&mut g, P, "Forest");
    person(&mut g, P, &[("Eternal Witness", "")]);
    perm(&mut g, P, "Eternal Witness");
    assert!(g.player(P).gy.contains(&forest));
}

#[test]
fn mnemonic_wall_person_chooses_an_instant_or_sorcery() {
    let mut g = game();
    yard(&mut g, P, "Forest");
    let bs = yard(&mut g, P, "Brainstorm");
    let tutor = yard(&mut g, P, "Demonic Tutor");
    let h = person(&mut g, P, &[("Mnemonic Wall", "Demonic Tutor")]);
    perm(&mut g, P, "Mnemonic Wall");
    assert!(!saw(&h, "Forest"));
    assert!(g.player(P).hand.contains(&tutor));
    assert!(g.player(P).gy.contains(&bs));
}

// ------------------------------------------------------------------ Chrome Mox
#[test]
fn chrome_mox_person_chooses_the_imprinted_card() {
    let mut g = game();
    let cs = hand(&mut g, P, &["Brainstorm", "Demonic Tutor"]);
    person(&mut g, P, &[("Chrome Mox", "Demonic Tutor")]);
    resolve(&mut g, P, "Chrome Mox");
    assert!(g.player(P).exile.contains(&cs[1]));
    assert!(g.player(P).hand.contains(&cs[0]));
}

#[test]
fn chrome_mox_person_may_decline() {
    let mut g = game();
    hand(&mut g, P, &["Brainstorm"]);
    person(&mut g, P, &[("Chrome Mox", "")]);
    resolve(&mut g, P, "Chrome Mox");
    assert!(g.player(P).exile.is_empty());
    assert_eq!(g.player(P).hand.len(), 1);
}

// ------------------------------------------------------------------ Derevi
#[test]
fn derevi_person_taps_an_opposing_rock_on_entry() {
    let mut g = game();
    let ring = perm(&mut g, Q, "Sol Ring");
    let h = person(&mut g, P, &[("Derevi", "Sol Ring"), ("tap or untap it", "yes"), ("tap or untap ", "tap")]);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(g.perm(ring).tapped, "asked: {:?}", h.asked());
}

#[test]
fn derevi_person_untaps_a_land_on_combat_damage() {
    let mut g = game();
    let d = perm(&mut g, P, "Derevi, Empyrial Tactician");
    let l = lands(&mut g, P, "Forest", 1, true)[0];
    let h = person(&mut g, P, &[("Derevi", "Forest"), ("tap or untap it", "yes"), ("tap or untap ", "untap")]);
    let hook = g.registry.get(g.perm(d).card()).unwrap().combat_damage.unwrap();
    hook(&mut g, d, P, d, Q, 2).unwrap();
    assert!(!g.perm(l).tapped, "asked: {:?}", h.asked());
}

#[test]
fn derevi_person_may_do_nothing() {
    let mut g = game();
    let l = lands(&mut g, P, "Forest", 1, true)[0];
    person(&mut g, P, &[("Derevi", "Forest"), ("tap or untap", "")]);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(g.perm(l).tapped);
}

#[test]
fn derevi_ai_untaps_its_tapped_rock() {
    let mut g = game();
    let ring = perm(&mut g, P, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(!g.perm(ring).tapped);
}

// ------------------------------------------------------------------ Endurance
#[test]
fn endurance_person_targets_a_small_graveyard() {
    let mut g = game();
    yard(&mut g, Q, "Forest");
    yard(&mut g, Q, "Brainstorm");
    let q = g.player(Q).name;
    person(&mut g, P, &[("Endurance", q)]);
    perm(&mut g, P, "Endurance");
    assert!(g.player(Q).gy.is_empty());
}

#[test]
fn endurance_person_may_choose_no_player() {
    let mut g = game();
    for _ in 0..5 {
        yard(&mut g, Q, "Forest");
    }
    person(&mut g, P, &[("Endurance", "")]);
    perm(&mut g, P, "Endurance");
    assert_eq!(g.player(Q).gy.len(), 5);
}

#[test]
fn endurance_person_evokes_with_the_card_they_pick() {
    let mut g = game();
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves", "Birds of Paradise"]);
    lands(&mut g, P, "Forest", 3, false);
    person(&mut g, P, &[("exile which green card", "Birds of Paradise")]);
    let alts = sim_core::human::alt::hand_alts(&mut g, P, cs[0]).unwrap();
    let (_, opt) = alts.iter().find(|a| a.0.contains("evoke")).expect("evoke is offered even with the mana to cast it");
    let why = sim_core::human::alt::run(&mut g, P, cs[0], opt).unwrap();
    assert_eq!(why, None);
    assert!(g.player(P).exile.contains(&cs[2]));
    assert!(g.player(P).hand.contains(&cs[1]));
    assert!(g.player(P).gy.contains(&cs[0]), "evoked: sacrificed");
}

// ------------------------------------------------------------------ Loki's Scepter
#[test]
fn loki_person_steals_the_creature_they_pick() {
    let mut g = game();
    let small = perm(&mut g, Q, "Llanowar Elves");
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(small).tapped = true;
    person(&mut g, P, &[("Loki", "Llanowar Elves")]);
    perm(&mut g, P, "Loki's Scepter");
    assert!(g.player(P).perms.contains(&small), "gained control");
    assert!(!g.perm(small).tapped);
}

#[test]
fn loki_person_may_target_their_own_creature() {
    let mut g = game();
    let mine = perm(&mut g, P, "Llanowar Elves");
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(mine).tapped = true;
    person(&mut g, P, &[("Loki", "Llanowar Elves")]);
    perm(&mut g, P, "Loki's Scepter");
    assert!(!g.perm(mine).tapped, "untap that creature");
}

// ------------------------------------------------------------------ Silas Renn
#[test]
fn silas_person_chooses_the_artifact_and_may_cast_it() {
    let mut g = game();
    let s = perm(&mut g, P, "Silas Renn, Seeker Adept");
    let petal = yard(&mut g, P, "Lotus Petal");
    yard(&mut g, P, "Sol Ring");
    person(&mut g, P, &[("Silas Renn", "Lotus Petal")]);
    let hook = g.registry.get(g.perm(s).card()).unwrap().combat_damage.unwrap();
    hook(&mut g, s, P, s, Q, 2).unwrap();
    let opts = human::abilities_of(&mut g, P, s).unwrap();
    assert!(opts.iter().any(|o| o.0.contains("Lotus Petal")), "{:?}", opts.iter().map(|o| &o.0).collect::<Vec<_>>());
    assert!(opts.iter().all(|o| !o.0.contains("Sol Ring")), "only the chosen card");
    assert!(g.player(P).gy.contains(&petal));
}

// ------------------------------------------------------------------ Growing Rites of Itlimoc
const RITES: &str = "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun";

#[test]
fn rites_person_chooses_the_creature_and_the_bottom_order() {
    let mut g = game();
    // top of the library is the end of the list
    let cs = library(&mut g, P, &["Island", "Forest", "Llanowar Elves", "Kinnan, Bonder Prodigy", "Brainstorm"]);
    let h = person(&mut g, P, &[("Growing Rites", "Kinnan"), ("bottom", "Brainstorm")]);
    perm(&mut g, P, RITES);
    assert!(g.player(P).hand.contains(&cs[3]), "asked: {:?}", h.asked());
    let lib = &g.player(P).library;
    assert_eq!(lib.len(), 4);
    assert_eq!(*lib.last().unwrap(), cs[0], "the card below the four stays on top");
    assert_eq!(lib[2], cs[4], "the first card put on the bottom is the highest of them: {lib:?}");
}

#[test]
fn rites_person_may_take_nothing() {
    let mut g = game();
    library(&mut g, P, &["Llanowar Elves", "Kinnan, Bonder Prodigy"]);
    person(&mut g, P, &[("Growing Rites", "")]);
    perm(&mut g, P, RITES);
    assert!(g.player(P).hand.is_empty());
    assert_eq!(g.player(P).library.len(), 2);
}

// ------------------------------------------------------------------ Touch the Spirit Realm
#[test]
fn touch_person_chooses_what_to_exile_their_own_included() {
    let mut g = game();
    let mine = perm(&mut g, P, "Sol Ring");
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("Touch the Spirit Realm", "Sol Ring")]);
    perm(&mut g, P, "Touch the Spirit Realm");
    assert!(!g.perm(mine).on_bf);
    assert!(has(&g, Q, "Kinnan, Bonder Prodigy"));
}

#[test]
fn touch_person_may_exile_nothing() {
    let mut g = game();
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("Touch the Spirit Realm", "")]);
    perm(&mut g, P, "Touch the Spirit Realm");
    assert!(has(&g, Q, "Kinnan, Bonder Prodigy"));
}

#[test]
fn touch_person_channels_an_opposing_creature_on_the_opponents_turn() {
    let mut g = game();
    let kinnan = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    perm(&mut g, Q, "Sol Ring");
    let c = hand(&mut g, P, &["Touch the Spirit Realm"])[0];
    g.active = Some(Q);
    g.player_mut(P).pool.add('W', 2);
    // (a person's channel is one of the hand card's ways, `human::cards`)
    person(&mut g, P, &[("which?", "channel"), ("which target", "Kinnan")]);
    let i = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    assert_eq!(sim_core::human::human::apply(&mut g, P, &serde_json::json!({"do":"cast","card":i})).unwrap(), None);
    assert!(!g.perm(kinnan).on_bf);
    assert!(g.player(P).gy.contains(&c));
}

// ------------------------------------------------------------------ Tyvar
#[test]
fn tyvar_person_chooses_the_untap_target() {
    let mut g = game();
    let a = perm(&mut g, P, "Llanowar Elves");
    let b = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(a).tapped = true;
    g.perm_mut(b).tapped = true;
    let t = perm(&mut g, P, "Tyvar, Jubilant Brawler");
    person(&mut g, P, &[("which ability", "+1"), ("Tyvar", "Kinnan")]);
    assert_eq!(use_perm(&mut g, P, t), None);
    assert!(!g.perm(b).tapped && g.perm(a).tapped);
}

#[test]
fn tyvar_person_minus_two_is_offered_and_may_decline_the_return() {
    let mut g = game();
    let t = perm(&mut g, P, "Tyvar, Jubilant Brawler");
    g.perm_mut(t).loyalty = Some(2);
    library(&mut g, P, &["Llanowar Elves", "Forest", "Island", "Birds of Paradise"]);
    let h = person(&mut g, P, &[("which ability", "-2"), ("return", "")]);
    assert_eq!(use_perm(&mut g, P, t), None, "asked: {:?}", h.asked());
    assert_eq!(g.player(P).gy.len(), 4, "three milled and Tyvar; nothing returned: {:?}", g.player(P).gy);
    assert!(g.player(P).perms.is_empty());
}

#[test]
fn tyvar_person_chooses_the_returned_creature() {
    let mut g = game();
    let t = perm(&mut g, P, "Tyvar, Jubilant Brawler");
    yard(&mut g, P, "Llanowar Elves");
    library(&mut g, P, &["Forest", "Island", "Birds of Paradise"]);
    person(&mut g, P, &[("which ability", "-2"), ("return", "Birds of Paradise")]);
    assert_eq!(use_perm(&mut g, P, t), None);
    assert!(has(&g, P, "Birds of Paradise") && !has(&g, P, "Llanowar Elves"));
}

// ------------------------------------------------------------------ Grinding Station
#[test]
fn station_person_mills_the_player_they_pick() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    let ring = perm(&mut g, P, "Sol Ring");
    let me = g.player(P).name;
    let n = g.player(P).library.len();
    person(&mut g, P, &[("sacrifice", "Sol Ring"), ("mill", me)]);
    assert_eq!(use_perm(&mut g, P, st), None);
    assert_eq!(g.player(P).library.len(), n - 3);
    assert!(!g.perm(ring).on_bf);
    assert!(g.perm(st).tapped);
}

#[test]
fn station_person_can_sacrifice_the_station_or_a_treasure() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    zones::add_treasure(&mut g, P, 1).unwrap();
    let h = person(&mut g, P, &[("sacrifice", "Grinding Station")]);
    let n = g.player(Q).library.len();
    assert_eq!(use_perm(&mut g, P, st), None);
    assert!(saw(&h, "Treasure"), "{:?}", h.asked());
    assert!(!g.perm(st).on_bf);
    assert!(g.player(Q).library.len() < n || g.player(P).gy.len() > 1);
}

#[test]
fn station_person_may_leave_it_tapped() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    g.perm_mut(st).tapped = true;
    person(&mut g, P, &[("untap", "no")]);
    perm(&mut g, P, "Sol Ring");
    assert!(g.perm(st).tapped);
}

// ------------------------------------------------------------------ Ertai Resurrected
#[test]
fn ertai_person_chooses_the_creature_to_destroy() {
    let mut g = game();
    let elf = perm(&mut g, Q, "Llanowar Elves");
    let kinnan = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    let n = g.player(Q).hand.len();
    person(&mut g, P, &[("choose a mode", "Destroy"), ("Ertai", "Llanowar Elves")]);
    perm(&mut g, P, "Ertai Resurrected");
    assert!(!g.perm(elf).on_bf && g.perm(kinnan).on_bf);
    assert_eq!(g.player(Q).hand.len(), n + 1);
}

#[test]
fn ertai_person_may_choose_no_mode() {
    let mut g = game();
    let kinnan = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    // (main asks one question, every mode's targets and "choose neither", the last)
    person(&mut g, P, &[("choose up to one", "")]);
    perm(&mut g, P, "Ertai Resurrected");
    assert!(g.perm(kinnan).on_bf);
}

// ------------------------------------------------------------------ Crop Rotation
#[test]
fn crop_rotation_person_chooses_the_sacrifice_and_the_land() {
    let mut g = game();
    let ls = lands(&mut g, P, "Forest", 1, false);
    let isle = lands(&mut g, P, "Island", 1, false)[0];
    library(&mut g, P, &["Forest", "Gaea's Cradle", "Talon Gates of Madara"]);
    person(&mut g, P, &[("sacrifice", "Island"), ("Search", "Talon Gates")]);
    resolve(&mut g, P, "Crop Rotation");
    assert!(!g.perm(isle).on_bf && g.perm(ls[0]).on_bf);
    assert!(has(&g, P, "Talon Gates of Madara"));
}

#[test]
fn crop_rotation_fetched_land_runs_its_entry_ability() {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, false);
    library(&mut g, P, &["Talon Gates of Madara"]);
    let t = perm(&mut g, Q, "Hullbreaker Horror");
    resolve(&mut g, P, "Crop Rotation");
    assert!(g.perm(t).phased);
}

#[test]
fn crop_rotation_ai_takes_a_land_when_no_line_needs_one() {
    let mut g = game();
    lands(&mut g, P, "Island", 2, false);
    library(&mut g, P, &["Forest", "Talon Gates of Madara"]);
    resolve(&mut g, P, "Crop Rotation");
    assert_eq!(g.player(P).lands.len(), 2, "one sacrificed, one found");
}

// ------------------------------------------------------------------ Beseech the Mirror
#[test]
fn beseech_person_chooses_the_fodder_and_casts_the_card() {
    let mut g = game();
    let ring = perm(&mut g, P, "Sol Ring");
    let remora = perm(&mut g, P, "Mystic Remora");
    library(&mut g, P, &["Demonic Tutor", "Llanowar Elves"]);
    g.player_mut(P).pool.add('B', 4);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    person(&mut g, P, &[("bargain", "Mystic Remora"), ("Search", "Llanowar Elves"), ("without paying", "yes")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(g.perm(ring).on_bf && !g.perm(remora).on_bf);
    assert!(has(&g, P, "Llanowar Elves"));
}

#[test]
fn beseech_person_may_keep_the_card_in_hand() {
    let mut g = game();
    perm(&mut g, P, "Sol Ring");
    let cs = library(&mut g, P, &["Llanowar Elves"]);
    g.player_mut(P).pool.add('B', 4);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    person(&mut g, P, &[("bargain", "Sol Ring"), ("without paying", "no")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(g.player(P).hand.contains(&cs[0]));
}

#[test]
fn beseech_person_without_bargain_gets_the_card_to_hand() {
    let mut g = game();
    let ring = perm(&mut g, P, "Sol Ring");
    let cs = library(&mut g, P, &["Llanowar Elves"]);
    g.player_mut(P).pool.add('B', 4);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    let h = person(&mut g, P, &[("bargain", "")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(g.perm(ring).on_bf && g.player(P).hand.contains(&cs[0]));
    assert!(!saw(&h, "without paying"));
}

// ------------------------------------------------------------------ Sowing Mycospawn
#[test]
fn mycospawn_fetched_land_runs_its_entry_ability() {
    let mut g = game();
    library(&mut g, P, &["Talon Gates of Madara"]);
    let t = perm(&mut g, Q, "Hullbreaker Horror");
    resolve(&mut g, P, "Sowing Mycospawn");
    assert!(g.perm(t).phased, "Talon Gates phases out the creature as it enters");
}

#[test]
fn mycospawn_person_kicks_and_chooses_both_lands() {
    let mut g = game();
    let theirs = lands(&mut g, Q, "Forest", 1, false)[0];
    let isle = lands(&mut g, Q, "Island", 1, false)[0];
    library(&mut g, P, &["Forest", "Gaea's Cradle"]);
    for c in "GCCCCC".chars() {
        g.player_mut(P).pool.add(c, 1);
    }
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    let h = person(&mut g, P, &[("kicker", "kick it"), ("exile", "Island"), ("Search", "Forest")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(!g.perm(isle).on_bf && g.perm(theirs).on_bf, "asked: {:?}", h.asked());
    assert!(has(&g, P, "Forest") && !has(&g, P, "Gaea's Cradle"));
    assert_eq!(g.player(P).pool.total(), 0);
}

#[test]
fn mycospawn_person_may_decline_the_kicker() {
    let mut g = game();
    let theirs = lands(&mut g, Q, "Forest", 1, false)[0];
    for c in "GCCCCC".chars() {
        g.player_mut(P).pool.add(c, 1);
    }
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    person(&mut g, P, &[("kicker", "no kicker")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(g.perm(theirs).on_bf);
    assert_eq!(g.player(P).pool.total(), 2);
}

#[test]
fn mycospawn_ai_pays_the_kicker_when_it_can() {
    let mut g = game();
    let theirs = lands(&mut g, Q, "Gaea's Cradle", 1, false)[0];
    lands(&mut g, P, "Ancient Tomb", 1, false);
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    let _ = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert!(!g.perm(theirs).on_bf);
    assert!(g.player(P).lands.iter().any(|&l| g.perm(l).name == "Ancient Tomb" && g.perm(l).tapped));
}

// ------------------------------------------------------------------ transmute
#[test]
fn drift_person_is_offered_transmute_for_any_card_and_picks_it() {
    let mut g = game();
    let cs = library(&mut g, P, &["Forest", "Rhystic Study"]);
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    g.player_mut(P).pool.add('U', 3);
    person(&mut g, P, &[("Search", "")]);
    let alts = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
    let (_, opt) = alts.iter().find(|a| a.0.contains("transmute")).expect("offered with any library");
    let h = person(&mut g, P, &[("Search", "Rhystic Study")]);
    assert_eq!(sim_core::human::alt::run(&mut g, P, c, opt).unwrap(), None);
    assert!(saw(&h, "Rhystic Study"));
    assert!(g.player(P).hand.contains(&cs[1]));
}

#[test]
fn dizzy_person_transmutes_and_picks_the_card() {
    let mut g = game();
    let cs = library(&mut g, P, &["Sol Ring", "Brainstorm", "Forest"]);
    let c = hand(&mut g, P, &["Dizzy Spell"])[0];
    g.player_mut(P).pool.add('U', 3);
    let h = person(&mut g, P, &[("Dizzy Spell", "Brainstorm")]);
    let alts = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
    let (_, opt) = alts.iter().find(|a| a.0.contains("transmute")).expect("transmute offered");
    assert_eq!(sim_core::human::alt::run(&mut g, P, c, opt).unwrap(), None);
    assert!(saw(&h, "Sol Ring") && saw(&h, "Brainstorm"), "asked: {:?}", h.asked());
    assert!(g.player(P).hand.contains(&cs[1]));
}

#[test]
fn transmute_is_sorcery_speed_for_a_person() {
    let mut g = game();
    library(&mut g, P, &["Brainstorm"]);
    let cs = hand(&mut g, P, &["Dizzy Spell", "Drift of Phantasms"]);
    g.player_mut(P).pool.add('U', 6);
    person(&mut g, P, &[]);
    g.active = Some(Q);
    for c in cs {
        let alts = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
        assert!(alts.iter().all(|a| !a.0.contains("transmute")), "not on an opponent's turn");
    }
}

#[test]
fn dizzy_person_chooses_the_creature() {
    let mut g = game();
    perm(&mut g, Q, "Llanowar Elves");
    let kinnan = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.player_mut(P).pool.add('U', 1);
    let c = hand(&mut g, P, &["Dizzy Spell"])[0];
    let before = sim_core::engine::values::epow(&g, kinnan);
    person(&mut g, P, &[("Dizzy Spell", "Kinnan")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert_eq!(sim_core::engine::values::epow(&g, kinnan), (before - 3).max(0));
    assert_eq!(before, 2, "setup");
}

// ------------------------------------------------------------------ Lavinia
#[test]
fn lavinia_counters_a_spell_no_mana_was_spent_on() {
    let mut g = game();
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    let c = resolve(&mut g, P, "Lotus Petal");
    assert!(g.player(P).gy.contains(&c));
    assert!(!has(&g, P, "Lotus Petal"));
}

#[test]
fn lavinia_leaves_paid_spells_and_her_own_controllers_alone() {
    let mut g = game();
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    lands(&mut g, P, "Forest", 1, false);
    person(&mut g, P, &[]);
    g.player_mut(P).pool.add('G', 1);
    let c = hand(&mut g, P, &["Llanowar Elves"])[0];
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(has(&g, P, "Llanowar Elves"));
    let petal = resolve(&mut g, Q, "Lotus Petal");
    assert!(!g.player(Q).gy.contains(&petal));
}

// ------------------------------------------------------------------ Wan Shi Tong
#[test]
fn wan_shi_tong_person_casts_for_x() {
    let mut g = game();
    let c = hand(&mut g, P, &["Wan Shi Tong, Librarian"])[0];
    g.player_mut(P).pool.add('U', 7);
    person(&mut g, P, &[("choose X", "X = 5")]);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    let m = *g.player(P).perms.last().unwrap();
    assert_eq!(g.perm(m).plus, 5);
    assert_eq!(g.player(P).hand.len(), 2);
}

#[test]
fn wan_shi_tong_entering_uncast_gets_nothing() {
    let mut g = game();
    let m = perm(&mut g, P, "Wan Shi Tong, Librarian");
    assert_eq!(g.perm(m).plus, 0);
    assert!(g.player(P).hand.is_empty());
}

#[test]
fn wan_shi_tong_ai_cast_gets_its_counters_once() {
    let mut g = game();
    let c = hand(&mut g, P, &["Wan Shi Tong, Librarian"])[0];
    lands(&mut g, P, "Island", 6, false);
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let opt = f(&mut g, c, P, None).unwrap().remove(0);
    assert!(sim_core::ai::act::perform(&mut g, P, opt.act.as_ref().unwrap()).unwrap());
    let m = *g.player(P).perms.last().unwrap();
    assert_eq!(g.perm(m).plus, 4);
    assert_eq!(g.player(P).hand.len(), 2);
}

// ------------------------------------------------------------------ Hullbreaker Horror
#[test]
fn hullbreaker_person_bounces_their_own_rock() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    let ring = perm(&mut g, P, "Sol Ring");
    person(&mut g, P, &[("choose a mode", "permanent"), ("Hullbreaker", "Sol Ring")]);
    resolve(&mut g, P, "Lotus Petal");
    assert!(!g.perm(ring).on_bf);
    assert!(has(&g, Q, "Kinnan, Bonder Prodigy"));
}

#[test]
fn hullbreaker_person_may_choose_no_mode() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("choose a mode", "")]);
    resolve(&mut g, P, "Lotus Petal");
    assert!(g.perm(k).on_bf);
}

#[test]
fn hullbreaker_person_returns_an_opposing_spell() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    let brainstorm = hand(&mut g, Q, &["Demonic Tutor"])[0];
    g.player_mut(P).pool.add('U', 1);
    let mine = hand(&mut g, P, &["Brainstorm"])[0];
    let mut first = true;
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            if first {
                first = false;
                return Answer::Action(serde_json::json!({"do":"cast", "card":0}));
            }
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if let Some(k) = r.choices.iter().position(|c| r.prompt.contains("mode") && c.contains("spell")) {
            return Answer::Pick(k);
        }
        if let Some(k) = r.choices.iter().position(|c| c.contains("Demonic Tutor")) {
            return Answer::Pick(k);
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h.clone());
    let resolved = cast::cast_card(&mut g, Q, brainstorm, "hand", Ctx::default())
        .unwrap();
    assert!(!resolved || g.player(Q).hand.contains(&brainstorm), "asked: {:?}", h.asked());
    assert!(g.player(Q).hand.contains(&brainstorm), "the opposing spell goes back to its owner's hand");
    assert!(g.player(P).gy.contains(&mine), "the spell that triggered Hullbreaker resolved");
}

#[test]
fn hullbreaker_ai_instant_resolves_and_returns_the_spell() {
    let mut g = game();
    perm(&mut g, Q, "Hullbreaker Horror");
    lands(&mut g, Q, "Plains", 1, false);
    let swords = hand(&mut g, Q, &["Swords to Plowshares"])[0];
    let elf = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    let spell = hand(&mut g, P, &["Demonic Tutor"])[0];
    g.player_mut(P).hand.retain(|&x| x != spell);
    // the opposing spell on the stack, and the AI's response hook (engine/stack.rs calls it from the counter window)
    g.stack.push(sim_core::state::StackItem {
        id: 9000,
        controller: P,
        card: Some(spell),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: false,
        kind: sim_core::state::StackKind::Spell,
        name: "Demonic Tutor".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    assert!(sim_core::cardcode::hullbreaker_counter(&mut g, Q, spell).unwrap(), "Hullbreaker returned it");
    let it = g.stack.iter().find(|it| it.id == 9000).unwrap();
    assert!(it.countered);
    assert!(g.player(Q).gy.contains(&swords));
    assert!(!g.perm(elf).on_bf, "Swords did its job: the spell that triggered Hullbreaker is not lost");
}

// ------------------------------------------------------------------ Agatha's Soul Cauldron
const CAULDRON: &str = "Agatha's Soul Cauldron";

#[test]
fn cauldron_person_exiles_any_card_and_counters_only_for_a_creature() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let forest = yard(&mut g, P, "Forest");
    let elf = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("which ability", "exile"), ("exile which card", "Forest")]);
    assert_eq!(use_perm(&mut g, P, c), None);
    assert!(g.player(P).exile.contains(&forest));
    assert_eq!(g.perm(elf).plus, 0);
}

#[test]
fn cauldron_person_chooses_the_countered_creature() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let dead = yard(&mut g, Q, "Llanowar Elves");
    let a = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    let t = token(&mut g, P, 2);
    person(&mut g, P, &[("which ability", "exile"), ("exile which card", "Llanowar"), ("+1/+1 counter", "Kinnan")]);
    assert_eq!(use_perm(&mut g, P, c), None);
    assert!(g.player(Q).exile.contains(&dead));
    assert_eq!((g.perm(a).plus, g.perm(t).plus), (1, 0));
}

fn exile_with_cauldron(g: &mut Game, c: PermId, name: &str, owner: PlayerId) {
    let dead = yard(g, owner, name);
    let target = name.to_string();
    person(g, P, &[("which ability", "exile"), ("exile which card", &target)]);
    assert_eq!(use_perm(g, P, c), None);
    assert!(g.player(owner).exile.contains(&dead));
    g.perm_mut(c).tapped = false;
}

#[test]
fn cauldron_grants_mana_abilities_to_countered_creatures() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    exile_with_cauldron(&mut g, c, "Llanowar Elves", Q);
    assert_eq!(g.perm(t).plus, 1);
    g.humans = Default::default();
    assert!(mana::can_pay(&g, P, 0, "G", false), "the countered token taps for the Elves' {{G}}");
    assert!(parts::pay(&mut g, P, 0, "G", false).unwrap());
    assert!(g.perm(t).tapped);
}

#[test]
fn cauldron_grants_activated_abilities_to_a_person() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    exile_with_cauldron(&mut g, c, "Thrasios, Triton Hero", P);
    let labels: Vec<String> = human::abilities_of(&mut g, P, t).unwrap().into_iter().map(|a| a.0).collect();
    assert!(labels.iter().any(|l| l.contains("Thrasios")), "{labels:?}");
    // no +1/+1 counter, no ability
    let bare = token(&mut g, P, 1);
    assert!(human::abilities_of(&mut g, P, bare).unwrap().is_empty());
}

#[test]
fn cauldron_person_may_spend_any_colour_on_creature_abilities() {
    let mut g = game();
    perm(&mut g, P, CAULDRON);
    let thr = perm(&mut g, P, "Sisay, Weatherlight Captain");
    library(&mut g, P, &["Kinnan, Bonder Prodigy"]);
    g.player_mut(P).pool.add('C', 5);
    person(&mut g, P, &[]);
    assert_eq!(use_perm(&mut g, P, thr), None, "{{W}}{{U}}{{B}}{{R}}{{G}} paid with any mana");
    assert_eq!(g.player(P).pool.total(), 0);
}

// ------------------------------------------------------------------ Ranger-Captain, Bowmasters
#[test]
fn ai_ranger_captain_offers_silence_before_an_exposed_win() {
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "sisay-legends-toolbox"]);
    let rc = perm(&mut g, P, "Ranger-Captain of Eos");
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Command Tower", 4, false);
    hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation"]);
    hand(&mut g, Q, &["Counterspell"]);
    lands(&mut g, Q, "Island", 2, false);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    let best = opts.iter().max_by(|a, b| a.utility.total_cmp(&b.utility)).unwrap();
    assert!(
        best.label.contains("Ranger-Captain"),
        "{:?}",
        opts.iter().map(|o| (&o.label, o.utility)).collect::<Vec<_>>()
    );
    assert!(sim_core::ai::act::perform(&mut g, P, best.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(rc).on_bf);
    assert!(g.silence.is_some());
}

#[test]
fn ai_ranger_captain_is_kept_when_there_is_no_win_to_protect() {
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "sisay-legends-toolbox"]);
    perm(&mut g, P, "Ranger-Captain of Eos");
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Command Tower", 4, false);
    hand(&mut g, P, &["Brainstorm"]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    assert!(opts.iter().all(|o| !o.label.contains("Ranger-Captain")));
}

#[test]
fn bowmasters_ai_kills_a_key_creature_with_the_draw_ping() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let dork = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(dork).eot_pt = (0, -1);
    let life = g.player(Q).life;
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert!(!g.perm(dork).on_bf);
    assert_eq!(g.player(Q).life, life);
}

#[test]
fn bowmasters_ai_takes_the_last_life_point_first() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let dork = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(dork).eot_pt = (0, -1);
    g.player_mut(Q).life = 1;
    zones::draw(&mut g, Q, 1, false).unwrap();
    // (only a ping at the player takes their life; having lost, they take their permanents with them, CR 800.4a)
    assert!(g.player(Q).life <= 0);
}

#[test]
fn muddle_person_transmutes_for_any_two_drop_and_picks_it() {
    let mut g = game();
    let cs = library(&mut g, P, &["Forest", "Arcane Signet", "Counterspell"]);
    let c = hand(&mut g, P, &["Muddle the Mixture"])[0];
    g.player_mut(P).pool.add('U', 3);
    person(&mut g, P, &[]);
    let alts = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
    let (_, opt) = alts.iter().find(|a| a.0.contains("transmute")).expect("offered with any library");
    let h = person(&mut g, P, &[("Search", "Arcane Signet")]);
    assert_eq!(sim_core::human::alt::run(&mut g, P, c, opt).unwrap(), None);
    assert!(saw(&h, "Arcane Signet") && saw(&h, "Counterspell"), "asked: {:?}", h.asked());
    assert!(g.player(P).hand.contains(&cs[1]));
}

// ---------------------------------------------------------------- the AI and a permanent that counters free spells

#[test]
fn the_ai_does_not_cascade_a_spell_into_vexing_bauble() {
    for bauble in [false, true] {
        let mut g = game();
        if bauble {
            perm(&mut g, Q, "Vexing Bauble");
        }
        let cs = library(&mut g, P, &["Forest", "Brainstorm"]);
        sim_core::impls::legends::cascade(&mut g, P, 5, "cascade").unwrap();
        let p = g.player(P);
        assert_eq!(p.library.contains(&cs[1]), bauble, "Bauble {bauble}: the card goes to the bottom, not the yard");
        assert_eq!(p.gy.contains(&cs[1]), !bauble, "Bauble {bauble}");
    }
}

#[test]
fn the_ai_does_not_discover_a_spell_into_lavinia() {
    let mut g = game();
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    let cs = library(&mut g, P, &["Forest", "Brainstorm"]);
    sim_core::impls::legends::discover(&mut g, P, 3, "discover").unwrap();
    assert!(g.player(P).hand.contains(&cs[1]), "discover: to hand instead");
}

#[test]
fn a_sacrificed_for_flare_is_not_thrown_into_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let m = perm(&mut g, P, "Imperial Recruiter");
    lands(&mut g, P, "Island", 2, false);
    let c = hand(&mut g, P, &["Flare of Duplication"])[0];
    let spell = take(&mut g, P, "Jeska's Will");
    cast::on_cast(&mut g, P, spell).unwrap();
    assert!(g.player(P).hand.contains(&c) && g.perm(m).on_bf);
}

#[test]
fn grand_abolisher_teferi_and_the_flail_mute_the_opponents_too() {
    for name in ["Grand Abolisher", "Teferi, Time Raveler"] {
        let mut g = game();
        g.active = Some(P);
        g.step = sim_core::state::Step::Main1;
        lands(&mut g, Q, "Island", 2, false);
        assert!(!sim_core::ai::t6_table::muted(&g, Q), "setup");
        perm(&mut g, P, name);
        assert!(sim_core::ai::t6_table::muted(&g, Q), "{name}");
    }
}

#[test]
fn spells_that_win_as_they_resolve_are_rated_a_win() {
    let imp = |name: &str, setup: &dyn Fn(&mut Game)| {
        let mut g = game();
        setup(&mut g);
        let c = hand(&mut g, P, &[name])[0];
        cast::spell_imp(&g, P, c, &Ctx::default()).0
    };
    let empty = |g: &mut Game| g.player_mut(P).library.clear();
    assert_eq!(imp("Jace, Wielder of Mysteries", &empty), 9.0);
    // the Maniac needs a draw: at their next draw step it is very likely, with a way to draw now it wins
    assert_eq!(imp("Laboratory Maniac", &empty), 8.0);
    assert_eq!(
        imp("Laboratory Maniac", &|g| {
            empty(g);
            perm(g, P, "Mind Stone");
            lands(g, P, "Island", 1, false);
        }),
        9.0
    );
    assert_eq!(imp("Grapeshot", &|g| g.players.iter_mut().for_each(|q| q.life = if q.id == P { 40 } else { 0 })), 9.0);
    assert_eq!(imp("Temporal Mastery", &|_| {}), 8.0);
    assert!(imp("Underworld Breach", &|_| {}) < 8.0, "nothing to escape yet");
}

#[test]
fn a_spells_importance_reads_no_hidden_card_of_a_combo() {
    let mut g = game();
    let c = hand(&mut g, P, &["Isochron Scepter"])[0];
    let before = cast::spell_imp(&g, P, c, &Ctx::default()).0;
    hand(&mut g, P, &["Dramatic Reversal"]);
    assert_eq!(cast::spell_imp(&g, P, c, &Ctx::default()).0, before);
}

// ---------------------------------------------------------------- where a countered spell goes

fn chalice(g: &mut Game, n: i64) {
    let ch = perm(g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(n));
}

#[test]
fn a_commander_spell_countered_as_card_code_casts_it_may_go_back_to_the_command_zone() {
    let mut g = game();
    chalice(&mut g, 5);
    set_commander(&mut g, P, "Kinnan, Bonder Prodigy");
    let c = card(&g, "Kinnan, Bonder Prodigy");
    g.player_mut(P).set_cmd_zone(c, false);
    cast::countered_to_zone(&mut g, P, c, "hand", &Ctx::default(), None).unwrap();
    assert!(g.player(P).cmd_zone_of(c) && !g.player(P).gy.contains(&c));
}

// ---------------------------------------------------------------- searches: one question for a person and the AI

fn free(g: &mut Game, p: PlayerId, name: &str) {
    let c = hand(g, p, &[name])[0];
    let _ = cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
}

/// Opposition Agent (Q's) takes what a search by card code finds, for a person and the AI
#[test]
fn agent_takes_the_cards_of_card_code_searches_too() {
    for name in ["Farseek", "Rampant Growth", "Cultivate", "Scapeshift", "Realms Uncharted"] {
        for human in [false, true] {
            let mut g = game();
            perm(&mut g, Q, "Opposition Agent");
            g.player_mut(Q).hand.clear();
            g.player_mut(P).hand.clear();
            library(&mut g, P, &["Island", "Sol Ring", "Forest", "Plains", "Swamp"]);
            lands(&mut g, P, "Island", 1, false);
            if human {
                person(&mut g, P, &[]);
            }
            let k = g.player(P).lands.len();
            free(&mut g, P, name);
            assert!(!g.player(Q).hand.is_empty(), "{name}, human {human}: the Agent takes a card");
            assert!(g.player(P).hand.is_empty(), "{name}, human {human}: the Agent takes every card found");
            assert!(g.player(P).lands.len() <= k, "{name}, human {human}: no land comes in");
        }
    }
}

/// Archivist of Oghma hears the AI's searches once each, a ramp spell's included
#[test]
fn archivist_sees_each_search_of_the_ai_exactly_once() {
    let mut bad = vec![];
    for name in ["Rampant Growth", "Cultivate", "Farseek", "Demonic Tutor", "Whir of Invention", "Realms Uncharted"] {
        let mut g = game();
        perm(&mut g, Q, "Archivist of Oghma");
        library(&mut g, P, &["Island", "Sol Ring", "Forest", "Plains", "Swamp"]);
        lands(&mut g, P, "Island", 1, false);
        let n = g.player(Q).hand.len();
        free(&mut g, P, name);
        sim_core::engine::life::check_state(&mut g).unwrap();
        if g.player(Q).hand.len() != n + 1 {
            bad.push(format!("{name}: {} searches", g.player(Q).hand.len() - n));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// transmute's discard is a cost: its payoff (Bone Miser's card for a noncreature) resolves before the search. The card
/// to find is under the card the Miser draws
#[test]
fn transmuting_dizzy_spell_or_muddle_is_a_discard_and_opposition_agent_takes_the_find() {
    for (name, find) in [("Dizzy Spell", "Sol Ring"), ("Muddle the Mixture", "Demonic Tutor")] {
        for agent in [false, true] {
            let mut g = game();
            perm(&mut g, P, "Bone Miser");
            g.player_mut(P).hand.clear();
            g.player_mut(Q).hand.clear();
            if agent {
                perm(&mut g, Q, "Opposition Agent");
            }
            library(&mut g, P, &[find, "Forest"]);
            pool(&mut g, P, "UUU");
            person(&mut g, P, &[("which?", "transmute")]);
            let c = hand(&mut g, P, &[name])[0];
            let i = g.player(P).hand.iter().position(|&x| x == c).unwrap();
            assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":i})).unwrap(), None);
            sim_core::engine::life::check_state(&mut g).unwrap();
            assert!(g.player(P).gy.contains(&c), "{name}: discarded");
            // the Miser's draw, and the find (the Agent's, if it is out)
            assert_eq!(g.player(P).hand.len(), if agent { 1 } else { 2 }, "{name}, agent {agent}");
            assert_eq!(g.player(Q).hand.len(), usize::from(agent), "{name}, agent {agent}");
        }
    }
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

/// X creatures a person casts: Mikaeus enters with its X counters; Hydroid Krasis's cast trigger happens though Chalice
/// counters the spell
#[test]
fn a_persons_x_creatures_get_their_x() {
    let mut g = game();
    person(&mut g, P, &[("choose X", "X = 4")]);
    pool(&mut g, P, "WWWWWW");
    let c = hand(&mut g, P, &["Mikaeus, the Lunarch"])[0];
    let i = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":i})).unwrap(), None);
    let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).name == "Mikaeus, the Lunarch");
    assert_eq!(m.map(|m| g.perm(m).plus), Some(4));

    let mut g = game();
    chalice(&mut g, 6);
    person(&mut g, P, &[("choose X", "X = 4")]);
    pool(&mut g, P, "GUUUUU");
    let c = hand(&mut g, P, &["Hydroid Krasis"])[0];
    let (n, l) = (g.player(P).hand.len(), g.player(P).life);
    let i = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":i})).unwrap(), None);
    assert!(g.player(P).gy.contains(&c), "Chalice with six counters counters it");
    assert_eq!((g.player(P).hand.len(), g.player(P).life), (n - 1 + 2, l + 2));
}

/// a cEDH deck's transmute is a tutor worth answering: the AI's Tidebinder counters it (the card to find has Drift of
/// Phantasms' mana value, 3)
#[test]
fn an_ai_tidebinder_counters_a_cedh_decks_transmute() {
    let mut g = table(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"]);
    g.active = Some(P);
    library(&mut g, P, &["Rhystic Study", "Rhystic Study"]);
    lands(&mut g, P, "Island", 3, false);
    lands(&mut g, Q, "Island", 3, false);
    let t = hand(&mut g, Q, &["Tishana's Tidebinder"])[0];
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let o = f(&mut g, c, P, Some(false)).unwrap().remove(0);
    sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
    assert!(!g.player(Q).hand.contains(&t), "a tutor is worth the Tidebinder");
    assert!(!names_in(&g, &g.player(P).hand).contains(&"Rhystic Study".to_string()), "nothing was found");
}

fn names_in(g: &Game, cards: &[CardId]) -> Vec<String> {
    cards.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

/// Talon Gates of Madara's {4} from hand is a person's whenever they can pay it: on an opponent's turn, with the land
/// drop spent or unused, and against a creature of any size
#[test]
fn a_person_puts_talon_gates_in_at_instant_speed() {
    let mut g = game();
    g.active = Some(Q);
    let e = perm(&mut g, Q, "Llanowar Elves");
    person(&mut g, P, &[("which?", "put Talon Gates"), ("phases out", "Llanowar Elves")]);
    pool(&mut g, P, "CCCC");
    let c = hand(&mut g, P, &["Talon Gates of Madara"])[0];
    let i = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":i})).unwrap(), None);
    assert!(has(&g, P, "Talon Gates of Madara"));
    assert!(g.perm(e).phased, "the person's target");
}

/// Agatha's Soul Cauldron offers a person each borrowed mana ability that makes another colour, beside the creature's
/// own; the creature taps once
#[test]
fn the_cauldron_offers_a_person_each_borrowed_colour() {
    use sim_core::state::{DataKey, Val};
    let mut g = game();
    let cauldron = perm(&mut g, P, "Agatha's Soul Cauldron");
    let exiled: Vec<Val> = ["Birds of Paradise", "Priest of Titania", "Llanowar Elves"]
        .iter()
        .map(|n| {
            let c = card(&g, n);
            g.player_mut(P).exile.push(c);
            Val::List(vec![Val::Card(c), Val::Player(P)])
        })
        .collect();
    g.perm_mut(cauldron).data.set(DataKey::Exiled, Val::List(exiled));
    let m = perm(&mut g, P, "Elvish Mystic");
    g.perm_mut(m).plus = 1;
    g.perm_mut(m).sick = false;
    person(&mut g, P, &[]);
    let mine = |g: &Game| {
        let at = g.player(P).perms.iter().position(|&x| x == m);
        sim_core::human::mana::sources(g, P).into_iter().filter(|s| s.perm == at).collect::<Vec<_>>()
    };
    let offered = mine(&g);
    assert!(offered.iter().any(|s| s.colours.contains('W')), "Birds' colours: {:?}", colours(&offered));
    assert!(offered.len() >= 2, "beside its own {{G}}: {:?}", colours(&offered));
    let most = offered.iter().map(|s| s.amount).max().unwrap();
    assert_eq!(sim_core::human::mana::available(&g, P), most, "one tap");
    assert!(!sim_core::human::mana::can_tap_to_pay(&g, P, most, "W"), "not two of its abilities");
    let white = offered.iter().find(|s| s.colours.contains('W')).unwrap().id;
    assert_eq!(sim_core::human::mana::tap(&mut g, P, white as i64, Some('W')).unwrap(), None);
    assert!(g.perm(m).tapped && mine(&g).is_empty());
}

fn colours(s: &[sim_core::human::mana::SourceInfo]) -> Vec<(String, u32)> {
    s.iter().map(|x| (x.colours.clone(), x.amount)).collect()
}

/// Talon Gates never comes from a person's hand by itself: the AI's defence hooks leave a person's cards alone, and the
/// person activates it at their own priority in the declare blockers step, picking the creature
#[test]
fn a_person_is_asked_before_talon_gates_defends() {
    let mut g = game();
    g.active = Some(Q);
    let a = perm(&mut g, Q, "Llanowar Elves");
    person(&mut g, P, &[("phases out", "Llanowar Elves")]);
    pool(&mut g, P, "CCCC");
    let c = hand(&mut g, P, &["Talon Gates of Madara"])[0];
    let mut atk = vec![a];
    sim_core::cardcode::defend_hooks(&mut g, Q, &mut atk, P, &mut vec![]).unwrap();
    assert!(!has(&g, P, "Talon Gates of Madara"));
    assert_eq!(atk, [a]);
    assert_eq!(sim_core::impls::t6_lands::gates_person(&mut g, P, c).unwrap(), None);
    assert!(has(&g, P, "Talon Gates of Madara") && g.perm(a).phased);
}

/// a prepared copy is a spell with the back face's mana value: a Chalice at that number counters it, and its cast
/// triggers have happened by then
#[test]
fn chalice_counters_a_prepared_copy_by_its_mana_value() {
    let (card, label, mv) = ("Leech Collector // Bloodletting", "Bloodletting", 1);
    for n in [mv, mv + 1] {
        let mut g = game();
        g.active = Some(P);
        chalice(&mut g, n);
        let src = perm(&mut g, P, card);
        g.perm_mut(src).data.set(sim_core::state::DataKey::Prepared, sim_core::state::Val::Bool(true));
        lands(&mut g, P, "Swamp", 1, false);
        let life = g.player(Q).life;
        let casts = g.player(P).spells_this_turn;
        let options = g.registry.get(g.perm(src).card()).unwrap().options.unwrap();
        let opts = options(&mut g, src, P, Some(false)).unwrap();
        let o = opts.into_iter().find(|o| o.label.contains(label)).expect("the copy is offered");
        sim_core::ai::act::perform(&mut g, P, &o.act.unwrap()).unwrap();
        assert_eq!(g.player(P).spells_this_turn, casts + 1);
        assert_eq!(g.player(Q).life, if n == mv { life } else { life - 2 }, "{card}, Chalice at {n}");
    }
}

/// X is 0 for a spell cast without paying, whatever an earlier X spell was cast with (cascade)
#[test]
fn a_cascaded_ballista_has_x_zero() {
    let mut g = game();
    g.active = Some(P);
    library(&mut g, P, &["Walking Ballista"]);
    assert!(sim_core::impls::legends::cascade(&mut g, P, 4, "test").unwrap(), "it is cast");
    assert!(g.player(P).perms.iter().all(|&m| g.perm(m).plus == 0));
}
