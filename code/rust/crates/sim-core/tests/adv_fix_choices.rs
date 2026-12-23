//! Independent adversarial tests for the cEDH card-choice fixes (branch fix-choices-2026-12-22).
//! Oracle text: code/data/scryfall_cache.json. A test marked `adv: ..., open` fails for a real defect.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, mana, turn, values, zones};
use sim_core::human::{alt, human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const CAULDRON: &str = "Agatha's Soul Cauldron";
const RITES: &str = "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun";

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

fn labels(g: &mut Game, p: PlayerId, m: PermId) -> Vec<String> {
    human::abilities_of(g, p, m).unwrap().into_iter().map(|a| a.0).collect()
}

fn spell_item(g: &mut Game, id: u32, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.stack.push(StackItem {
        id,
        controller: p,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: false,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    c
}

fn hit(g: &mut Game, src: PermId, attacker: PermId, damaged: PlayerId) {
    let hook = g.registry.get(g.perm(src).card()).unwrap().combat_damage.unwrap();
    let p = g.perm(attacker).owner;
    hook(g, src, p, attacker, damaged, 2).unwrap();
}

// ================================================================== payments
#[test]
fn pay_x_and_base_cost_are_recorded_once() {
    let mut g = game();
    person(&mut g, P, &[("choose X", "X = 2")]);
    pool(&mut g, P, "UUUUU");
    let c = hand(&mut g, P, &["Walking Ballista"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert_eq!(g.entering_spent, 4, "{{X}}{{X}} with X = 2");
    assert_eq!(g.mana_spent, 0, "nothing is left for the next spell");
}

#[test]
fn pay_kicker_is_added_to_the_spells_mana() {
    let mut g = game();
    lands(&mut g, Q, "Forest", 1, false);
    pool(&mut g, P, "GCCCCC");
    person(&mut g, P, &[("kicker", "kick it")]);
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert_eq!(g.entering_spent, 6);
}

#[test]
fn pay_commander_tax_is_recorded() {
    let mut g = game();
    set_commander(&mut g, P, "Eternal Witness");
    g.player_mut(P).tax = 2;
    pool(&mut g, P, "GGGGG");
    person(&mut g, P, &[]);
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap(), None);
    assert_eq!(g.entering_spent, 5);
}

#[test]
fn void_mirror_reads_the_colour_of_generic_mana_a_person_spends() {
    for (mana, resolves) in [("UU", true), ("CC", false)] {
        let mut g = game();
        perm(&mut g, Q, "Void Mirror");
        person(&mut g, P, &[]);
        pool(&mut g, P, mana);
        let c = hand(&mut g, P, &["Grinding Station"])[0];
        assert_eq!(play(&mut g, P, c), None);
        assert_eq!(has(&g, P, "Grinding Station"), resolves, "paid with {mana}");
    }
}

#[test]
fn void_mirror_reads_the_colour_of_x_mana() {
    for (mana, resolves) in [("UU", true), ("CC", false)] {
        let mut g = game();
        perm(&mut g, Q, "Void Mirror");
        person(&mut g, P, &[("choose X", "X = 1")]);
        pool(&mut g, P, mana);
        let c = hand(&mut g, P, &["Walking Ballista"])[0];
        assert_eq!(play(&mut g, P, c), None);
        assert_eq!(has(&g, P, "Walking Ballista"), resolves, "X paid with {mana}");
    }
}

#[test]
fn void_mirror_reads_the_colour_of_multikicker_mana() {
    let mut g = game();
    perm(&mut g, Q, "Void Mirror");
    person(&mut g, P, &[("how many times", "once")]);
    pool(&mut g, P, "UU");
    let c = hand(&mut g, P, &["Everflowing Chalice"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(has(&g, P, "Everflowing Chalice"), "blue mana was spent on the kicker");
}

#[test]
fn a_zero_cost_spell_after_a_paid_one_is_still_free() {
    for hoser in ["Vexing Bauble", "Lavinia, Azorius Renegade", "Boromir, Warden of the Tower"] {
        let mut g = game();
        perm(&mut g, Q, hoser);
        lands(&mut g, P, "Forest", 3, true);
        person(&mut g, P, &[]);
        pool(&mut g, P, "G");
        let cs = hand(&mut g, P, &["Llanowar Elves", "Ornithopter"]);
        assert_eq!(play(&mut g, P, cs[0]), None);
        assert!(has(&g, P, "Llanowar Elves"), "{hoser}: paid");
        assert_eq!(play(&mut g, P, cs[1]), None);
        assert!(!has(&g, P, "Ornithopter"), "{hoser}: no mana was spent");
    }
}

#[test]
fn ability_mana_is_not_the_next_zero_cost_spells() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    person(&mut g, P, &[]);
    pool(&mut g, P, "UU");
    assert!(mana::pay(&mut g, P, 2, "", false).unwrap());
    let c = hand(&mut g, P, &["Ornithopter"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!has(&g, P, "Ornithopter"));
}

#[test]
#[ignore = "adv: evoking Endurance reuses the mana record of an earlier payment, open"]
fn ability_mana_is_not_an_evoked_endurances() {
    let mut g = game();
    perm(&mut g, Q, "Boromir, Warden of the Tower");
    yard(&mut g, Q, "Forest");
    let q = g.player(Q).name;
    person(&mut g, P, &[("exile which green card", "Llanowar"), ("Endurance: whose", q), ("which?", "evoke")]);
    pool(&mut g, P, "UU");
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    assert!(mana::pay(&mut g, P, 2, "", false).unwrap(), "an activated ability was paid for earlier");
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(g.player(P).gy.contains(&cs[0]));
    assert_eq!(g.player(Q).gy.len(), 1, "no mana was spent on it: Boromir counters it, its trigger never happens");
}

#[test]
fn evoke_with_nothing_paid_before_is_countered_by_boromir() {
    let mut g = game();
    perm(&mut g, Q, "Boromir, Warden of the Tower");
    yard(&mut g, Q, "Forest");
    let h = person(&mut g, P, &[("which?", "evoke")]);
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(g.player(P).gy.contains(&cs[0]) && g.player(P).exile.contains(&cs[1]));
    assert!(!saw(&h, "Endurance: whose"), "{:?}", questions(&h));
}

#[test]
#[ignore = "adv: mana paid for an alternative cost is wiped by the target-cost payment, open"]
fn alternative_cost_mana_is_recorded() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("choose a target", "Kinnan"), ("how do you pay", "instead")]);
    pool(&mut g, P, "BB");
    let c = hand(&mut g, P, &["Baleful Mastery"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert_eq!(g.player(P).pool.total(), 0, "{{1}}{{B}} was paid");
    assert!(!g.perm(k).on_bf, "two mana were spent: Vexing Bauble does not counter it");
}

#[test]
fn life_and_pitch_costs_record_no_mana() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    lands(&mut g, P, "Swamp", 1, true);
    person(&mut g, P, &[("choose a target", "Kinnan")]);
    let c = hand(&mut g, P, &["Snuff Out"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(g.perm(k).on_bf && g.player(P).gy.contains(&c), "Snuff Out for 4 life is countered");
    let cs = hand(&mut g, P, &["Snapback", "Brainstorm"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(g.perm(k).on_bf && g.player(P).exile.contains(&cs[1]), "Snapback for a blue card is countered");
}

#[test]
fn flashback_mana_is_recorded() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    person(&mut g, P, &[]);
    pool(&mut g, P, "RRR");
    yard(&mut g, P, "Faithless Looting");
    let n = g.player(P).library.len();
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"gy", "card":0})).unwrap(), None);
    assert_eq!(g.player(P).library.len(), n - 2, "it resolved");
}

#[test]
#[ignore = "adv: hand-written casts never meet the cast-counter permanents, open"]
fn a_wholly_convoked_spell_spends_no_mana() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    for _ in 0..6 {
        let t = token(&mut g, P, 1);
        g.perm_mut(t).colors = sim_core::cards::Colors::from_letters("W");
    }
    let n = g.player(P).perms.len();
    person(&mut g, P, &[]);
    let c = hand(&mut g, P, &["Triplicate Spirits"])[0];
    let why = play(&mut g, P, c);
    assert_eq!(why, None);
    assert!(g.player(P).perms.iter().filter(|&&m| g.perm(m).tapped).count() == 6, "convoked");
    assert_eq!(g.player(P).perms.len(), n, "no mana was spent to cast it: countered");
}

#[test]
fn cancelling_a_cast_keeps_mana_card_and_record() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    perm(&mut g, Q, "Llanowar Elves");
    person(&mut g, P, &[("choose a target", "")]);
    pool(&mut g, P, "W");
    let cs = hand(&mut g, P, &["Swords to Plowshares", "Ornithopter"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(g.player(P).hand.contains(&cs[0]));
    assert_eq!(g.player(P).pool.total(), 1);
    assert_eq!(play(&mut g, P, cs[1]), None);
    assert!(!has(&g, P, "Ornithopter"));
}

#[test]
#[ignore = "adv: a reanimation spell's mana record is left for an evoked Endurance, open"]
fn a_reanimation_spell_takes_its_mana_record() {
    let mut g = game();
    perm(&mut g, Q, "Boromir, Warden of the Tower");
    yard(&mut g, P, "Eternal Witness");
    yard(&mut g, Q, "Forest");
    let cs = hand(&mut g, P, &["Reanimate", "Endurance", "Llanowar Elves"]);
    pool(&mut g, P, "B");
    let h = person(&mut g, P, &[("which?", "evoke"), ("exile which green", "Llanowar")]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(has(&g, P, "Eternal Witness"));
    assert_eq!(play(&mut g, P, cs[1]), None);
    assert!(
        !saw(&h, "Endurance: whose"),
        "Reanimate's {{B}} is not Endurance's: Boromir counters it: {:?}",
        questions(&h)
    );
}

#[test]
#[ignore = "adv: the AI's Mycospawn kicker mana is recorded for the next spell, open"]
fn ai_kicker_mana_is_not_the_next_spells() {
    let mut g = game();
    perm(&mut g, P, "Boromir, Warden of the Tower");
    lands(&mut g, P, "Gaea's Cradle", 1, false);
    lands(&mut g, Q, "Ancient Tomb", 1, false);
    free(&mut g, Q, "Forest"); // (nothing: a land is not cast; keeps the seat's hand empty)
    let c = hand(&mut g, Q, &["Sowing Mycospawn"])[0];
    // paid with other mana, so Boromir leaves it alone
    g.mana_spent = 4;
    cast::cast_card(&mut g, Q, c, "hand", Ctx::default()).unwrap();
    assert!(has(&g, Q, "Sowing Mycospawn") && !has(&g, P, "Gaea's Cradle"), "kicked");
    let bird = free(&mut g, Q, "Ornithopter");
    assert!(g.player(Q).gy.contains(&bird), "nothing was spent on Ornithopter: countered");
}

#[test]
fn free_cast_from_beseech_is_countered_by_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    perm(&mut g, P, "Sol Ring");
    let cs = library(&mut g, P, &["Llanowar Elves"]);
    pool(&mut g, P, "BBBB");
    person(&mut g, P, &[("bargain", "Sol Ring"), ("without paying", "yes")]);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(g.player(P).gy.contains(&cs[0]) && !has(&g, P, "Llanowar Elves"));
}

#[test]
#[ignore = "adv: reanimation spells never meet the cast-counter permanents, open"]
fn free_reanimation_from_beseech_is_countered_by_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    perm(&mut g, P, "Sol Ring");
    yard(&mut g, P, "Eternal Witness");
    library(&mut g, P, &["Reanimate"]);
    pool(&mut g, P, "BBBB");
    person(&mut g, P, &[("bargain", "Sol Ring"), ("without paying", "yes")]);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!has(&g, P, "Eternal Witness"), "no mana was spent on Reanimate");
}

#[test]
#[ignore = "adv: counterspells never meet the cast-counter permanents (person), open"]
fn a_pitched_force_of_will_is_countered_by_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let cs = hand(&mut g, P, &["Force of Will", "Brainstorm"]);
    let mut first = true;
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            if std::mem::take(&mut first) {
                return Answer::Action(serde_json::json!({"do":"cast", "card":0}));
            }
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h.clone());
    let elf = hand(&mut g, Q, &["Llanowar Elves"])[0];
    lands(&mut g, Q, "Forest", 1, false);
    assert!(mana::pay_spell(&mut g, Q, elf, 0, "G", false).unwrap());
    cast::cast_card(&mut g, Q, elf, "hand", Ctx::default()).unwrap();
    assert!(g.player(P).exile.contains(&cs[1]), "setup: Force of Will was cast for its pitch cost: {:?}", h.asked());
    assert!(has(&g, Q, "Llanowar Elves"), "no mana was spent on Force of Will: countered, the Elves resolve");
}

#[test]
#[ignore = "adv: a madness cast during the additional cost takes the mana record, open"]
fn a_madness_cast_inside_a_cost_does_not_eat_the_record() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("choose a target", "Kinnan"), ("extra cost", "discard"), ("discard a card", "Kitchen Imp")]);
    pool(&mut g, P, "BBBB");
    let cs = hand(&mut g, P, &["Bitter Triumph", "Kitchen Imp"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(!g.perm(k).on_bf, "two mana were spent on Bitter Triumph");
}

// ================================================================== Derevi
#[test]
fn derevi_two_creatures_connecting_are_two_choices() {
    let mut g = game();
    let d = perm(&mut g, P, "Derevi, Empyrial Tactician");
    let a = token(&mut g, P, 2);
    let ls = lands(&mut g, P, "Forest", 1, true);
    let ring = perm(&mut g, Q, "Sol Ring");
    person(
        &mut g,
        P,
        &[
            ("Derevi", "Forest"),
            ("tap or untap", "untap it"),
            ("Derevi: tap or untap which", "Sol Ring"),
            ("tap or", "tap it"),
        ],
    );
    hit(&mut g, d, d, Q);
    hit(&mut g, d, a, Q);
    assert!(!g.perm(ls[0]).tapped && g.perm(ring).tapped);
}

#[test]
fn derevi_ignores_opposing_creatures_damage() {
    let mut g = game();
    let d = perm(&mut g, P, "Derevi, Empyrial Tactician");
    let a = token(&mut g, Q, 2);
    let h = person(&mut g, P, &[]);
    hit(&mut g, d, a, P);
    assert!(questions(&h).is_empty());
}

#[test]
fn derevi_person_can_untap_an_opposing_permanent_and_tap_their_own() {
    let mut g = game();
    let ring = perm(&mut g, Q, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    person(&mut g, P, &[("Derevi", "Sol Ring"), ("tap or untap", "untap it")]);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(!g.perm(ring).tapped);
    let mut g = game();
    let mine = lands(&mut g, P, "Forest", 1, false)[0];
    person(&mut g, P, &[("Derevi", "Forest"), ("tap or untap", "tap it")]);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(g.perm(mine).tapped);
}

#[test]
fn derevi_ward_not_paid_leaves_the_permanent() {
    let mut g = game();
    let t = perm(&mut g, Q, "Roaming Throne");
    person(&mut g, P, &[("Derevi", "Roaming Throne"), ("tap or untap", "tap it")]);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(!g.perm(t).tapped, "ward {{2}} was not paid");
}

#[test]
fn derevi_ai_with_nothing_worth_it_does_nothing() {
    let mut g = game();
    let l = lands(&mut g, P, "Forest", 1, false)[0];
    let r = perm(&mut g, Q, "Llanowar Elves");
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(!g.perm(l).tapped && !g.perm(r).tapped);
}

#[test]
#[ignore = "adv: Derevi's command-zone ability is missing, open"]
fn derevi_enters_from_the_command_zone_for_its_ability_cost() {
    let mut g = game();
    set_commander(&mut g, P, "Derevi, Empyrial Tactician");
    g.player_mut(P).tax = 4;
    pool(&mut g, P, "CGWU");
    g.active = Some(Q); // an activated ability: at instant speed, no tax
    person(&mut g, P, &[]);
    let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"cmd"})).unwrap();
    assert!(has(&g, P, "Derevi, Empyrial Tactician"), "{{1}}{{G}}{{W}}{{U}}: {why:?}");
}

// ================================================================== Endurance
#[test]
fn endurance_offers_every_player_even_with_an_empty_graveyard() {
    let mut g = game();
    let h = person(&mut g, P, &[]);
    let (a, b) = (g.player(P).name, g.player(Q).name);
    perm(&mut g, P, "Endurance");
    assert!(saw(&h, a) && saw(&h, b), "{:?}", questions(&h));
}

#[test]
fn endurance_own_graveyard_goes_under_the_library() {
    let mut g = game();
    let a = library(&mut g, P, &["Island"])[0];
    yard(&mut g, P, "Forest");
    yard(&mut g, P, "Brainstorm");
    let me = g.player(P).name;
    person(&mut g, P, &[("Endurance", me)]);
    perm(&mut g, P, "Endurance");
    assert!(g.player(P).gy.is_empty());
    assert_eq!((g.player(P).library.len(), *g.player(P).library.last().unwrap()), (3, a), "the top card stays on top");
}

#[test]
fn endurance_evoke_needs_another_green_card() {
    let mut g = game();
    person(&mut g, P, &[]);
    let cs = hand(&mut g, P, &["Endurance", "Brainstorm", "Forest"]);
    assert!(alt::hand_alts(&mut g, P, cs[0]).unwrap().iter().all(|a| !a.0.contains("evoke")));
}

#[test]
fn endurance_evoke_cancelled_at_the_pitch_moves_nothing() {
    let mut g = game();
    person(&mut g, P, &[("which?", "evoke"), ("exile which green", "")]);
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    play(&mut g, P, cs[0]);
    assert_eq!(g.player(P).hand.len(), 2);
    assert!(g.player(P).exile.is_empty() && !has(&g, P, "Endurance"));
}

#[test]
#[ignore = "adv: a countered evoke sacrifices another Endurance, open"]
fn endurance_evoke_countered_does_not_sacrifice_another_endurance() {
    let mut g = game();
    let c = card(&g, "Endurance");
    let copy = zones::enter_token_copy(&mut g, P, c).unwrap().unwrap();
    perm(&mut g, Q, "Boromir, Warden of the Tower");
    person(&mut g, P, &[("which?", "evoke")]);
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(g.player(P).gy.contains(&cs[0]), "countered");
    assert!(g.perm(copy).on_bf, "the copy already on the battlefield was not evoked");
}

#[test]
#[ignore = "adv: evoke sacrifices an older Endurance, open"]
fn endurance_evoke_sacrifices_the_evoked_one_not_an_older_copy() {
    let mut g = game();
    let c = card(&g, "Endurance");
    let copy = zones::enter_token_copy(&mut g, P, c).unwrap().unwrap();
    person(&mut g, P, &[("which?", "evoke")]);
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(g.perm(copy).on_bf && g.player(P).gy.contains(&cs[0]));
}

#[test]
#[ignore = "adv: evoke skips cost increases, open"]
fn endurance_evoke_pays_cost_increases() {
    let mut g = game();
    perm(&mut g, Q, "Sphere of Resistance");
    person(&mut g, P, &[("which?", "evoke")]);
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    let alts = alt::hand_alts(&mut g, P, cs[0]).unwrap();
    if let Some((_, o)) = alts.iter().find(|a| a.0.contains("evoke")) {
        alt::run(&mut g, P, cs[0], o).unwrap();
    }
    assert!(g.player(P).hand.contains(&cs[0]), "an alternative cost still pays Sphere's {{1}} (CR 118.9d): no mana");
}

#[test]
#[ignore = "adv: the AI evokes Endurance into Vexing Bauble, open"]
fn endurance_ai_does_not_evoke_into_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    for _ in 0..6 {
        yard(&mut g, Q, "Forest");
    }
    let cs = hand(&mut g, P, &["Endurance", "Llanowar Elves"]);
    let f = g.registry.get(cs[0]).unwrap().hand_options.unwrap();
    for o in f(&mut g, cs[0], P, Some(false)).unwrap() {
        sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
    }
    assert_eq!(g.player(P).hand.len(), 2, "two cards for nothing");
}

// ================================================================== transmute
#[test]
#[ignore = "adv: the page never offers Dizzy Spell's transmute, open"]
fn dizzy_spell_transmute_is_reachable_from_the_page() {
    let mut g = game();
    let cs = library(&mut g, P, &["Sol Ring", "Forest", "Rhystic Study"]);
    perm(&mut g, Q, "Llanowar Elves");
    let c = hand(&mut g, P, &["Dizzy Spell"])[0];
    pool(&mut g, P, "UUU");
    let h = person(&mut g, P, &[("which?", "transmute")]);
    play(&mut g, P, c);
    assert!(g.player(P).hand.contains(&cs[0]), "asked: {:?}", questions(&h));
}

#[test]
fn drift_transmute_from_the_page_finds_only_mana_value_three() {
    let mut g = game();
    let cs = library(&mut g, P, &["Sol Ring", "Forest", "Rhystic Study", "Hullbreaker Horror"]);
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    pool(&mut g, P, "UUU");
    let h = person(&mut g, P, &[("which?", "transmute")]);
    assert_eq!(play(&mut g, P, c), None);
    assert!(g.player(P).hand.contains(&cs[2]) && g.player(P).gy.contains(&c));
    assert!(!saw(&h, "Sol Ring") && !saw(&h, "Hullbreaker"));
}

#[test]
fn drift_transmute_with_no_match_still_discards_it() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Forest"]);
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    pool(&mut g, P, "UUU");
    let h = person(&mut g, P, &[("which?", "transmute")]);
    assert_eq!(play(&mut g, P, c), None);
    assert!(g.player(P).gy.contains(&c) && g.player(P).hand.is_empty() && g.player(P).pool.total() == 0);
    assert!(!saw(&h, "Search your"), "nothing to choose");
}

#[test]
#[ignore = "adv: Dizzy Spell cannot be transmuted without a match, open"]
fn dizzy_transmute_is_offered_without_a_match() {
    let mut g = game();
    library(&mut g, P, &["Forest"]);
    let c = hand(&mut g, P, &["Dizzy Spell"])[0];
    pool(&mut g, P, "UUU");
    person(&mut g, P, &[]);
    assert!(alt::hand_alts(&mut g, P, c).unwrap().iter().any(|a| a.0.contains("transmute")));
}

#[test]
#[ignore = "adv: transmute does not use the stack, open"]
fn transmute_can_be_answered() {
    let mut g = game();
    library(&mut g, P, &["Rhystic Study"]);
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    lands(&mut g, P, "Island", 3, false);
    lands(&mut g, Q, "Island", 3, false);
    hand(&mut g, Q, &["Tishana's Tidebinder"]);
    let h = person(&mut g, Q, &[]);
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let o = f(&mut g, c, P, Some(false)).unwrap().remove(0);
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert!(h.asked().iter().any(|r| r.kind == "priority"), "an activated ability uses the stack");
}

// ================================================================== searches of a person
fn wan_sees(setup: impl Fn(&mut Game)) {
    let mut g = game();
    let w = perm(&mut g, Q, "Wan Shi Tong, Librarian");
    let n = g.player(Q).hand.len();
    setup(&mut g);
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!((g.perm(w).plus, g.player(Q).hand.len()), (1, n + 1), "an opponent searched their library");
}

#[test]
#[ignore = "adv: a person's Crop Rotation is no search, open"]
fn wan_shi_tong_sees_a_persons_crop_rotation() {
    wan_sees(|g| {
        lands(g, P, "Forest", 1, false);
        person(g, P, &[]);
        free(g, P, "Crop Rotation");
    });
}

#[test]
#[ignore = "adv: a person's Mycospawn is no search, open"]
fn wan_shi_tong_sees_a_persons_mycospawn() {
    wan_sees(|g| {
        person(g, P, &[]);
        free(g, P, "Sowing Mycospawn");
    });
}

#[test]
#[ignore = "adv: a person's transmute is no search, open"]
fn wan_shi_tong_sees_a_persons_transmute() {
    wan_sees(|g| {
        library(g, P, &["Rhystic Study", "Forest"]);
        pool(g, P, "UUU");
        let c = hand(g, P, &["Drift of Phantasms"])[0];
        person(g, P, &[("which?", "transmute")]);
        assert_eq!(play(g, P, c), None);
    });
}

#[test]
fn wan_shi_tong_sees_the_ais_searches() {
    wan_sees(|g| {
        lands(g, P, "Forest", 1, false);
        free(g, P, "Crop Rotation");
    });
}

#[test]
#[ignore = "adv: Opposition Agent is ignored for a person's searches, open"]
fn opposition_agent_takes_what_a_person_finds() {
    let mut bad = vec![];
    for name in ["Crop Rotation", "Sowing Mycospawn", "Beseech the Mirror"] {
        let mut g = game();
        perm(&mut g, Q, "Opposition Agent");
        lands(&mut g, P, "Forest", 1, false);
        let found = library(&mut g, P, &["Gaea's Cradle"])[0];
        person(&mut g, P, &[]);
        free(&mut g, P, name);
        if has(&g, P, "Gaea's Cradle") || g.player(P).hand.contains(&found) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "the Agent's controller exiles and may play the card: {bad:?}");
}

// ================================================================== Sowing Mycospawn
#[test]
fn mycospawn_without_colourless_mana_is_not_offered_the_kicker() {
    let mut g = game();
    let l = lands(&mut g, Q, "Forest", 1, false)[0];
    pool(&mut g, P, "GGGGGG");
    let h = person(&mut g, P, &[]);
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!saw(&h, "kicker") && g.perm(l).on_bf);
    assert_eq!(g.player(P).pool.total(), 2);
}

#[test]
fn mycospawn_kicked_may_exile_the_casters_own_land() {
    let mut g = game();
    let mine = lands(&mut g, P, "Forest", 1, false)[0];
    lands(&mut g, Q, "Island", 1, false);
    library(&mut g, P, &["Swamp"]);
    pool(&mut g, P, "GCCCCC");
    person(&mut g, P, &[("kicker", "kick it"), ("exile which land", "Forest")]);
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!g.perm(mine).on_bf);
    assert!(g.player(P).exile.contains(&card(&g, "Forest")));
}

#[test]
fn mycospawn_fetched_shock_land_asks_for_life() {
    let mut g = game();
    library(&mut g, P, &["Breeding Pool"]);
    let life = g.player(P).life;
    person(&mut g, P, &[("pay 2 life", "no")]);
    free(&mut g, P, "Sowing Mycospawn");
    let l = *g.player(P).lands.last().unwrap();
    assert!(g.perm(l).tapped && g.player(P).life == life);
    let mut g = game();
    library(&mut g, P, &["Breeding Pool"]);
    person(&mut g, P, &[("pay 2 life", "yes")]);
    free(&mut g, P, "Sowing Mycospawn");
    let l = *g.player(P).lands.last().unwrap();
    assert!(!g.perm(l).tapped && g.player(P).life == life - 2);
}

#[test]
fn mycospawn_cast_free_cannot_be_kicked_without_mana_and_exiles_nothing() {
    let mut g = game();
    let l = lands(&mut g, Q, "Gaea's Cradle", 1, false)[0];
    free(&mut g, P, "Sowing Mycospawn");
    assert!(g.perm(l).on_bf);
}

#[test]
fn mycospawn_countered_still_fetches_and_exiles() {
    let mut g = game();
    let l = lands(&mut g, Q, "Island", 1, false)[0];
    perm(&mut g, Q, "Vexing Bauble");
    library(&mut g, P, &["Swamp"]);
    pool(&mut g, P, "CC");
    person(&mut g, P, &[("exile which land", "Island")]);
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    // a cast that spent nothing on it, marked kicked
    cast::cast_card(&mut g, P, c, "hand", Ctx { kicks: 1, ..Ctx::default() }).unwrap();
    assert!(g.player(P).gy.contains(&c), "countered");
    assert!(has(&g, P, "Swamp") && !g.perm(l).on_bf);
}

// ================================================================== Silas Renn
#[test]
#[ignore = "adv: cancelling a Silas cast uses up the permission, open"]
fn silas_cancelled_cast_keeps_the_permission() {
    let mut g = game();
    let s = perm(&mut g, P, "Silas Renn, Seeker Adept");
    let pod = yard(&mut g, P, "Birthing Pod");
    pool(&mut g, P, "GGGG");
    person(&mut g, P, &[("Silas Renn", "Birthing Pod"), ("mana or life", "")]);
    hit(&mut g, s, s, Q);
    use_perm(&mut g, P, s);
    assert!(g.player(P).gy.contains(&pod) && g.player(P).pool.total() == 4, "setup: the cast was cancelled");
    assert!(labels(&mut g, P, s).iter().any(|l| l.contains("Birthing Pod")), "it may still be cast this turn");
}

#[test]
fn silas_card_is_cast_once_and_only_this_turn() {
    let mut g = game();
    let s = perm(&mut g, P, "Silas Renn, Seeker Adept");
    let petal = yard(&mut g, P, "Lotus Petal");
    person(&mut g, P, &[]);
    hit(&mut g, s, s, Q);
    assert_eq!(use_perm(&mut g, P, s), None);
    assert!(has(&g, P, "Lotus Petal") && !g.player(P).gy.contains(&petal));
    g.player_mut(P).gy.push(petal);
    assert!(labels(&mut g, P, s).is_empty(), "a new object");
    hit(&mut g, s, s, Q);
    assert!(!labels(&mut g, P, s).is_empty());
    g.round += 1;
    g.turn_round += 1;
    g.player_mut(P).turns += 1;
    assert!(labels(&mut g, P, s).is_empty(), "this turn only");
}

#[test]
fn silas_with_no_artifact_card_asks_nothing() {
    let mut g = game();
    let s = perm(&mut g, P, "Silas Renn, Seeker Adept");
    yard(&mut g, P, "Forest");
    let h = person(&mut g, P, &[]);
    hit(&mut g, s, s, Q);
    assert!(questions(&h).is_empty(), "{:?}", questions(&h));
}

// ================================================================== Ertai
#[test]
fn ertai_person_counters_a_spell_and_its_controller_draws() {
    let mut g = game();
    spell_item(&mut g, 9000, Q, "Demonic Tutor");
    let n = g.player(Q).hand.len();
    person(&mut g, P, &[("mode", "Counter"), ("Ertai", "Demonic Tutor")]);
    perm(&mut g, P, "Ertai Resurrected");
    assert!(g.stack.iter().any(|i| i.id == 9000 && i.countered));
    assert_eq!(g.player(Q).hand.len(), n + 1);
}

#[test]
fn ertai_uncounterable_spell_stays_and_its_controller_draws() {
    let mut g = game();
    spell_item(&mut g, 9000, Q, "Hullbreaker Horror");
    let n = g.player(Q).hand.len();
    person(&mut g, P, &[("mode", "Counter"), ("Ertai", "Hullbreaker")]);
    perm(&mut g, P, "Ertai Resurrected");
    assert!(g.stack.iter().any(|i| i.id == 9000 && !i.countered));
    assert_eq!(g.player(Q).hand.len(), n + 1);
}

#[test]
fn ertai_alone_asks_nothing_and_never_targets_himself() {
    let mut g = game();
    let h = person(&mut g, P, &[]);
    let e = perm(&mut g, P, "Ertai Resurrected");
    assert!(g.perm(e).on_bf);
    assert!(questions(&h).is_empty(), "{:?}", questions(&h));
}

#[test]
fn ertai_own_creature_is_a_legal_target_and_you_draw() {
    let mut g = game();
    let t = perm(&mut g, P, "Llanowar Elves");
    let n = g.player(P).hand.len();
    person(&mut g, P, &[("mode", "Destroy")]);
    perm(&mut g, P, "Ertai Resurrected");
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.player(P).hand.len(), n + 1);
}

#[test]
#[ignore = "adv: a person cannot cast Ertai for its destroy mode, open"]
fn ertai_can_be_cast_with_no_spell_to_counter() {
    let mut g = game();
    perm(&mut g, Q, "Llanowar Elves");
    pool(&mut g, P, "UUBB");
    person(&mut g, P, &[("mode", "Destroy")]);
    let c = hand(&mut g, P, &["Ertai Resurrected"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(has(&g, P, "Ertai Resurrected"));
}

#[test]
fn ertai_ai_keeps_its_own_creatures() {
    let mut g = game();
    let t = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    perm(&mut g, P, "Ertai Resurrected");
    assert!(g.perm(t).on_bf);
}

// ================================================================== Chrome Mox
#[test]
fn chrome_mox_offers_only_nonartifact_nonland_cards() {
    let mut g = game();
    hand(&mut g, P, &["Forest", "Sol Ring", "Silas Renn, Seeker Adept", "Brainstorm"]);
    let h = person(&mut g, P, &[("Chrome Mox", "Brainstorm")]);
    free(&mut g, P, "Chrome Mox");
    assert!(!saw(&h, "Forest") && !saw(&h, "Sol Ring") && !saw(&h, "Silas"));
}

#[test]
fn chrome_mox_with_nothing_to_imprint_asks_nothing() {
    let mut g = game();
    hand(&mut g, P, &["Forest", "Sol Ring"]);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Chrome Mox");
    assert!(questions(&h).is_empty() && has(&g, P, "Chrome Mox"));
}

#[test]
fn chrome_mox_multicolour_card_gives_each_of_its_colours() {
    let mut g = game();
    hand(&mut g, P, &["Kinnan, Bonder Prodigy"]);
    person(&mut g, P, &[]);
    free(&mut g, P, "Chrome Mox");
    let s = sim_core::human::mana::sources(&g, P);
    let s = s.iter().find(|s| s.name.contains("Chrome Mox")).expect("a mana source");
    let mut cs: Vec<char> = s.colours.chars().collect();
    cs.sort_unstable();
    assert_eq!(cs, vec!['G', 'U']);
}

#[test]
#[ignore = "adv: Chrome Mox does not offer a colourless nonartifact card, open"]
fn chrome_mox_person_may_imprint_a_colourless_nonartifact_card() {
    let mut g = game();
    hand(&mut g, P, &["Thought-Knot Seer", "Brainstorm"]);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Chrome Mox");
    assert!(saw(&h, "Thought-Knot Seer"), "any nonartifact, nonland card: {:?}", questions(&h));
}

// ================================================================== Loki's Scepter
#[test]
fn loki_creature_goes_back_at_end_of_turn() {
    let mut g = game();
    let t = perm(&mut g, Q, "Llanowar Elves");
    person(&mut g, P, &[]);
    perm(&mut g, P, "Loki's Scepter");
    assert_eq!(g.perm(t).owner, P);
    turn::end_step(&mut g, P).unwrap();
    assert_eq!(g.perm(t).owner, Q);
}

#[test]
fn loki_unpaid_ward_stops_the_theft() {
    let mut g = game();
    let t = perm(&mut g, Q, "Roaming Throne");
    person(&mut g, P, &[]);
    perm(&mut g, P, "Loki's Scepter");
    assert_eq!(g.perm(t).owner, Q);
}

#[test]
fn loki_with_no_creature_asks_nothing() {
    let mut g = game();
    perm(&mut g, Q, "Sol Ring");
    let h = person(&mut g, P, &[]);
    perm(&mut g, P, "Loki's Scepter");
    assert!(questions(&h).is_empty());
}

// ================================================================== Growing Rites
#[test]
fn rites_without_a_creature_only_orders_the_bottom() {
    let mut g = game();
    let cs = library(&mut g, P, &["Swamp", "Island", "Forest", "Brainstorm", "Sol Ring"]);
    let h = person(&mut g, P, &[]);
    perm(&mut g, P, RITES);
    assert!(!saw(&h, "take a creature"));
    assert_eq!(g.player(P).library.len(), 5);
    assert_eq!(*g.player(P).library.last().unwrap(), cs[0]);
}

#[test]
fn rites_empty_library_asks_nothing() {
    let mut g = game();
    library(&mut g, P, &[]);
    let h = person(&mut g, P, &[]);
    perm(&mut g, P, RITES);
    assert!(questions(&h).is_empty());
}

// ================================================================== Touch the Spirit Realm
#[test]
fn touch_exiled_card_returns_to_its_owner_when_touch_leaves() {
    let mut g = game();
    let c = card(&g, "Kinnan, Bonder Prodigy");
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("Touch", "Kinnan")]);
    let t = perm(&mut g, P, "Touch the Spirit Realm");
    assert!(g.player(Q).exile.contains(&c));
    zones::die(&mut g, t, "destroy").unwrap();
    assert!(has(&g, Q, "Kinnan, Bonder Prodigy") && !g.player(Q).exile.contains(&c));
}

#[test]
fn touch_channel_returns_the_card_at_the_next_end_step() {
    let mut g = game();
    perm(&mut g, P, "Eternal Witness");
    pool(&mut g, P, "WW");
    let c = hand(&mut g, P, &["Touch the Spirit Realm"])[0];
    person(&mut g, P, &[("which?", "channel"), ("channel", "Eternal Witness")]);
    assert_eq!(play(&mut g, P, c), None);
    assert!(!has(&g, P, "Eternal Witness"));
    turn::end_step(&mut g, P).unwrap();
    assert!(has(&g, P, "Eternal Witness"));
}

#[test]
fn touch_channel_cancelled_keeps_card_and_mana() {
    let mut g = game();
    perm(&mut g, Q, "Sol Ring");
    pool(&mut g, P, "WW");
    let c = hand(&mut g, P, &["Touch the Spirit Realm"])[0];
    person(&mut g, P, &[("which?", "channel"), ("channel", "")]);
    play(&mut g, P, c);
    assert!(g.player(P).hand.contains(&c) && g.player(P).pool.total() == 2);
}

// ================================================================== Crop Rotation
#[test]
fn crop_rotation_cost_is_paid_when_countered() {
    let mut g = game();
    perm(&mut g, Q, "Void Mirror");
    let l = lands(&mut g, P, "Forest", 1, false)[0];
    person(&mut g, P, &[]);
    free(&mut g, P, "Crop Rotation");
    assert!(!g.perm(l).on_bf && g.player(P).lands.is_empty());
}

#[test]
fn crop_rotation_sacrifices_one_land_for_a_person_who_pays() {
    let mut g = game();
    lands(&mut g, P, "Forest", 3, false);
    library(&mut g, P, &["Island"]);
    pool(&mut g, P, "G");
    let h = person(&mut g, P, &[]);
    let c = hand(&mut g, P, &["Crop Rotation"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert_eq!(g.player(P).lands.len(), 3);
    assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("sacrifice")).count(), 1);
}

#[test]
fn crop_rotation_cancelled_keeps_everything() {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, false);
    pool(&mut g, P, "G");
    person(&mut g, P, &[("sacrifice", "")]);
    let c = hand(&mut g, P, &["Crop Rotation"])[0];
    play(&mut g, P, c);
    assert_eq!((g.player(P).lands.len(), g.player(P).pool.total()), (1, 1));
    assert!(g.player(P).hand.contains(&c));
}

#[test]
fn crop_rotation_without_a_land_is_refused_or_without_a_match_fails() {
    let mut g = game();
    pool(&mut g, P, "G");
    person(&mut g, P, &[]);
    let c = hand(&mut g, P, &["Crop Rotation"])[0];
    assert!(play(&mut g, P, c).is_some());
    assert_eq!(g.player(P).pool.total(), 1);
    lands(&mut g, P, "Forest", 1, false);
    library(&mut g, P, &["Sol Ring"]);
    assert_eq!(play(&mut g, P, c), None);
    assert!(g.player(P).lands.is_empty());
}

#[test]
#[ignore = "adv: Crop Rotation's sacrifice sets off no sacrifice trigger, open"]
fn crop_rotation_sacrifice_is_seen_by_mayhem_devil() {
    let mut g = game();
    perm(&mut g, P, "Mayhem Devil");
    lands(&mut g, P, "Forest", 1, false);
    let life = g.player(Q).life;
    free(&mut g, P, "Crop Rotation");
    assert_eq!(g.player(Q).life, life - 1, "whenever a player sacrifices a permanent");
}

#[test]
fn crop_rotation_fetched_shock_land_asks_for_life() {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, false);
    library(&mut g, P, &["Breeding Pool"]);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Crop Rotation");
    assert!(saw(&h, "pay 2 life"));
}

// ================================================================== Beseech the Mirror
fn beseech(g: &mut Game, rules: &[(&str, &str)]) -> Arc<ScriptHuman> {
    pool(g, P, "BBBB");
    let h = person(g, P, rules);
    let c = hand(g, P, &["Beseech the Mirror"])[0];
    assert_eq!(play(g, P, c), None);
    h
}

#[test]
#[ignore = "adv: cancelling Beseech's free cast strands the card in exile, open"]
fn beseech_cancelling_the_free_casts_target_puts_the_card_in_hand() {
    let mut g = game();
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, Q, "Llanowar Elves");
    let x = library(&mut g, P, &["Swords to Plowshares"])[0];
    beseech(&mut g, &[("bargain", "Sol Ring"), ("without paying", "yes"), ("choose a target", "")]);
    assert!(has(&g, Q, "Llanowar Elves"));
    assert!(
        g.player(P).hand.contains(&x),
        "it wasn't cast: into your hand (exile: {:?})",
        g.player(P).exile.contains(&x)
    );
}

#[test]
#[ignore = "adv: Beseech's free cast takes another player's exiled copy, open"]
fn beseech_free_cast_takes_the_casters_own_card() {
    let mut g = game();
    // the person sits second; the first player has the same card in exile
    let x = card(&g, "Llanowar Elves");
    g.player_mut(P).exile.push(x);
    g.active = Some(Q);
    perm(&mut g, Q, "Sol Ring");
    library(&mut g, Q, &["Llanowar Elves"]);
    pool(&mut g, Q, "BBBB");
    person(&mut g, Q, &[("bargain", "Sol Ring"), ("without paying", "yes")]);
    let c = hand(&mut g, Q, &["Beseech the Mirror"])[0];
    assert_eq!(play(&mut g, Q, c), None);
    assert!(has(&g, Q, "Llanowar Elves"));
    assert!(g.player(P).exile.contains(&x), "the other player's exiled card is untouched");
    assert!(!g.player(Q).exile.contains(&x), "and the found card is the one that was cast");
}

#[test]
#[ignore = "adv: Beseech's free cast ignores Drannith Magistrate (person), open"]
fn beseech_free_cast_is_a_cast_from_exile() {
    let mut g = game();
    perm(&mut g, Q, "Drannith Magistrate");
    perm(&mut g, P, "Sol Ring");
    let x = library(&mut g, P, &["Llanowar Elves"])[0];
    beseech(&mut g, &[("bargain", "Sol Ring")]);
    assert!(g.player(P).hand.contains(&x), "Drannith Magistrate: no spells from anywhere but the hand");
}

#[test]
fn beseech_mana_value_five_and_lands_go_to_hand() {
    for name in ["Hullbreaker Horror", "Mnemonic Wall", "Forest"] {
        let mut g = game();
        perm(&mut g, P, "Sol Ring");
        let x = library(&mut g, P, &[name])[0];
        let h = beseech(&mut g, &[("bargain", "Sol Ring")]);
        assert!(!saw(&h, "without paying") && g.player(P).hand.contains(&x), "{name}");
    }
}

#[test]
#[ignore = "adv: bargain does not offer artifact lands, open"]
fn beseech_bargains_a_treasure_and_an_artifact_land() {
    let mut g = game();
    zones::add_treasure(&mut g, P, 1).unwrap();
    library(&mut g, P, &["Llanowar Elves"]);
    beseech(&mut g, &[("bargain", "Treasure")]);
    assert_eq!(g.player(P).treasures, 0);
    assert!(has(&g, P, "Llanowar Elves"));
    let mut g = game();
    perm(&mut g, P, "Sol Ring");
    lands(&mut g, P, "Seat of the Synod", 1, false);
    library(&mut g, P, &["Llanowar Elves"]);
    let h = beseech(&mut g, &[]);
    assert!(saw(&h, "Seat of the Synod"), "an artifact land is an artifact: {:?}", questions(&h));
}

#[test]
fn beseech_with_nothing_to_bargain_does_not_ask() {
    let mut g = game();
    library(&mut g, P, &["Llanowar Elves"]);
    let h = beseech(&mut g, &[]);
    assert!(!saw(&h, "bargain"));
}

#[test]
fn beseech_bargain_is_not_kept_for_the_next_cast() {
    let mut g = game();
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Mystic Remora");
    library(&mut g, P, &["Llanowar Elves", "Birds of Paradise"]);
    beseech(&mut g, &[("bargain", "Sol Ring"), ("Search", "Llanowar"), ("without paying", "no")]);
    let h = beseech(&mut g, &[("bargain", "")]);
    assert!(!saw(&h, "without paying"), "{:?}", questions(&h));
}

#[test]
fn beseech_ai_bargains_only_for_a_card_it_casts() {
    let mut g = game();
    let ring = perm(&mut g, P, "Ornithopter");
    library(&mut g, P, &["Hullbreaker Horror"]);
    free(&mut g, P, "Beseech the Mirror");
    assert!(g.perm(ring).on_bf);
}

// ================================================================== Grinding Station
#[test]
#[ignore = "adv: Grinding Station does not offer artifact lands, open"]
fn station_offers_an_artifact_land() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    lands(&mut g, P, "Seat of the Synod", 1, false);
    let h = person(&mut g, P, &[("sacrifice which", "")]);
    use_perm(&mut g, P, st);
    assert!(saw(&h, "Seat of the Synod"), "{:?}", questions(&h));
}

#[test]
fn station_is_locked_by_collector_ouphe_and_when_tapped() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    person(&mut g, P, &[]);
    g.perm_mut(st).tapped = true;
    assert!(use_perm(&mut g, P, st).is_some() && g.perm(st).on_bf);
    g.perm_mut(st).tapped = false;
    perm(&mut g, Q, "Collector Ouphe");
    assert!(use_perm(&mut g, P, st).is_some() && g.perm(st).on_bf);
}

#[test]
fn station_cancel_at_each_prompt_costs_nothing() {
    for key in ["which player", "sacrifice which"] {
        let mut g = game();
        let st = perm(&mut g, P, "Grinding Station");
        let ring = perm(&mut g, P, "Sol Ring");
        person(&mut g, P, &[(key, "")]);
        use_perm(&mut g, P, st);
        assert!(!g.perm(st).tapped && g.perm(ring).on_bf && g.perm(st).on_bf, "{key}");
    }
}

#[test]
fn station_cannot_target_a_hexproof_player() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    perm(&mut g, Q, "Metropolis Reformer");
    let q = g.player(Q).name;
    let h = person(&mut g, P, &[]);
    use_perm(&mut g, P, st);
    assert!(!saw(&h, q), "{:?}", questions(&h));
}

// ================================================================== Tyvar
#[test]
fn tyvar_plus_with_no_creature_still_adds_loyalty() {
    let mut g = game();
    let t = perm(&mut g, P, "Tyvar, Jubilant Brawler");
    let n = g.perm(t).loyalty.unwrap();
    let h = person(&mut g, P, &[("which ability", "+1")]);
    assert_eq!(use_perm(&mut g, P, t), None);
    assert_eq!(g.perm(t).loyalty, Some(n + 1));
    assert_eq!(questions(&h).len(), 1);
    assert!(use_perm(&mut g, P, t).is_some(), "once a turn");
}

#[test]
fn tyvar_minus_offers_only_creatures_of_mana_value_two_or_less() {
    let mut g = game();
    let t = perm(&mut g, P, "Tyvar, Jubilant Brawler");
    library(&mut g, P, &["Eternal Witness", "Sol Ring", "Kinnan, Bonder Prodigy"]);
    let h = person(&mut g, P, &[("which ability", "-2"), ("return which", "Kinnan")]);
    assert_eq!(use_perm(&mut g, P, t), None);
    assert!(has(&g, P, "Kinnan, Bonder Prodigy"));
    assert!(!saw(&h, "Eternal Witness") && !saw(&h, "Sol Ring"));
}

// ================================================================== Eternal Witness, Mnemonic Wall
#[test]
fn witness_and_wall_with_no_legal_card_ask_nothing() {
    let mut g = game();
    let h = person(&mut g, P, &[]);
    perm(&mut g, P, "Eternal Witness");
    yard(&mut g, P, "Forest");
    perm(&mut g, P, "Mnemonic Wall");
    assert!(questions(&h).is_empty(), "{:?}", questions(&h));
}

#[test]
fn wall_person_may_decline_and_opposing_graveyards_are_not_offered() {
    let mut g = game();
    let bs = yard(&mut g, P, "Brainstorm");
    yard(&mut g, Q, "Demonic Tutor");
    let h = person(&mut g, P, &[("Mnemonic Wall", "")]);
    perm(&mut g, P, "Mnemonic Wall");
    assert!(g.player(P).gy.contains(&bs) && !saw(&h, "Demonic Tutor"));
}

// ================================================================== Hullbreaker Horror
#[test]
fn hullbreaker_returns_an_uncounterable_spell() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    let c = spell_item(&mut g, 9000, Q, "Supreme Verdict");
    person(&mut g, P, &[("mode", "spell")]);
    free(&mut g, P, "Lotus Petal");
    assert!(has(&g, P, "Lotus Petal"), "the triggering spell is kept");
    let it = g.stack.iter().find(|i| i.id == 9000).unwrap();
    assert!(it.countered && it.countered_by == g.db.id("Venser, Shaper Savant"), "{c:?} goes back to the hand");
}

#[test]
fn hullbreaker_own_spells_are_no_target_for_the_first_mode() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    spell_item(&mut g, 9000, P, "Demonic Tutor");
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Lotus Petal");
    assert!(!saw(&h, "Demonic Tutor"), "{:?}", questions(&h));
}

#[test]
fn hullbreaker_lands_are_no_target() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    lands(&mut g, Q, "Island", 1, false);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Lotus Petal");
    assert!(!saw(&h, "Island"), "{:?}", questions(&h));
}

#[test]
fn hullbreaker_ai_never_bounces_its_own_board() {
    let mut g = game();
    let h = perm(&mut g, P, "Hullbreaker Horror");
    let k = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    free(&mut g, P, "Lotus Petal");
    assert!(g.perm(h).on_bf && g.perm(k).on_bf);
}

// ================================================================== Agatha's Soul Cauldron
fn feed(g: &mut Game, c: PermId, name: &str, owner: PlayerId) {
    yard(g, owner, name);
    person(g, P, &[("which ability", "exile"), ("exile which card", name)]);
    assert_eq!(use_perm(g, P, c), None);
    g.perm_mut(c).tapped = false;
}

#[test]
fn cauldron_ballista_creature_shoots_its_counters() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    feed(&mut g, c, "Walking Ballista", P);
    assert_eq!(g.perm(t).plus, 1);
    let q = g.player(Q).name;
    let life = g.player(Q).life;
    person(&mut g, P, &[("which ability", "remove a +1/+1"), ("1 damage", q)]);
    assert_eq!(use_perm(&mut g, P, t), None);
    assert_eq!((g.perm(t).plus, g.player(Q).life), (0, life - 1));
    assert!(labels(&mut g, P, t).is_empty(), "no counter, no ability");
}

#[test]
fn cauldron_abilities_end_with_cauldron_or_the_exiled_card() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    feed(&mut g, c, "Thrasios, Triton Hero", P);
    assert!(!labels(&mut g, P, t).is_empty());
    let thr = card(&g, "Thrasios, Triton Hero");
    g.player_mut(P).exile.retain(|&x| x != thr);
    assert!(labels(&mut g, P, t).is_empty(), "the card left exile");
    g.player_mut(P).exile.push(thr);
    zones::die(&mut g, c, "destroy").unwrap();
    assert!(labels(&mut g, P, t).is_empty(), "Cauldron left");
}

#[test]
fn cauldron_gives_nothing_to_opposing_creatures() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    token(&mut g, P, 2);
    feed(&mut g, c, "Thrasios, Triton Hero", P);
    let o = token(&mut g, Q, 2);
    g.perm_mut(o).plus = 1;
    person(&mut g, Q, &[]);
    assert!(labels(&mut g, Q, o).is_empty());
}

#[test]
fn cauldron_tap_abilities_need_no_summoning_sickness() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    feed(&mut g, c, "Llanowar Elves", P);
    g.perm_mut(t).sick = true;
    g.humans = Default::default();
    assert!(!mana::can_pay(&g, P, 0, "G", false));
    g.perm_mut(t).sick = false;
    assert!(mana::can_pay(&g, P, 0, "G", false));
}

#[test]
#[ignore = "adv: a borrowed Priest of Titania makes one mana, open"]
fn cauldron_priest_of_titania_counts_every_elf() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    for _ in 0..3 {
        let e = perm(&mut g, Q, "Llanowar Elves");
        g.perm_mut(e).tapped = true;
    }
    feed(&mut g, c, "Priest of Titania", P);
    g.humans = Default::default();
    assert_eq!(g.perm(t).plus, 1);
    assert!(mana::can_pay(&g, P, 0, "GGG", false), "{{T}}: add {{G}} for each Elf on the battlefield");
}

#[test]
#[ignore = "adv: Disruptor Flute on the exiled card stops the borrowed mana ability, open"]
fn cauldron_revoker_names_the_source_not_the_exiled_card() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    feed(&mut g, c, "Llanowar Elves", P);
    let elf = card(&g, "Llanowar Elves");
    let flute = perm(&mut g, Q, "Disruptor Flute");
    g.flutes = vec![(flute, elf)];
    g.humans = Default::default();
    assert_eq!(g.perm(t).plus, 1);
    assert!(mana::can_pay(&g, P, 0, "G", false), "the token is the source; Flute spares mana abilities too");
}

#[test]
fn cauldron_colourless_pips_stay_colourless() {
    let mut g = game();
    perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 1);
    person(&mut g, P, &[]);
    pool(&mut g, P, "WWW");
    g.player_mut(P).pool.spending = Some(sim_core::human::mana::Spending::Perm(t));
    assert!(sim_core::human::mana::cost_problem(&g, P, 2, "C").is_some(), "{{C}} is not a colour");
    assert!(sim_core::human::mana::cost_problem(&g, P, 1, "UB").is_none());
}

#[test]
fn cauldron_wild_mana_is_only_for_creatures() {
    let mut g = game();
    perm(&mut g, P, CAULDRON);
    let thr = perm(&mut g, P, "Sisay, Weatherlight Captain");
    let lantern = perm(&mut g, P, "Sol Ring");
    pool(&mut g, P, "C");
    person(&mut g, P, &[("which ability", "")]);
    use_perm(&mut g, P, thr);
    assert!(g.player(P).pool.spending.is_none());
    use_perm(&mut g, P, lantern);
    assert!(sim_core::human::mana::cost_problem(&g, P, 0, "U").is_some());
}

#[test]
#[ignore = "adv: Cauldron's counter may target a creature with shroud, open"]
fn cauldron_counter_is_not_offered_on_a_creature_with_shroud() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let a = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    token(&mut g, P, 1);
    let b = perm(&mut g, P, "Lightning Greaves");
    g.perm_mut(b).attached = Some(a);
    assert!(values::untargetable(&g, a), "setup: shroud");
    yard(&mut g, Q, "Llanowar Elves");
    let h = person(&mut g, P, &[("which ability", "exile")]);
    assert_eq!(use_perm(&mut g, P, c), None);
    let asked = h.asked();
    let r = asked.iter().find(|r| r.prompt.contains("+1/+1 counter on which"));
    assert!(r.is_none_or(|r| r.choices.iter().all(|x| !x.contains("Kinnan"))), "{:?}", questions(&h));
}

#[test]
fn cauldron_cancel_leaves_it_untapped() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    yard(&mut g, Q, "Llanowar Elves");
    person(&mut g, P, &[("which ability", "exile"), ("exile which card", "")]);
    use_perm(&mut g, P, c);
    assert!(!g.perm(c).tapped && g.player(Q).gy.len() == 1);
}

// ================================================================== Wan Shi Tong
#[test]
fn wan_shi_tong_x_zero_and_x_three() {
    for (x, draws) in [(0u32, 0usize), (1, 0), (3, 1)] {
        let mut g = game();
        pool(&mut g, P, &"U".repeat(2 + x as usize));
        let want = format!("X = {x}");
        person(&mut g, P, &[("choose X", &want)]);
        let c = hand(&mut g, P, &["Wan Shi Tong, Librarian"])[0];
        assert_eq!(play(&mut g, P, c), None);
        if x > 0 {
            let m = *g.player(P).perms.last().unwrap();
            assert_eq!(g.perm(m).plus, x as i32);
        }
        assert_eq!(g.player(P).hand.len(), draws, "half of {x}, rounded down");
    }
}

#[test]
fn wan_shi_tong_with_flash_on_an_opponents_turn() {
    let mut g = game();
    g.active = Some(Q);
    pool(&mut g, P, "UUUU");
    person(&mut g, P, &[("choose X", "X = 2")]);
    let c = hand(&mut g, P, &["Wan Shi Tong, Librarian"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(has(&g, P, "Wan Shi Tong, Librarian"));
}

// ================================================================== Ranger-Captain
fn win_table() -> (Game, PermId) {
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "sisay-legends-toolbox"]);
    let rc = perm(&mut g, P, "Ranger-Captain of Eos");
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Command Tower", 4, false);
    hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation"]);
    (g, rc)
}

fn best(g: &mut Game) -> (String, Option<sim_core::hooks::Action>) {
    let mut opts = brain::main_options(g, P, false).unwrap();
    opts.sort_by(|a, b| b.utility.total_cmp(&a.utility));
    let o = opts.remove(0);
    (o.label.to_string(), o.act)
}

#[test]
#[ignore = "adv: the AI's Ranger-Captain does not stop counterspells, open"]
fn ranger_captain_then_the_line_goes_and_opponents_are_stopped() {
    let (mut g, rc) = win_table();
    let mut cs = hand(&mut g, Q, &["Counterspell"]);
    lands(&mut g, Q, "Tropical Island", 2, false);
    let o = brain::main_options(&mut g, P, false).unwrap();
    let o = o.into_iter().find(|o| o.label.contains("Ranger-Captain")).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(rc).on_bf);
    cs.push(card(&g, "Mystic Snake"));
    assert!(!cast::castable(&g, Q, cs[0], "hand"), "noncreature spells are off");
    assert!(cast::castable(&g, Q, cs[1], "hand"), "creature spells are not");
    let o = brain::main_options(&mut g, P, false).unwrap();
    let all: Vec<_> = o.iter().map(|o| (o.label.to_string(), o.utility)).collect();
    let o = o.into_iter().find(|o| o.label.contains("Oracle")).unwrap_or_else(|| panic!("the line is lost: {all:?}"));
    let line = o.label.to_string();
    let done = sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap());
    let state: Vec<_> = g.players.iter().map(|q| (q.alive, q.library.len(), q.hand.len(), q.gy.len())).collect();
    assert!(g.over || !g.player(Q).alive, "nobody could answer {line}: {done:?} {state:?} {all:?}");
}

#[test]
fn ranger_captain_is_kept_against_empty_hands_and_off_turn() {
    let (mut g, rc) = win_table();
    g.player_mut(Q).hand.clear();
    assert!(!best(&mut g).0.contains("Ranger-Captain"));
    hand(&mut g, Q, &["Counterspell"]);
    let f = g.registry.get(g.perm(rc).card()).unwrap().options.unwrap();
    assert!(f(&mut g, rc, P, None).unwrap().is_empty());
}

// ================================================================== Orcish Bowmasters
#[test]
fn bowmasters_ignore_the_first_draw_of_the_draw_step() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let life = g.player(Q).life;
    g.active = Some(Q);
    g.step = Step::Start;
    zones::draw(&mut g, Q, 1, true).unwrap();
    assert_eq!(g.player(Q).life, life);
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert_eq!(g.player(Q).life, life - 1, "a second card in the draw step is not the first one");
}

#[test]
#[ignore = "adv: the Bowmasters ping hits a player with hexproof, open"]
fn bowmasters_do_not_target_a_hexproof_player() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    perm(&mut g, Q, "Metropolis Reformer");
    let life = g.player(Q).life;
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert_eq!(g.player(Q).life, life, "a player with hexproof can't be the target");
}

#[test]
fn two_bowmasters_do_not_both_shoot_the_same_creature() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let c = card(&g, "Orcish Bowmasters");
    zones::enter_token_copy(&mut g, P, c).unwrap();
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(k).eot_pt = (0, -1);
    let life = g.player(Q).life;
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert!(!g.perm(k).on_bf);
    assert_eq!(g.player(Q).life, life - 1, "the second one goes on to the player");
}

#[test]
#[ignore = "adv: the AI shoots an indestructible creature, open"]
fn bowmasters_ping_skips_an_indestructible_creature() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(k).eot_pt = (0, -1);
    g.perm_mut(k).eot_kw.push("indestructible");
    let life = g.player(Q).life;
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert!(g.perm(k).on_bf);
    assert_eq!(g.player(Q).life, life - 1, "1 damage doesn't kill it: the player who drew is hit");
}

#[test]
fn bowmasters_ping_skips_a_creature_with_shroud() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(k).eot_pt = (0, -1);
    let b = perm(&mut g, Q, "Lightning Greaves");
    g.perm_mut(b).attached = Some(k);
    let life = g.player(Q).life;
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert!(g.perm(k).on_bf && g.player(Q).life == life - 1);
}

// ================================================================== the look-ahead
#[test]
fn a_copied_game_asks_no_person_for_any_changed_card() {
    let mut g = game();
    let h = person(&mut g, P, &[]);
    perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    lands(&mut g, P, "Forest", 3, false);
    lands(&mut g, Q, "Island", 2, false);
    yard(&mut g, P, "Brainstorm");
    yard(&mut g, P, "Sol Ring");
    let asked = h.asked().len();
    for name in [
        "Derevi, Empyrial Tactician",
        "Endurance",
        "Sowing Mycospawn",
        "Ertai Resurrected",
        "Chrome Mox",
        "Loki's Scepter",
        RITES,
        "Touch the Spirit Realm",
        "Crop Rotation",
        "Beseech the Mirror",
        "Eternal Witness",
        "Mnemonic Wall",
        "Hullbreaker Horror",
        CAULDRON,
        "Wan Shi Tong, Librarian",
        "Orcish Bowmasters",
        "Grinding Station",
    ] {
        let mut s = sim_core::ai::search::clone(&mut g);
        free(&mut s, P, name);
        brain::main_options(&mut s, P, false).unwrap();
    }
    assert_eq!(h.asked().len(), asked);
}

// ================================================================== controls and the author's open gaps
#[test]
fn control_bitter_triumph_with_a_plain_discard_resolves_past_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let k = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    person(&mut g, P, &[("choose a target", "Kinnan"), ("extra cost", "discard"), ("discard a card", "Forest")]);
    pool(&mut g, P, "BBBB");
    let cs = hand(&mut g, P, &["Bitter Triumph", "Forest"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert!(!g.perm(k).on_bf);
}

#[test]
fn control_an_ability_on_the_stack_gives_the_tidebinder_player_priority() {
    let mut g = game();
    lands(&mut g, Q, "Island", 3, false);
    hand(&mut g, Q, &["Tishana's Tidebinder"]);
    let h = person(&mut g, Q, &[]);
    let st = perm(&mut g, P, "Grinding Station");
    person(&mut g, P, &[]);
    use_perm(&mut g, P, st);
    assert!(h.asked().iter().any(|r| r.kind == "priority"));
}

#[test]
fn mycospawn_fetched_talon_gates_phases_out_a_worthy_creature() {
    for (power, out) in [(5, false), (12, true)] {
        let mut g = game();
        library(&mut g, P, &["Talon Gates of Madara"]);
        let t = token(&mut g, Q, power);
        free(&mut g, P, "Sowing Mycospawn");
        assert_eq!(values::pval(&g, t) >= 3.0, out);
        assert_eq!(g.perm(t).phased, out, "\"up to one\": the AI declines a creature worth under 3");
    }
}

#[test]
#[ignore = "adv: Talon Gates does not ask a person, open"]
fn talon_gates_asks_a_person() {
    let mut g = game();
    library(&mut g, P, &["Talon Gates of Madara"]);
    let t = token(&mut g, Q, 5);
    let h = person(&mut g, P, &[]);
    free(&mut g, P, "Sowing Mycospawn");
    assert!(g.perm(t).phased || saw(&h, "phase"), "{:?}", questions(&h));
}

#[test]
#[ignore = "adv: an AI Hullbreaker without a counterspell never answers, open"]
fn hullbreaker_ai_answers_with_a_plain_instant_and_no_counterspell() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    lands(&mut g, P, "Island", 3, false);
    g.player_mut(P).hand.clear();
    hand(&mut g, P, &["Brainstorm"]);
    let e = hand(&mut g, Q, &["Thassa's Oracle"])[0];
    g.mana_spent = 2;
    g.active = Some(Q);
    cast::cast_card(&mut g, Q, e, "hand", Ctx::default()).unwrap();
    assert!(g.player(Q).hand.contains(&e), "Brainstorm triggers the Horror: the Oracle goes back to the hand");
}

/// every way out of a cast ("cancel" is a choice), one prompt at a time: the card is in hand and the mana in the pool.
/// (Beseech the Mirror: only the free cast it makes has a "cancel", which has its own test.)
#[test]
fn cancelling_at_any_prompt_of_a_changed_card_gives_everything_back() {
    let mut bad = vec![];
    for name in [
        "Derevi, Empyrial Tactician",
        "Endurance",
        "Sowing Mycospawn",
        "Chrome Mox",
        "Loki's Scepter",
        "Touch the Spirit Realm",
        "Crop Rotation",
        "Eternal Witness",
        "Hullbreaker Horror",
        CAULDRON,
        "Wan Shi Tong, Librarian",
        "Orcish Bowmasters",
        "Drift of Phantasms",
        "Dizzy Spell",
        "Ranger-Captain of Eos",
        "Grinding Station",
        "Walking Ballista",
        "Swords to Plowshares",
        "Baleful Mastery",
    ] {
        for n in 0..6 {
            let mut g = game();
            perm(&mut g, Q, "Kinnan, Bonder Prodigy");
            perm(&mut g, P, "Sol Ring");
            lands(&mut g, P, "Forest", 2, false);
            lands(&mut g, Q, "Island", 2, false);
            yard(&mut g, P, "Brainstorm");
            let c = hand(&mut g, P, &[name, "Llanowar Elves"])[0];
            pool(&mut g, P, "WWWWWUUUUUBBBBBGGGGGCCCCC");
            let left = std::sync::Mutex::new((n, false));
            let left = Arc::new(left);
            let l2 = left.clone();
            let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
                if r.kind == "priority" {
                    return Answer::Action(serde_json::json!({"do":"pass"}));
                }
                let mut l = l2.lock().unwrap();
                let way = r.choices.iter().position(|x| x == "cancel");
                if let (Some(k), false) = (way, l.1) {
                    if l.0 == 0 {
                        l.1 = true;
                        return Answer::Pick(k);
                    }
                    l.0 -= 1;
                }
                if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
            }));
            g.humans.add(P, h.clone());
            play(&mut g, P, c);
            if !left.lock().unwrap().1 {
                break;
            }
            if !g.player(P).hand.contains(&c) || g.player(P).pool.total() != 25 || !g.player(P).exile.is_empty() {
                bad.push(format!("{name} at cancel {n}: {:?}", questions(&h).last()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
#[ignore = "adv: Beseech's free cast ignores Drannith Magistrate (AI), open"]
fn bargained_beseech_ai_does_not_cast_past_drannith_magistrate() {
    let mut g = game();
    perm(&mut g, Q, "Drannith Magistrate");
    perm(&mut g, P, "Ornithopter");
    let x = library(&mut g, P, &["Rhystic Study"])[0];
    free(&mut g, P, "Beseech the Mirror");
    assert!(!has(&g, P, "Rhystic Study") && g.player(P).hand.contains(&x));
}

/// a hand-written cast (`human/cards.rs::spell_cast`) never takes the record of the mana paid for it
#[test]
#[ignore = "adv: a hand-written cast's mana record is left for an evoked Endurance, open"]
fn a_hand_written_casts_mana_is_not_the_next_spells() {
    let mut g = game();
    perm(&mut g, Q, "Boromir, Warden of the Tower");
    yard(&mut g, Q, "Forest");
    pool(&mut g, P, "WWW");
    let h = person(&mut g, P, &[("which?", "evoke")]);
    let cs = hand(&mut g, P, &["Rootborn Defenses", "Endurance", "Llanowar Elves"]);
    assert_eq!(play(&mut g, P, cs[0]), None);
    assert_eq!(play(&mut g, P, cs[1]), None);
    assert!(!saw(&h, "Endurance: whose"), "nothing was spent on Endurance: Boromir counters it");
}

/// a pitch spell in answer is not a cast the cast-counter permanents see (`stack::cast_counter_spell_core`), nor is an
/// AI's: listed as one path
#[test]
#[ignore = "adv: counterspells never meet the cast-counter permanents (AI), open"]
fn an_ais_free_counterspell_is_countered_by_vexing_bauble() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let cs = hand(&mut g, P, &["Force of Will", "Brainstorm"]);
    let elf = spell_item(&mut g, 9000, Q, "Llanowar Elves");
    sim_core::engine::stack::cast_counter_spell(&mut g, P, cs[0], 9000).unwrap();
    assert!(g.player(P).exile.contains(&cs[1]), "setup: pitched");
    assert!(g.stack.iter().any(|i| i.card == Some(elf) && !i.countered));
}

#[test]
#[ignore = "adv: Touch's channel does not use the stack, open"]
fn channel_can_be_answered() {
    let mut g = game();
    let elf = perm(&mut g, P, "Eternal Witness");
    lands(&mut g, Q, "Island", 3, false);
    hand(&mut g, Q, &["Tishana's Tidebinder"]);
    let h = person(&mut g, Q, &[]);
    pool(&mut g, P, "WW");
    person(&mut g, P, &[("which?", "channel")]);
    let c = hand(&mut g, P, &["Touch the Spirit Realm"])[0];
    assert_eq!(play(&mut g, P, c), None);
    assert!(!g.perm(elf).on_bf);
    assert!(h.asked().iter().any(|r| r.kind == "priority"), "an activated ability uses the stack");
}

/// the AI holds the line, and with it the Captain, when the table could stop it: the risk is weighed as if the Captain
/// were not there
#[test]
#[ignore = "adv: the Captain is withheld when the table could stop the line, open"]
fn ranger_captain_is_offered_when_noncreature_counters_are_the_risk() {
    let (mut g, _) = win_table();
    hand(&mut g, Q, &["Counterspell", "Mana Drain", "Force of Will", "Brainstorm", "Pact of Negation"]);
    lands(&mut g, Q, "Tropical Island", 6, false);
    let o = brain::main_options(&mut g, P, false).unwrap();
    let all: Vec<_> = o.iter().map(|o| (o.label.to_string(), o.utility)).collect();
    assert!(o.iter().any(|o| o.label.contains("Ranger-Captain")), "{all:?}");
}

#[test]
#[ignore = "adv: a free cast of an X spell asks for X and takes mana, open"]
fn beseech_free_cast_of_an_x_spell_has_x_zero() {
    let mut g = game();
    perm(&mut g, P, "Sol Ring");
    library(&mut g, P, &["Walking Ballista"]);
    pool(&mut g, P, "UUUU");
    let h = beseech(&mut g, &[("bargain", "Sol Ring"), ("without paying", "yes"), ("choose X", "X = 2")]);
    assert_eq!(g.player(P).pool.total(), 4, "CR 107.3b: X is 0, nothing more is paid: {:?}", questions(&h));
}

#[test]
#[ignore = "adv: a person's Ranger-Captain does not stop counterspells, open"]
fn a_persons_ranger_captain_stops_the_ais_counterspell() {
    let mut g = game();
    let rc = perm(&mut g, P, "Ranger-Captain of Eos");
    person(&mut g, P, &[]);
    hand(&mut g, Q, &["Counterspell"]);
    lands(&mut g, Q, "Island", 2, false);
    let c = card(&g, "Demonic Tutor");
    assert!(sim_core::engine::stack::pick_counter_only(&g, Q, c, None).is_some(), "setup: it would counter");
    assert_eq!(use_perm(&mut g, P, rc), None);
    assert!(g.silence.is_some());
    assert!(sim_core::engine::stack::pick_counter_only(&g, Q, c, None).is_none(), "noncreature spells are off");
}

#[test]
#[ignore = "adv: the AI's Endurance picks a player with hexproof, open"]
fn endurance_ai_does_not_target_a_hexproof_player() {
    let mut g = game();
    perm(&mut g, Q, "Metropolis Reformer");
    for _ in 0..5 {
        yard(&mut g, Q, "Forest");
    }
    perm(&mut g, P, "Endurance");
    assert_eq!(g.player(Q).gy.len(), 5, "a player with hexproof can't be the target");
    let f = sim_core::impls::t6_green2::endurance_target;
    assert_eq!(f(&g, P), None, "and the AI's choice must be a legal one");
}

#[test]
fn derevi_person_may_do_neither() {
    let mut g = game();
    let ring = perm(&mut g, Q, "Sol Ring");
    let h = person(&mut g, P, &[("which permanent", "Sol Ring"), ("untap Sol Ring", "neither")]);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(!g.perm(ring).tapped && saw(&h, "Derevi"), "{:?}", questions(&h));
}

#[test]
fn transmute_is_only_offered_at_sorcery_speed() {
    for name in ["Drift of Phantasms", "Dizzy Spell"] {
        let mut g = game();
        library(&mut g, P, &["Rhystic Study", "Sol Ring"]);
        pool(&mut g, P, "UUU");
        person(&mut g, P, &[]);
        let c = hand(&mut g, P, &[name])[0];
        let offered = |g: &mut Game| alt::hand_alts(g, P, c).unwrap().iter().any(|a| a.0.contains("transmute"));
        assert!(offered(&mut g), "{name}: main phase");
        g.step = Step::Combat;
        assert!(!offered(&mut g), "{name}: combat");
        g.step = Step::Main1;
        g.active = Some(Q);
        assert!(!offered(&mut g), "{name}: an opponent's turn");
    }
}

#[test]
fn a_copy_of_cauldron_has_exiled_nothing_and_a_counter_on_a_noncreature_gives_nothing() {
    let mut g = game();
    let c = perm(&mut g, P, CAULDRON);
    let t = token(&mut g, P, 2);
    feed(&mut g, c, "Thrasios, Triton Hero", P);
    let ring = perm(&mut g, P, "Sol Ring");
    g.perm_mut(ring).plus = 1;
    assert!(labels(&mut g, P, ring).iter().all(|l| !l.contains("Thrasios")), "not a creature");
    let cd = card(&g, CAULDRON);
    zones::enter_token_copy(&mut g, P, cd).unwrap().unwrap();
    assert_eq!(labels(&mut g, P, t).iter().filter(|l| l.contains("again and again")).count(), 1, "not twice");
    zones::die(&mut g, c, "destroy").unwrap();
    assert!(labels(&mut g, P, t).is_empty(), "the copy exiled no card");
}

#[test]
fn cauldron_borrowed_tap_ability_waits_for_summoning_sickness() {
    for sick in [true, false] {
        let mut g = game();
        let c = perm(&mut g, P, CAULDRON);
        let t = token(&mut g, P, 2);
        feed(&mut g, c, "Captain Sisay", P);
        g.perm_mut(t).sick = sick;
        library(&mut g, P, &["Kinnan, Bonder Prodigy"]);
        person(&mut g, P, &[]);
        let why = use_perm(&mut g, P, t);
        assert_eq!(g.perm(t).tapped, !sick, "{why:?}");
        assert_eq!(g.player(P).hand.is_empty(), sick);
    }
}

#[test]
fn station_untaps_when_an_artifact_enters() {
    let mut g = game();
    let st = perm(&mut g, P, "Grinding Station");
    g.perm_mut(st).tapped = true;
    person(&mut g, P, &[]);
    perm(&mut g, Q, "Sol Ring");
    assert!(!g.perm(st).tapped, "whenever an artifact enters, any player's");
}
