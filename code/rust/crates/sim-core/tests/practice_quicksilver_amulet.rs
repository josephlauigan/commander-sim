//! Quicksilver Amulet played by a person: "{4}, {T}: You may put a creature card from your hand onto the battlefield."
//! The person chooses the creature as the ability resolves (or none), at any time they have priority; the cost is paid
//! from the pool and the Amulet taps; a tapped Amulet, a pool short of {4} and a hand with no creature card refuse it
//! and spend nothing. Putting a creature in is not casting it (`impls::karn_cards::amulet_put`).

mod play_common;
use play_common::*;
use sim_core::human::human::apply;
use sim_core::state::{DataKey, Step, Val};

const AMULET: &str = "Quicksilver Amulet";
const ASK: &str = "Quicksilver Amulet: put which creature card from your hand onto the battlefield?";

fn tbl() -> Game {
    let mut g = table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"]);
    g.log = Some(vec![]);
    g
}

fn index_of(g: &Game, m: PermId) -> usize {
    g.player(P0).perms.iter().position(|&x| x == m).unwrap()
}

/// seat a person who answers the ability menu with the first ability and the Amulet's question with `choose`
fn person(g: &mut Game, choose: impl Fn(&Request) -> Answer + Send + 'static) -> std::sync::Arc<ScriptHuman> {
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.ends_with(": which ability?") {
            Answer::Pick(0)
        } else if r.prompt == ASK {
            choose(r)
        } else if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else {
            Answer::Decline
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

fn use_it(g: &mut Game, m: PermId) -> Option<String> {
    let i = index_of(g, m);
    apply(g, P0, &json!({"do": "use", "perm": i})).unwrap()
}

#[test]
fn the_person_is_offered_the_ability_and_chooses_the_creature() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    hand(&mut g, P0, &["Blightsteel Colossus", "Duplicant", "Sol Ring"]);
    pool(&mut g, P0, &[('C', 5)]);
    let h = person(&mut g, |r| {
        assert_eq!(r.choices.len(), 3, "the two creature cards and a way to decline: {:?}", r.choices);
        assert!(
            r.choices.iter().any(|c| c.contains("Blightsteel")) && r.choices.iter().any(|c| c.contains("Duplicant"))
        );
        assert!(!r.choices.iter().any(|c| c.contains("Sol Ring")), "only creature cards");
        Answer::Pick(r.choices.iter().position(|c| c.contains("Duplicant")).unwrap())
    });
    let abilities = sim_core::human::cards::abilities(&g, P0, am).unwrap();
    assert!(
        abilities.iter().any(|a| a.label.contains("{4}, {T}")),
        "{:?}",
        abilities.iter().map(|a| &a.label).collect::<Vec<_>>()
    );
    assert!(use_it(&mut g, am).is_none());
    assert!(h.asked().iter().any(|r| r.prompt == ASK));
    assert_eq!(pool_total(&g, P0), 1, "{{4}} paid from the pool");
    assert!(g.perm(am).tapped);
    let d = perms_named(&g, P0, "Duplicant");
    assert_eq!(d.len(), 1);
    assert!(g.perm(d[0]).sick && !g.perm(d[0]).tapped, "summoning sick, untapped");
    assert_eq!(g.player(P0).spells_this_turn, 0, "not a cast");
    assert!(g.player(P0).hand.iter().all(|&c| &*g.db.get(c).name != "Duplicant"));
}

#[test]
fn the_person_may_choose_none_and_still_pays() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    hand(&mut g, P0, &["Blightsteel Colossus"]);
    pool(&mut g, P0, &[('C', 4)]);
    person(&mut g, |r| Answer::Pick(r.choices.len() - 1)); // "none" is the last choice
    assert!(use_it(&mut g, am).is_none());
    assert!(perms_named(&g, P0, "Blightsteel Colossus").is_empty());
    assert_eq!(g.player(P0).hand.len(), 1, "it stays in the hand");
    assert_eq!(pool_total(&g, P0), 0);
    assert!(g.perm(am).tapped);
}

#[test]
fn it_is_used_at_instant_speed_on_an_opponents_turn() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    hand(&mut g, P0, &["Mycosynth Golem"]);
    pool(&mut g, P0, &[('C', 4)]);
    g.active = Some(P1);
    g.step = Step::End;
    person(&mut g, |_| Answer::Pick(0));
    assert!(use_it(&mut g, am).is_none());
    assert_eq!(perms_named(&g, P0, "Mycosynth Golem").len(), 1);
}

#[test]
fn it_refuses_when_tapped_short_of_mana_or_with_no_creature_card_and_spends_nothing() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    hand(&mut g, P0, &["Blightsteel Colossus"]);
    pool(&mut g, P0, &[('C', 4)]);
    let h = person(&mut g, |_| panic!("no question is asked of a refused activation"));
    // tapped
    g.perm_mut(am).tapped = true;
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("tapped"), "{why}");
    assert_eq!(pool_total(&g, P0), 4);
    g.perm_mut(am).tapped = false;
    // short of mana
    g.player_mut(P0).pool.empty();
    pool(&mut g, P0, &[('C', 3)]);
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("Quicksilver Amulet"), "{why}");
    assert_eq!(pool_total(&g, P0), 3);
    assert!(!g.perm(am).tapped);
    // no creature card in hand
    pool(&mut g, P0, &[('C', 2)]);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &["Sol Ring"]);
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("no creature card"), "{why}");
    assert_eq!(pool_total(&g, P0), 5);
    assert!(!g.perm(am).tapped);
    assert!(h.asked().iter().all(|r| r.prompt != ASK));
}

#[test]
fn karns_mana_pays_the_person_and_only_a_creature_card_in_hand_is_offered() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    g.player_mut(P0).pool.art = 4; // Karn's upkeep mana
    // the command zone and the graveyard hold creature cards: not offered
    set_commander(&mut g, P0, "Karn, Legacy Reforged");
    let bs = card(&g, "Blightsteel Colossus");
    g.player_mut(P0).gy.push(bs);
    hand(&mut g, P0, &["Wurmcoil Engine"]);
    person(&mut g, |r| {
        assert_eq!(r.choices.len(), 2, "Wurmcoil Engine and a way to decline: {:?}", r.choices);
        Answer::Pick(0)
    });
    assert!(use_it(&mut g, am).is_none());
    assert_eq!(g.player(P0).pool.art, 0, "Karn's mana paid the ability");
    assert_eq!(perms_named(&g, P0, "Wurmcoil Engine").len(), 1);
    assert!(perms_named(&g, P0, "Blightsteel Colossus").is_empty());
}

#[test]
fn a_card_in_exile_staged_in_the_hand_is_not_offered_and_does_not_make_the_ability_legal() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    g.player_mut(P0).hand.clear();
    let exiled = hand(&mut g, P0, &["Blightsteel Colossus"])[0];
    g.player_mut(P0).impulse_long.push((exiled, 99)); // an impulse-drawn card, still in exile
    pool(&mut g, P0, &[('C', 4)]);
    person(&mut g, |_| panic!("no creature card in the real hand: no question"));
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("no creature card"), "{why}");
    assert_eq!((pool_total(&g, P0), g.perm(am).tapped), (4, false), "nothing spent");
    // a real creature card next to it: the menu holds that one only
    hand(&mut g, P0, &["Duplicant"]);
    person(&mut g, |r| {
        assert_eq!(r.choices.len(), 2, "Duplicant and a way to decline: {:?}", r.choices);
        assert!(r.choices[0].contains("Duplicant"));
        Answer::Pick(0)
    });
    assert!(use_it(&mut g, am).is_none());
    assert_eq!(perms_named(&g, P0, "Duplicant").len(), 1);
    assert!(perms_named(&g, P0, "Blightsteel Colossus").is_empty());
}

#[test]
fn an_amulet_that_lost_its_abilities_is_refused_without_payment_and_works_again_when_they_return() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    hand(&mut g, P0, &["Blightsteel Colossus"]);
    pool(&mut g, P0, &[('C', 4)]);
    person(&mut g, |_| Answer::Pick(0));
    // (set directly, as Tishana's Tidebinder does to the source of the ability it counters: the AI answers only an
    // ability of importance 6 or more (`stack::ai_respond`), which this activation, 3 by default, is not)
    g.perm_mut(am).neutered = true;
    let abilities = sim_core::human::cards::abilities(&g, P0, am).unwrap();
    assert!(abilities.is_empty(), "no menu entry");
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("no ability"), "{why}");
    assert_eq!((pool_total(&g, P0), g.perm(am).tapped), (4, false), "no payment, no tap");
    assert!(perms_named(&g, P0, "Blightsteel Colossus").is_empty());
    g.perm_mut(am).neutered = false; // Tidebinder left
    assert!(use_it(&mut g, am).is_none());
    assert_eq!(perms_named(&g, P0, "Blightsteel Colossus").len(), 1);
}

#[test]
fn an_amulet_animated_this_turn_cannot_pay_its_tap_cost_without_haste() {
    let mut g = tbl();
    let c = take(&mut g, P0, AMULET);
    let am = sim_core::engine::zones::enter(&mut g, P0, c, sim_core::engine::zones::Enter::default()).unwrap();
    hand(&mut g, P0, &["Blightsteel Colossus"]);
    pool(&mut g, P0, &[('C', 8)]);
    person(&mut g, |_| Answer::Pick(0));
    // an ordinary new Amulet works at once
    assert!(g.perm(am).sick);
    assert!(use_it(&mut g, am).is_none(), "a noncreature artifact has no summoning sickness");
    assert_eq!(perms_named(&g, P0, "Blightsteel Colossus").len(), 1);
    // animated by Karn, the Great Creator's +1 (the walker sets `Anim`): sick, so it cannot tap
    g.perm_mut(am).tapped = false;
    hand(&mut g, P0, &["Duplicant"]);
    g.perm_mut(am).data.set(DataKey::Anim, Val::Bool(true));
    g.perm_mut(am).pow = 4;
    g.perm_mut(am).tgh = 4;
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("summoning sickness"), "{why}");
    assert_eq!((pool_total(&g, P0), g.perm(am).tapped), (4, false), "nothing spent");
    // with haste it works
    let boots = perm(&mut g, P0, "Swiftfoot Boots");
    g.perm_mut(boots).attached = Some(am);
    assert!(use_it(&mut g, am).is_none());
    assert_eq!(perms_named(&g, P0, "Duplicant").len(), 1);
}

#[test]
fn a_pithing_needle_naming_the_amulet_stops_a_person_too() {
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    hand(&mut g, P0, &["Blightsteel Colossus"]);
    pool(&mut g, P0, &[('C', 4)]);
    person(&mut g, |_| Answer::Pick(0));
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, AMULET);
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    let why = use_it(&mut g, am).expect("refused");
    assert!(why.contains("no ability"), "{why}");
    assert_eq!((pool_total(&g, P0), g.perm(am).tapped), (4, false));
}
