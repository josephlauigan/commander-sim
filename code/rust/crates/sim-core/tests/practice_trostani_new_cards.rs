//! Practice mode for two cards the Trostani deck took in on 11/29: what a person is asked when Ennis, Debate Moderator enters
//! ("exile up to one other target creature you control. Return that card to the battlefield under its owner's control at the
//! beginning of the next end step") and when they use Ugin, the Ineffable's -3 ("Destroy target permanent that's one or more
//! colors"). The +1 and the -3 pick are checked in `practice_trigger_fixes.rs`; this file adds the choices that file leaves out.
//! Each test seats a person at P0 (a priority is answered with a pass); expected results come from the Oracle texts.

mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::turn;
use sim_core::engine::values::card_name;
use sim_core::engine::zones::{Tokens, make_tokens};
use sim_core::state::{Ctx, Step};
use std::sync::{Arc, Mutex};

const ENNIS: &str = "Ennis, Debate Moderator";
const UGIN: &str = "Ugin, the Ineffable";
const WALL: &str = "Wall of Omens";
const ELVES: &str = "Llanowar Elves";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

/// what the person was shown at one question, and what they answer: `pick` returns the index of the choice (None: decline)
fn seat(
    g: &mut Game,
    ask: &'static str,
    pick: impl Fn(&Request) -> Option<usize> + Send + Sync + 'static,
) -> (Arc<ScriptHuman>, Arc<Mutex<Vec<Vec<String>>>>) {
    let seen = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let copy = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.prompt.contains(ask) {
            copy.lock().unwrap().push(r.choices.iter().map(ToString::to_string).collect());
            return pick(r).map_or(Answer::Decline, Answer::Pick);
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    (h, seen)
}

fn cast_ennis(g: &mut Game) {
    let c = hand(g, P0, &[ENNIS])[0];
    assert!(cast_card(g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap());
    flush_triggers(g).unwrap();
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && card_name(g, m) == Some(name))
}

fn with(r: &Request, word: &str) -> Option<usize> {
    r.choices.iter().position(|c| c.contains(word))
}

// ------------------------------------------------------------------ Ennis, Debate Moderator
/// the person is asked once, is offered their other creatures (not Ennis, not an opponent's), the one they pick is exiled and the
/// other stays, and the picked one comes back at the end step
#[test]
fn a_person_picks_the_creature_ennis_exiles_and_it_returns_at_the_end_step() {
    let mut g = tbl();
    let wall = perm(&mut g, P0, WALL);
    let elves = perm(&mut g, P0, ELVES);
    perm(&mut g, P1, "Shivan Dragon");
    let (h, seen) = seat(&mut g, "Ennis", |r| with(r, "Llanowar"));
    cast_ennis(&mut g);
    let offers = seen.lock().unwrap().clone();
    assert_eq!(offers.len(), 1, "asked once: {offers:?}");
    assert!(
        offers[0].iter().any(|c| c.contains("Wall")) && offers[0].iter().any(|c| c.contains("Llanowar")),
        "{offers:?}"
    );
    assert!(
        !offers[0].iter().any(|c| c.contains("Ennis") || c.contains("Shivan")),
        "only other creatures you control: {offers:?}"
    );
    assert!(h.asked().iter().any(|r| r.prompt.contains("up to one other creature")));
    assert!(!g.perm(elves).on_bf, "the person's pick is exiled");
    assert!(g.perm(wall).on_bf, "the AI's pick (the Wall) stays");
    turn::end_step(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert!(on_bf(&g, P0, ELVES), "the pick returns at the beginning of the next end step");
}

/// "up to one": a person who declines keeps every creature, and Ennis exiled nothing itself
#[test]
fn a_person_may_decline_to_exile_anything_with_ennis() {
    let mut g = tbl();
    let wall = perm(&mut g, P0, WALL);
    let elves = perm(&mut g, P0, ELVES);
    let (_, seen) = seat(&mut g, "Ennis", |_| None);
    cast_ennis(&mut g);
    assert_eq!(seen.lock().unwrap().len(), 1, "asked once");
    assert!(g.perm(wall).on_bf && g.perm(elves).on_bf, "nothing is exiled");
    assert!(on_bf(&g, P0, ENNIS));
}

/// a token is a creature the person controls: it is offered, and exiling it ends it (a token does not return)
#[test]
fn a_person_may_pick_a_token_for_ennis_and_it_does_not_return() {
    let mut g = tbl();
    let tok = make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap()[0];
    let (_, seen) = seat(&mut g, "Ennis", |r| r.choices.iter().position(|c| !c.contains("Ennis")));
    cast_ennis(&mut g);
    assert_eq!(seen.lock().unwrap().len(), 1, "asked once, the token being the only other creature");
    assert!(!g.perm(tok).on_bf, "the token is exiled");
    turn::end_step(&mut g, P0).unwrap();
    flush_triggers(&mut g).unwrap();
    assert!(
        g.player(P0).perms.iter().all(|&m| !(g.perm(m).on_bf && g.perm(m).token)),
        "a token ceases to exist in exile"
    );
}

/// with no other creature of theirs the person has nothing to choose and is asked nothing
#[test]
fn a_person_is_asked_nothing_when_ennis_has_no_other_creature() {
    let mut g = tbl();
    perm(&mut g, P1, "Shivan Dragon");
    let (h, seen) = seat(&mut g, "Ennis", |_| Some(0));
    cast_ennis(&mut g);
    assert!(seen.lock().unwrap().is_empty());
    assert!(
        h.asked().iter().all(|r| !r.prompt.contains("Ennis")),
        "{:?}",
        h.asked().iter().map(|r| &r.prompt).collect::<Vec<_>>()
    );
    assert!(on_bf(&g, P0, ENNIS));
}

// ------------------------------------------------------------------ Ugin, the Ineffable -3
fn walker_person(
    i: usize,
    ab: &'static str,
    pick: impl Fn(&Request) -> Option<Answer> + Send + Sync + 'static,
) -> Arc<ScriptHuman> {
    let first = Mutex::new(true);
    Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            let mut f = first.lock().unwrap();
            let a = if *f { json!({"do": "use", "perm": i}) } else { json!({"do": "pass"}) };
            *f = false;
            return Answer::Action(a);
        }
        if r.prompt.ends_with("which ability?") {
            return Answer::Pick(r.choices.iter().position(|c| c.starts_with(ab)).expect("the ability is listed"));
        }
        pick(r).unwrap_or(Answer::Pick(0))
    }))
}

fn use_ugin(
    g: &mut Game,
    u: PermId,
    ab: &'static str,
    pick: impl Fn(&Request) -> Option<Answer> + Send + Sync + 'static,
) {
    let i = g.player(P0).perms.iter().position(|&x| x == u).unwrap();
    g.humans.add(P0, walker_person(i, ab, pick));
    sim_core::human::human::human_main(g, P0, false).unwrap();
}

/// "Destroy target permanent that's one or more colors": the person's own coloured permanents are legal targets too, so they are
/// offered alongside the opponent's; colourless ones (Sol Ring) are not
#[test]
fn ugin_minus_three_offers_a_person_their_own_coloured_permanents_too() {
    let mut g = tbl();
    let u = perm(&mut g, P0, UGIN);
    perm(&mut g, P0, WALL);
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P1, "Shivan Dragon");
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let copy = seen.clone();
    use_ugin(&mut g, u, "-3:", move |r| {
        if r.prompt.contains("Ugin, the Ineffable -3") {
            *copy.lock().unwrap() = r.choices.iter().map(ToString::to_string).collect();
            return Some(Answer::Decline);
        }
        None
    });
    let offered = seen.lock().unwrap().clone();
    for want in ["Wall of Omens", "Shivan Dragon"] {
        assert!(offered.iter().any(|c| c.contains(want)), "{want} is offered: {offered:?}");
    }
    assert!(!offered.iter().any(|c| c.contains("Sol Ring")), "colourless: {offered:?}");
}

/// cancelling the target takes back the whole activation: no loyalty is spent and nothing is destroyed
#[test]
fn cancelling_ugin_minus_three_spends_no_loyalty_and_destroys_nothing() {
    let mut g = tbl();
    let u = perm(&mut g, P0, UGIN);
    let loyalty = g.perm(u).loyalty;
    perm(&mut g, P1, "Shivan Dragon");
    use_ugin(&mut g, u, "-3:", |r| r.prompt.contains("Ugin, the Ineffable -3").then_some(Answer::Decline));
    assert_eq!(g.perm(u).loyalty, loyalty, "loyalty unchanged");
    assert!(on_bf(&g, P1, "Shivan Dragon"), "nothing destroyed");
}

/// the person's pick of their own permanent is honoured (the AI never aims it at its own side), and the loyalty cost is paid
#[test]
fn a_person_may_aim_ugin_minus_three_at_their_own_permanent() {
    let mut g = tbl();
    let u = perm(&mut g, P0, UGIN);
    let loyalty = g.perm(u).loyalty.unwrap();
    perm(&mut g, P0, WALL);
    perm(&mut g, P1, "Shivan Dragon");
    use_ugin(&mut g, u, "-3:", |r| {
        r.prompt.contains("Ugin, the Ineffable -3").then(|| Answer::Pick(with(r, "Wall").expect("the Wall is offered")))
    });
    assert!(!on_bf(&g, P0, WALL), "the Wall is destroyed");
    assert!(on_bf(&g, P1, "Shivan Dragon"));
    assert_eq!(g.perm(u).loyalty, Some(loyalty - 3));
}
