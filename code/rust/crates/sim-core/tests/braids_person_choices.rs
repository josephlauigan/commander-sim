//! Braids's Frightful Return for a person (the human seat): the starting chapter, the chapter I creature, the chapter II
//! card and the chapter III target opponent are the person's choices. A seat that is not a person is unchanged (the
//! AI's own tests are in cards_sephfs.rs). Seat 0 plays sephfs; each expectation comes from the card's Oracle text.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, turn};
use sim_core::state::{Ctx, DataKey};

const BRAIDS: &str = "Braids's Frightful Return";
const READ: &str = "Braids's Frightful Return (read ahead)";

fn game() -> Game {
    table(&["sephfs", "sauron"])
}

fn cast_braids(g: &mut Game) {
    let c = hand(g, P0, &[BRAIDS])[0];
    let _ = cast::cast_card(g, P0, c, "hand", Ctx::default()).unwrap();
}

fn bury(g: &mut Game, p: PlayerId, name: &str) {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
}

fn lore(g: &Game) -> Option<i64> {
    perms_named(g, P0, BRAIDS).first().map(|&m| g.perm(m).data.int(DataKey::Lore))
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

/// a person who answers prompts starting with a key by that pick, and declines the rest
fn person(g: &mut Game, p: PlayerId, picks: Vec<(&'static str, usize)>) -> std::sync::Arc<ScriptHuman> {
    let h =
        std::sync::Arc::new(ScriptHuman::from_fn(move |r| match picks.iter().find(|(s, _)| r.prompt.starts_with(s)) {
            Some(&(_, i)) => Answer::Pick(i),
            None if r.kind == "priority" => Answer::Action(json!({"do": "pass"})),
            None => Answer::Decline,
        }));
    g.humans.add(p, h.clone());
    h
}

fn asked_with(h: &ScriptHuman, start: &str) -> Vec<Request> {
    h.asked().into_iter().filter(|r| r.prompt.starts_with(start)).collect()
}

// ================================================================== the starting chapter
#[test]
fn a_person_chooses_chapter_one_and_it_resolves_at_once() {
    let mut g = game();
    let t = token(&mut g, P0, 1);
    hand(&mut g, P1, &["Dread Slaver", "Sol Ring"]);
    let n1 = g.player(P1).hand.len();
    let h = person(&mut g, P0, vec![(READ, 0), ("Braids's Frightful Return: sacrifice", 0)]);
    cast_braids(&mut g);
    let q = &asked_with(&h, READ)[0];
    assert_eq!(asked_with(&h, READ).len(), 1, "asked once");
    assert_eq!(q.choices.len(), 3, "three chapters: {:?}", q.choices);
    assert_eq!(lore(&g), Some(1), "one lore counter");
    assert!(!g.perm(t).on_bf, "chapter I sacrificed the token");
    assert_eq!(g.player(P1).hand.len(), n1 - 1, "each opponent discarded a card");
}

#[test]
fn a_person_chooses_chapter_two_and_it_resolves_at_once() {
    let mut g = game();
    bury(&mut g, P0, "Vampire Nighthawk");
    let h = person(&mut g, P0, vec![(READ, 1), ("Braids's Frightful Return: return which", 0)]);
    cast_braids(&mut g);
    assert_eq!(asked_with(&h, READ).len(), 1, "asked once");
    assert_eq!(lore(&g), Some(2), "two lore counters");
    assert!(in_hand(&g, P0, "Vampire Nighthawk"), "chapter II returned the creature card");
    assert!(!asked_with(&h, "Braids's Frightful Return: return which").is_empty());
    assert!(has_perm(&g, P0, BRAIDS), "still there for III");
}

#[test]
fn a_person_chooses_chapter_three_and_the_saga_is_sacrificed_after_it() {
    let mut g = game();
    let life = g.player(P1).life;
    let h = person(&mut g, P0, vec![(READ, 2), ("Braids's Frightful Return: target opponent", 0)]);
    cast_braids(&mut g);
    assert_eq!(asked_with(&h, READ).len(), 1, "asked once");
    assert_eq!(g.player(P1).life, life - 2, "no permanent to give up, so they lose 2");
    assert!(!has_perm(&g, P0, BRAIDS), "sacrificed after III");
}

// ================================================================== chapter I
#[test]
fn chapter_one_a_person_may_sacrifice_their_commander() {
    let mut g = game();
    let cmd = perm(&mut g, P0, "Sheoldred, the Apocalypse");
    g.perm_mut(cmd).is_cmd = true;
    hand(&mut g, P1, &["Dread Slaver"]);
    let n1 = g.player(P1).hand.len();
    let h = person(&mut g, P0, vec![(READ, 0), ("Braids's Frightful Return: sacrifice", 0)]);
    cast_braids(&mut g);
    let q = &asked_with(&h, "Braids's Frightful Return: sacrifice")[0];
    assert_eq!(q.choices.len(), 2, "the commander and none: {:?}", q.choices);
    assert!(!g.perm(cmd).on_bf, "the commander was sacrificed");
    assert_eq!(g.player(P1).hand.len(), n1 - 1);
}

#[test]
fn chapter_one_a_person_may_decline_to_sacrifice() {
    let mut g = game();
    let t = token(&mut g, P0, 1);
    hand(&mut g, P1, &["Dread Slaver"]);
    let n1 = g.player(P1).hand.len();
    // the last choice is "none"
    person(&mut g, P0, vec![(READ, 0), ("Braids's Frightful Return: sacrifice", 1)]);
    cast_braids(&mut g);
    assert!(g.perm(t).on_bf, "nothing sacrificed");
    assert_eq!(g.player(P1).hand.len(), n1, "so nobody discards");
    assert_eq!(lore(&g), Some(1));
}

#[test]
fn chapter_one_without_a_creature_asks_nothing() {
    let mut g = game();
    let h = person(&mut g, P0, vec![(READ, 0)]);
    cast_braids(&mut g);
    assert!(asked_with(&h, "Braids's Frightful Return: sacrifice").is_empty());
    assert_eq!(lore(&g), Some(1));
}

// ================================================================== chapter II
#[test]
fn chapter_two_returns_the_card_the_person_picked_not_the_ais_best() {
    let mut g = game();
    bury(&mut g, P0, "Massacre Wurm"); // the AI's best by steal value
    bury(&mut g, P0, "Viscera Seer");
    let h = person(&mut g, P0, vec![(READ, 1), ("Braids's Frightful Return: return which", 1)]);
    cast_braids(&mut g);
    let q = &asked_with(&h, "Braids's Frightful Return: return which")[0];
    assert_eq!(q.choices.len(), 2, "both creature cards: {:?}", q.choices);
    let seer = g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == "Viscera Seer");
    let wurm = in_hand(&g, P0, "Massacre Wurm");
    assert!(seer != wurm, "exactly one was returned");
    assert!(q.choices[1].contains("Viscera Seer") == seer, "the second choice is the one returned: {:?}", q.choices);
    assert!(in_gy(&g, P0, if seer { "Massacre Wurm" } else { "Viscera Seer" }), "the other stays");
}

#[test]
fn chapter_two_with_no_creature_card_asks_nothing() {
    let mut g = game();
    bury(&mut g, P0, "Sol Ring");
    let h = person(&mut g, P0, vec![(READ, 1)]);
    cast_braids(&mut g);
    assert!(asked_with(&h, "Braids's Frightful Return: return which").is_empty());
    assert!(in_gy(&g, P0, "Sol Ring"), "no creature card, nothing returned");
    assert_eq!(lore(&g), Some(2));
}

// ================================================================== chapter III
#[test]
fn chapter_three_uses_the_opponent_the_person_picked() {
    let mut g = table(&["sephfs", "sauron", "seph"]);
    let (l1, l2) = (g.player(P1).life, g.player(P2).life);
    let h = person(&mut g, P0, vec![(READ, 2), ("Braids's Frightful Return: target opponent", 1)]);
    cast_braids(&mut g);
    let q = &asked_with(&h, "Braids's Frightful Return: target opponent")[0];
    assert_eq!(q.choices.len(), 2, "both opponents: {:?}", q.choices);
    assert_eq!(g.player(P1).life, l1, "not the first opponent");
    assert_eq!(g.player(P2).life, l2 - 2, "the second opponent lost 2");
}

// ================================================================== later chapters
#[test]
fn a_persons_braids_runs_one_chapter_per_upkeep() {
    let mut g = game();
    bury(&mut g, P0, "Vampire Nighthawk");
    let h = person(
        &mut g,
        P0,
        vec![
            (READ, 0),
            ("Braids's Frightful Return: return which", 0),
            ("Braids's Frightful Return: target opponent", 0),
        ],
    );
    cast_braids(&mut g);
    assert_eq!(lore(&g), Some(1));
    let life = g.player(P1).life;
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(lore(&g), Some(2), "only chapter II ran in the first upkeep");
    assert!(in_hand(&g, P0, "Vampire Nighthawk"));
    assert_eq!(asked_with(&h, "Braids's Frightful Return: return which").len(), 1);
    assert_eq!(g.player(P1).life, life, "chapter III has not run yet");
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(lore(&g), None);
    assert!(in_gy(&g, P0, BRAIDS));
    assert_eq!(g.player(P1).life, life - 2, "chapter III ran once");
    assert_eq!(asked_with(&h, "Braids's Frightful Return: target opponent").len(), 1);
}

#[test]
fn a_persons_gix_runs_one_chapter_per_upkeep() {
    const GIX: &str = "The Cruelty of Gix";
    let mut g = game();
    bury(&mut g, P0, "Vampire Nighthawk");
    let h = person(
        &mut g,
        P0,
        vec![("The Cruelty of Gix (read ahead)", 0), ("Search your library", 0), ("The Cruelty of Gix: put which", 0)],
    );
    let saga = perm(&mut g, P0, GIX);
    assert_eq!(g.perm(saga).data.int(DataKey::Lore), 1);
    assert_eq!(asked_with(&h, "The Cruelty of Gix (read ahead)").len(), 1);
    let life = g.player(P0).life;
    let cards = g.player(P0).hand.len();
    turn::upkeep(&mut g, P0).unwrap();
    assert!(g.perm(saga).on_bf, "only chapter II ran in the first upkeep");
    assert_eq!(g.perm(saga).data.int(DataKey::Lore), 2);
    assert_eq!(g.player(P0).hand.len(), cards + 1);
    assert_eq!(g.player(P0).life, life - 3);
    assert!(in_gy(&g, P0, "Vampire Nighthawk"));
    turn::upkeep(&mut g, P0).unwrap();
    assert!(!g.perm(saga).on_bf);
    assert!(has_perm(&g, P0, "Vampire Nighthawk"));
    assert_eq!(asked_with(&h, "The Cruelty of Gix: put which").len(), 1);
    assert_eq!(g.player(P0).life, life - 3, "chapter II ran once");
}

#[test]
fn a_persons_braids_advances_past_chapter_two_without_a_target() {
    let mut g = game();
    person(&mut g, P0, vec![(READ, 0), ("Braids's Frightful Return: target opponent", 0)]);
    cast_braids(&mut g);
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(lore(&g), Some(2), "a chapter without a target still adds its lore counter");
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(lore(&g), None);
    assert!(in_gy(&g, P0, BRAIDS));
}

#[test]
fn a_persons_sagas_advance_once_with_another_upkeep_trigger_in_either_order() {
    const GIX: &str = "The Cruelty of Gix";
    for first in 0..2 {
        let mut g = game();
        bury(&mut g, P0, "Vampire Nighthawk");
        let h = person(
            &mut g,
            P0,
            vec![
                (READ, 0),
                ("The Cruelty of Gix (read ahead)", 0),
                ("Braids's Frightful Return: return which", 0),
                ("Your triggers: which resolves first?", first),
            ],
        );
        cast_braids(&mut g);
        let gix = perm(&mut g, P0, GIX);
        let life = g.player(P0).life;
        turn::upkeep(&mut g, P0).unwrap();
        assert_eq!(lore(&g), Some(2));
        assert!(g.perm(gix).on_bf);
        assert_eq!(g.perm(gix).data.int(DataKey::Lore), 2);
        assert!(in_hand(&g, P0, "Vampire Nighthawk"));
        assert_eq!(g.player(P0).life, life - 3);
        let order = asked_with(&h, "Your triggers: which resolves first?");
        assert_eq!(order.len(), 1);
        assert_eq!(order[0].choices.len(), 2, "both upkeep triggers were queued");
        assert_eq!(asked_with(&h, "Braids's Frightful Return: return which").len(), 1);
        assert!(g.stack.is_empty() && g.trig_queue.is_empty());
    }
}

#[test]
fn a_person_is_asked_the_read_ahead_chapter_once_for_every_chapter_of_the_cruelty_of_gix() {
    const GIX: &str = "The Cruelty of Gix";
    for start in 0..3 {
        let mut g = game();
        bury(&mut g, P0, "Vampire Nighthawk");
        let h = person(
            &mut g,
            P0,
            vec![
                ("The Cruelty of Gix (read ahead)", start),
                ("Search your library", 0),
                ("The Cruelty of Gix: put which", 0),
            ],
        );
        let saga = perm(&mut g, P0, GIX);
        assert_eq!(asked_with(&h, "The Cruelty of Gix (read ahead)").len(), 1, "start {start}: asked once");
        if start < 2 {
            assert_eq!(g.perm(saga).data.int(DataKey::Lore), start as i64 + 1, "start {start}");
        } else {
            assert!(!g.perm(saga).on_bf, "sacrificed after III");
        }
    }
}

// ================================================================== the AI at a table with a person
#[test]
fn an_ai_seats_braids_runs_one_chapter_per_upkeep_at_a_table_with_a_person() {
    // the AI reads ahead to I before any person sits down; at its upkeeps the table has a person, so the upkeep trigger
    // is probed and run again to resolve it
    let mut g = game();
    token(&mut g, P0, 1);
    hand(&mut g, P1, &["Sol Ring"]);
    cast_braids(&mut g);
    assert_eq!(lore(&g), Some(1), "the AI reads ahead to I");
    bury(&mut g, P0, "Massacre Wurm");
    person(&mut g, P1, vec![]);
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(lore(&g), Some(2), "only chapter II ran in the first upkeep");
    assert!(in_hand(&g, P0, "Massacre Wurm"), "chapter II returned the creature card");
    assert!(has_perm(&g, P0, BRAIDS), "still there for III");
    turn::upkeep(&mut g, P0).unwrap();
    assert!(!has_perm(&g, P0, BRAIDS), "sacrificed after III");
}

#[test]
fn an_ai_seats_gix_runs_one_chapter_per_upkeep_at_a_table_with_a_person() {
    const GIX: &str = "The Cruelty of Gix";
    let mut g = game();
    g.player_mut(P0).life = 10; // too little to pay for the tutor, so the AI reads ahead to I
    let saga = perm(&mut g, P0, GIX);
    assert_eq!(g.perm(saga).data.int(DataKey::Lore), 1, "the AI reads ahead to I");
    person(&mut g, P1, vec![]);
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    assert!(g.perm(saga).on_bf, "only chapter II ran in the first upkeep");
    assert_eq!(g.perm(saga).data.int(DataKey::Lore), 2);
    turn::upkeep(&mut g, P0).unwrap();
    assert!(!g.perm(saga).on_bf, "sacrificed after III");
}

// ================================================================== the AI is unchanged
#[test]
fn an_ai_seat_still_starts_on_two_with_a_returnable_creature_and_asks_nothing() {
    let mut g = game();
    bury(&mut g, P0, "Massacre Wurm");
    cast_braids(&mut g);
    assert_eq!(lore(&g), Some(2), "the AI reads ahead to II");
    assert!(in_hand(&g, P0, "Massacre Wurm"), "and returns its best creature card");
}

#[test]
fn an_ai_opponent_is_not_given_a_choice_by_a_person_at_chapter_three() {
    // the person picks the target; the AI opponent still gives up only a permanent of mana value 0 or 1
    let mut g = game();
    let life = g.player(P1).life;
    let dear = perm(&mut g, P1, "Dread Slaver"); // mana value 5
    person(&mut g, P0, vec![(READ, 2), ("Braids's Frightful Return: target opponent", 0)]);
    cast_braids(&mut g);
    assert!(g.perm(dear).on_bf, "an AI opponent keeps a mana value 5 permanent");
    assert_eq!(g.player(P1).life, life - 2);
}

#[test]
fn chapter_three_a_person_who_is_the_target_chooses_what_to_sacrifice() {
    // seat 0 is the AI (sephfs); the person sits at seat 1 and is the only opponent
    let mut g = game();
    let a = perm(&mut g, P1, "Dread Slaver");
    let b = perm(&mut g, P1, "Viscera Seer");
    let life = g.player(P1).life;
    let h = person(&mut g, P1, vec![("Braids's Frightful Return: sacrifice", 0)]);
    bury(&mut g, P0, "Massacre Wurm"); // the AI reads ahead to II
    let c = hand(&mut g, P0, &[BRAIDS])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    // the AI started on II; chapter III comes at its next upkeep
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    let q = h.asked().into_iter().find(|r| r.prompt.starts_with("Braids's Frightful Return: sacrifice")).unwrap();
    assert!(q.choices.len() >= 2, "the person is offered their nonland nontoken permanents: {:?}", q.choices);
    assert!(!g.perm(a).on_bf || !g.perm(b).on_bf, "they sacrificed one of their own choosing");
    assert_eq!(g.player(P1).life, life, "so they lose no life");
}
