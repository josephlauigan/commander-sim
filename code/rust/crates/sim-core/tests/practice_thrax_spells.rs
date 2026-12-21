//! The Thraximundar deck's spells and Birthing Pod played by a person (practice mode): the Phyrexian payment question,
//! Metamorph's copy choice, Exhume's choices in APNAP order, Impulse's pick and order, and the Pod's fodder, payment and
//! search. Every choice the Oracle text gives the person is asked, and a cancelled question costs nothing. The AI's side is in
//! `cards_thrax_spells.rs`.
//!
//! - Phyrexian Metamorph {3}{U/P}: "({U/P} can be paid with either {U} or 2 life.) You may have this creature enter as a copy
//!   of any artifact or creature on the battlefield, except it's an artifact in addition to its other types."
//! - Exhume {1}{B}: "Each player puts a creature card from their graveyard onto the battlefield."
//! - Impulse {1}{U}: "Look at the top four cards of your library. Put one of them into your hand and the rest on the bottom
//!   of your library in any order."
//! - Birthing Pod {3}{G/P}: "{1}{G/P}, {T}, Sacrifice a creature: Search your library for a creature card with mana value
//!   equal to 1 plus the sacrificed creature's mana value, put that card onto the battlefield, then shuffle. Activate only as
//!   a sorcery."

mod play_common;
use play_common::*;
use sim_core::engine::zones::{self, Enter};
use sim_core::human::abilities;
use sim_core::ids::CardId;
use sim_core::state::Step;
use std::sync::{Arc, Mutex};

const META: &str = "Phyrexian Metamorph";
const TITAN: &str = "Grave Titan";
const ELVES: &str = "Llanowar Elves";

fn tbl() -> Game {
    let mut g = table(&["noctis_retired", "captain_sisay"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in &mut g.players {
        p.hand.clear();
    }
    g
}

/// a person at P0: its first priority answer is `action` (then it passes), every question goes to `f` (None: the first
/// choice)
fn person(
    g: &mut Game,
    action: Option<Value>,
    f: impl Fn(&Request) -> Option<Answer> + Send + 'static,
) -> Arc<ScriptHuman> {
    let first = Mutex::new(action);
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(first.lock().unwrap().take().unwrap_or(json!({"do": "pass"})));
        }
        f(r).unwrap_or(Answer::Pick(0))
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

fn text(r: &Request, word: &str) -> Option<Answer> {
    r.choices.iter().position(|c| c.contains(word)).map(Answer::Pick)
}

fn cast_last(g: &Game) -> Value {
    json!({"do": "cast", "card": g.player(P0).hand.len() - 1})
}

fn asked_with(h: &ScriptHuman, word: &str) -> Vec<Request> {
    h.asked().into_iter().filter(|r| r.prompt.contains(word)).collect()
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

// ================================================================== Phyrexian payment for a person (CR 107.4f, 119.4, 119.8)
#[test]
fn metamorph_cast_is_asked_mana_or_life_with_both_available() {
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3), ('U', 1)]);
    let a = cast_last(&g);
    let h = person(&mut g, Some(a), |r| {
        if r.prompt.contains("mana or life") { text(r, "2 life") } else { text(r, "Llanowar") }
    });
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    let q = asked_with(&h, "pay {U/P} with mana or life?");
    assert_eq!(q.len(), 1, "asked once: {:?}", h.asked().iter().map(|r| r.prompt.clone()).collect::<Vec<_>>());
    assert_eq!(g.player(P0).life, 38, "2 life was paid");
    assert_eq!(g.player(P0).pool.total(), 1, "the {{U}} was not spent");
    assert!(has_perm(&g, P0, ELVES), "it entered as a copy");
}

#[test]
fn only_life_is_offered_without_blue_and_it_is_not_asked() {
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3)]);
    let a = cast_last(&g);
    let h = person(&mut g, Some(a), |r| text(r, "Llanowar"));
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(asked_with(&h, "mana or life").is_empty(), "one way to pay: taken, not asked");
    assert_eq!(g.player(P0).life, 38);
    assert!(has_perm(&g, P0, ELVES));
}

#[test]
fn life_is_not_offered_at_one_life() {
    // CR 119.4: a player can pay life only if their life total is at least that much
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3)]);
    g.player_mut(P0).life = 1;
    let a = cast_last(&g);
    person(&mut g, Some(a), |_| None);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert_eq!(g.player(P0).life, 1);
    assert!(g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == META), "not cast");
    assert_eq!(g.player(P0).pool.total(), 3, "nothing was spent");
}

#[test]
fn life_is_not_offered_when_life_is_locked() {
    // CR 119.8: with a life total that can't change, only 0 life can be paid
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3)]);
    g.player_mut(P0).life_locked = true;
    let a = cast_last(&g);
    person(&mut g, Some(a), |_| None);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == META), "not cast without {{U}}");
    assert_eq!(g.player(P0).life, 40);
    // with {U} it is cast and no question is asked: one way to pay
    pool(&mut g, P0, &[('U', 1)]);
    let a = cast_last(&g);
    let h = person(&mut g, Some(a), |r| text(r, "Llanowar"));
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(asked_with(&h, "mana or life").is_empty());
    assert_eq!(g.player(P0).life, 40);
    assert!(has_perm(&g, P0, ELVES));
}

// ================================================================== Metamorph's copy choice
#[test]
fn the_person_copies_an_opponents_commander() {
    let mut g = tbl();
    let cmd = g.player(P1).cmd;
    let name = g.db.get(cmd).name.to_string();
    g.player_mut(P1).cmd_in_zone = false;
    let m = zones::enter(&mut g, P1, cmd, Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3), ('U', 1)]);
    let a = cast_last(&g);
    let n = name.clone();
    let h = person(
        &mut g,
        Some(a),
        move |r| {
            if r.prompt.contains("enter as a copy") { text(r, &n) } else { text(r, "{U}") }
        },
    );
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    let q = asked_with(&h, "enter as a copy");
    assert_eq!(q.len(), 1);
    assert!(q[0].choices.iter().any(|c| c.contains(&name)), "a commander is a legal choice: {:?}", q[0].choices);
    assert!(has_perm(&g, P0, &name), "the copy of the opponent's commander");
}

#[test]
fn the_person_copies_a_token() {
    let mut g = tbl();
    let seeker = card(&g, "Glory Seeker");
    zones::enter_token_copy_with(&mut g, P1, seeker, None).unwrap().unwrap();
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3), ('U', 1)]);
    let a = cast_last(&g);
    person(&mut g, Some(a), |r| {
        if r.prompt.contains("enter as a copy") { text(r, "Glory Seeker") } else { text(r, "{U}") }
    });
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(has_perm(&g, P0, "Glory Seeker"), "a copy of a token that is a card's copy");
}

#[test]
fn the_person_declines_to_copy_and_it_dies_as_a_zero_zero() {
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    hand(&mut g, P0, &[META]);
    pool(&mut g, P0, &[('C', 3), ('U', 1)]);
    let a = cast_last(&g);
    let h = person(&mut g, Some(a), |r| {
        if r.prompt.contains("enter as a copy") { Some(Answer::Decline) } else { text(r, "{U}") }
    });
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert_eq!(asked_with(&h, "enter as a copy").len(), 1, "asked once, not twice");
    assert!(!has_perm(&g, P0, META) && !has_perm(&g, P0, ELVES));
    assert!(in_gy(&g, P0, META), "a 0/0 creature dies as it enters");
}

// ================================================================== Exhume
#[test]
fn the_person_caster_picks_and_the_ai_opponent_picks_too() {
    let mut g = tbl();
    to_gy(&mut g, P0, ELVES);
    to_gy(&mut g, P0, TITAN);
    to_gy(&mut g, P1, ELVES);
    hand(&mut g, P0, &["Exhume"]);
    pool(&mut g, P0, &[('B', 2)]);
    let a = cast_last(&g);
    let h = person(&mut g, Some(a), |r| text(r, "Llanowar"));
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    let q = asked_with(&h, "Exhume: put which creature card");
    assert_eq!(q.len(), 1);
    assert!(
        q[0].choices.iter().any(|c| c.contains("Grave Titan")) && q[0].choices.iter().any(|c| c.contains("Llanowar"))
    );
    assert_eq!(q[0].choices.len(), 2, "no cancel: every creature card in their graveyard, nothing else");
    assert!(has_perm(&g, P0, ELVES) && !has_perm(&g, P0, TITAN), "the person's pick");
    assert!(in_gy(&g, P0, TITAN));
    assert!(has_perm(&g, P1, ELVES), "the AI opponent's card entered too");
}

#[test]
fn the_non_active_person_chooses_after_the_ai_caster_and_it_is_logged() {
    let mut g = tbl();
    g.log = Some(vec![]);
    to_gy(&mut g, P0, TITAN);
    to_gy(&mut g, P1, ELVES);
    to_gy(&mut g, P1, "Soul Warden");
    lands(&mut g, P0, "Swamp", 2, false);
    let c = hand(&mut g, P0, &["Exhume"])[0];
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        text(r, "Soul Warden").unwrap_or(Answer::Pick(0))
    }));
    g.humans.add(P1, h.clone());
    h.set_autopass("all");
    assert!(sim_core::ai::brain::do_cast(&mut g, P0, c, None).unwrap());
    let q = asked_with(&h, "Exhume: put which creature card");
    assert_eq!(q.len(), 1, "the opponent is asked");
    assert!(has_perm(&g, P1, "Soul Warden") && has_perm(&g, P0, TITAN));
    let log = g.log.as_ref().unwrap().join("\n");
    let (a, b) = (log.find("chooses Grave Titan"), log.find("chooses Soul Warden"));
    assert!(a.is_some() && b.is_some() && a < b, "the AI's choice is logged before the person's: {log}");
}

#[test]
fn the_person_orders_their_own_simultaneous_triggers() {
    // two of the person's creatures react to the Elves entering: they are asked which resolves first (CR 603.3b)
    let mut g = tbl();
    perm(&mut g, P0, "Soul Warden");
    perm(&mut g, P0, "Auriok Champion");
    to_gy(&mut g, P0, ELVES);
    hand(&mut g, P0, &["Exhume"]);
    pool(&mut g, P0, &[('B', 2)]);
    let a = cast_last(&g);
    let h = person(&mut g, Some(a), |_| None);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(has_perm(&g, P0, ELVES));
    assert!(!asked_with(&h, "Your triggers: which resolves first?").is_empty(), "asked to order them");
}

// ================================================================== Impulse
#[test]
fn impulse_pick_one_of_four_order_the_three_on_the_bottom() {
    let mut g = tbl();
    let lib: Vec<CardId> =
        ["Forest", "Forest", "Island", "Island", "Swamp", TITAN].iter().map(|n| card(&g, n)).collect();
    g.player_mut(P0).library = lib;
    hand(&mut g, P0, &["Impulse"]);
    pool(&mut g, P0, &[('U', 1), ('C', 1)]);
    let a = cast_last(&g);
    let step = Arc::new(Mutex::new(0usize));
    let s2 = step.clone();
    let h = person(&mut g, Some(a), move |r| {
        if r.prompt.contains("put which card into your hand") {
            return text(r, "Grave Titan");
        }
        if r.prompt.contains("what order") {
            let want = ["Island", "Swamp", "Island"][*s2.lock().unwrap()];
            *s2.lock().unwrap() += 1;
            return text(r, want);
        }
        None
    });
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    let q = asked_with(&h, "put which card into your hand");
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].choices.len(), 4, "the top four, no cancel");
    assert_eq!(asked_with(&h, "what order").len(), 3);
    assert!(g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == TITAN));
    let lib: Vec<&str> = g.player(P0).library.iter().map(|&x| &*g.db.get(x).name).collect();
    assert_eq!(lib, vec!["Island", "Swamp", "Island", "Forest", "Forest"], "the last picked is the very bottom");
}

// ================================================================== Birthing Pod
fn pod_board() -> (Game, PermId, PermId) {
    let mut g = tbl();
    let pod = perm(&mut g, P0, "Birthing Pod");
    let tok = token(&mut g, P0, 1);
    perm(&mut g, P0, "Birds of Paradise");
    let lib: Vec<CardId> = ["Thassa's Oracle", ELVES, "Grave Titan"].iter().map(|n| card(&g, n)).collect();
    g.player_mut(P0).library = lib;
    pool(&mut g, P0, &[('C', 1), ('G', 1)]);
    (g, pod, tok)
}

fn use_pod(g: &mut Game, m: PermId) -> Option<String> {
    let ab = abilities::permanent_abilities(g, P0, m);
    let a = ab.iter().find(|a| a.label.contains("{1}{G/P}")).expect("the Pod's ability is listed");
    (a.act)(g, P0, m).unwrap()
}

fn pod_person(g: &mut Game) -> Arc<ScriptHuman> {
    person(g, None, |r| {
        if r.prompt.contains("sacrifice which creature") {
            return r.choices.iter().position(|c| !c.contains("Birds")).map(Answer::Pick);
        }
        if r.prompt.contains("mana or life") {
            return text(r, "{G}");
        }
        if r.prompt.contains("find which creature") {
            return text(r, "Llanowar");
        }
        None
    })
}

#[test]
fn the_person_picks_the_fodder_pays_g_or_life_and_picks_the_card() {
    let (mut g, pod, tok) = pod_board();
    let h = pod_person(&mut g);
    assert_eq!(use_pod(&mut g, pod), None);
    let fodder = asked_with(&h, "sacrifice which creature");
    assert_eq!(fodder.len(), 1);
    assert_eq!(fodder[0].choices.len(), 2 + 1, "both creatures and a cancel's place: the token and Birds are offered");
    assert!(!g.perm(tok).on_bf, "the token was sacrificed");
    let pay = asked_with(&h, "mana or life");
    assert_eq!(pay.len(), 1, "{{G}} or 2 life is asked");
    assert!(pay[0].prompt.contains("{G/P}"));
    let find = asked_with(&h, "find which creature");
    assert_eq!(find.len(), 1);
    assert!(
        find[0].choices.iter().any(|c| c.contains("Llanowar")),
        "a token has mana value 0: a creature card of mana value 1"
    );
    assert!(
        find[0].choices.iter().all(|c| !c.contains("Grave Titan") && !c.contains("Thassa")),
        "{:?}",
        find[0].choices
    );
    assert!(has_perm(&g, P0, ELVES));
    assert!(g.perm(pod).tapped, "the {{T}} cost");
    assert_eq!(g.player(P0).life, 40, "{{G}} was paid");
}

#[test]
fn the_person_may_find_nothing() {
    let (mut g, pod, tok) = pod_board();
    person(&mut g, None, |r| {
        if r.prompt.contains("sacrifice which creature") {
            return r.choices.iter().position(|c| !c.contains("Birds")).map(Answer::Pick);
        }
        if r.prompt.contains("mana or life") {
            return text(r, "{G}");
        }
        if r.prompt.contains("find which creature") {
            return Some(Answer::Decline);
        }
        None
    });
    assert_eq!(use_pod(&mut g, pod), None);
    assert!(!g.perm(tok).on_bf && g.perm(pod).tapped, "the costs stay paid");
    assert!(!has_perm(&g, P0, ELVES), "nothing found");
    assert_eq!(g.player(P0).library.len(), 3, "and the library is still whole");
}

#[test]
fn cancelling_the_payment_leaves_the_pod_untapped_and_the_creature_alive() {
    let (mut g, pod, tok) = pod_board();
    person(&mut g, None, |r| {
        if r.prompt.contains("sacrifice which creature") {
            return r.choices.iter().position(|c| !c.contains("Birds")).map(Answer::Pick);
        }
        if r.prompt.contains("mana or life") {
            return Some(Answer::Decline);
        }
        None
    });
    assert_eq!(use_pod(&mut g, pod), None);
    assert!(g.perm(tok).on_bf && !g.perm(pod).tapped);
    assert_eq!(g.player(P0).life, 40);
    assert_eq!(g.player(P0).pool.total(), 2, "no mana spent");
}

#[test]
fn the_pod_is_not_an_ai_option_for_a_person() {
    let (mut g, pod, _tok) = pod_board();
    pod_person(&mut g);
    let f = g.registry.get(g.perm(pod).card()).unwrap().options.unwrap();
    assert!(f(&mut g, pod, P0, Some(true)).unwrap().is_empty(), "a person uses it from its abilities, once");
}
