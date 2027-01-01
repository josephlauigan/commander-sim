//! T3a (2026-12-11): what a person (practice and LAN seats) chooses for the Full-auto cards whose source defects T2 found:
//! the target player of a compiled spell, Raise Dead's card, the scry bottom order, Sheoldred's Edict's modes, Stroke of
//! Genius's target and X, and Ulamog's Dreadsire's ward.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::{pool::Kind, stack};
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["noctis_retired", "mikaeus_retired", "molecule_man"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn fund(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('U', 20), ('B', 20), ('C', 20)]);
    for kind in [Kind::U, Kind::B, Kind::C] {
        g.player_mut(p).mana.add(kind, 20);
    }
}

fn person(g: &mut Game, p: PlayerId, choose: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(choose));
    g.humans.add(p, h.clone());
    h
}

fn first(r: &Request) -> Answer {
    if r.kind == "priority" || r.kind == "respond" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
}

fn human_cast(g: &mut Game, p: PlayerId, name: &str, zone: &str) -> Option<String> {
    let c = if zone == "gy" { card(g, name) } else { hand(g, p, &[name])[0] };
    let r = sim_core::human::human::cast(g, p, c, zone).unwrap();
    stack::settle_stack(g).unwrap();
    r
}

fn pick_name(g: &Game, p: PlayerId) -> impl Fn(&Request) -> Answer + Send + 'static {
    let name = g.player(p).name.to_string();
    move |r| {
        if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|s| s.contains(&name)).expect("player offered"))
        } else {
            first(r)
        }
    }
}

// ------------------------------------------------------------------ the target player (T2-2, T2-3, T2-9b)

#[test]
fn a_person_names_the_player_who_sacrifices() {
    for name in ["Chainer's Edict", "Diabolic Edict", "Cornered by Black Mages"] {
        let mut g = game();
        fund(&mut g, P0);
        let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
        let f = pick_name(&g, P2);
        let h = person(&mut g, P0, f);
        assert_eq!(human_cast(&mut g, P0, name, "hand"), None);
        assert!(g.perm(a).on_bf && !g.perm(b).on_bf, "{name}: only the named player sacrifices");
        let asks = h.asked_kind("target");
        assert_eq!(asks.len(), 1, "{name}: asked once, at cast");
        let cornered = name.starts_with("Cornered");
        // a target opponent offers opponents only; a target player offers you too ("(you)")
        let players = asks[0].choices.iter().filter(|s| s.contains("(player,")).count();
        assert_eq!(players, if cornered { 2 } else { 3 }, "{name}: {:?}", asks[0].choices);
        assert_eq!(asks[0].choices.iter().filter(|s| s.contains("(you)")).count(), usize::from(!cornered));
    }
}

#[test]
fn cancelling_the_target_ask_pays_nothing_and_keeps_the_card() {
    let mut g = game();
    fund(&mut g, P0);
    let mine = token(&mut g, P0, 1);
    person(&mut g, P0, |r| if r.kind == "target" { Answer::Decline } else { first(r) });
    let before = g.player(P0).pool.total();
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(g.player(P0).hand.contains(&c), "the card stays in the hand");
    assert_eq!(g.player(P0).pool.total(), before, "nothing was paid");
    assert!(g.perm(mine).on_bf);
}

#[test]
fn the_target_is_named_before_the_opponent_gets_priority() {
    let mut g = game();
    fund(&mut g, P0);
    token(&mut g, P1, 1);
    let events = Arc::new(Mutex::new(Vec::new()));
    let e0 = events.clone();
    let f = pick_name(&g, P1);
    person(&mut g, P0, move |r| {
        if r.kind == "target" {
            e0.lock().unwrap().push("target");
        }
        f(r)
    });
    let e1 = events.clone();
    person(&mut g, P1, move |r| {
        if r.kind == "priority" {
            e1.lock().unwrap().push("response");
        }
        first(r)
    });
    human_cast(&mut g, P0, "Diabolic Edict", "hand");
    let order = events.lock().unwrap().clone();
    let t = order.iter().position(|s| *s == "target").expect("target asked");
    let r = order.iter().position(|s| *s == "response").expect("response window");
    assert!(t < r, "{order:?}");
}

#[test]
fn no_legal_player_means_the_cast_menu_refuses_the_card() {
    let mut g = game();
    fund(&mut g, P0);
    for q in [P1, P2] {
        g.player_mut(q).veil_turn = Some(g.turn_stamp()); // hexproof from blue and black
    }
    let corn = hand(&mut g, P0, &["Cornered by Black Mages"])[0];
    let chain = hand(&mut g, P0, &["Chainer's Edict"])[0];
    assert!(sim_core::human::specs::problem(&g, P0, corn).is_some(), "no opponent can be named");
    assert!(sim_core::human::specs::problem(&g, P0, chain).is_none(), "you can still be named");
}

#[test]
fn dissection_practice_asks_for_its_opponent_once_at_cast() {
    let mut g = game();
    fund(&mut g, P0);
    let f = pick_name(&g, P2);
    let h = person(&mut g, P0, f);
    let life = g.player(P2).life;
    assert_eq!(human_cast(&mut g, P0, "Dissection Practice", "hand"), None);
    assert_eq!(g.player(P2).life, life - 1);
    assert_eq!(h.asked_kind("target").iter().filter(|r| r.prompt.contains("(opponent)")).count(), 1);
    assert!(h.asked().iter().all(|r| !r.prompt.contains("choose a target (player)")), "no second ask at resolution");
}

#[test]
fn the_ai_still_casts_an_edict_without_naming_anyone_at_cast() {
    let mut g = game();
    fund(&mut g, P0);
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    let c = hand(&mut g, P0, &["Diabolic Edict"])[0];
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(usize::from(g.perm(a).on_bf) + usize::from(g.perm(b).on_bf), 1, "one opponent sacrificed");
}

// ------------------------------------------------------------------ Raise Dead (T2-4)

fn gy(g: &mut Game, p: PlayerId, name: &str) -> sim_core::ids::CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

#[test]
fn raise_dead_returns_the_card_chosen_at_cast_even_when_a_better_one_is_there() {
    let mut g = game();
    fund(&mut g, P0);
    let small = gy(&mut g, P0, "Llanowar Elves");
    let big = gy(&mut g, P0, "Ulamog's Dreadsire");
    let h = person(&mut g, P0, |r| {
        if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|s| s.contains("Llanowar Elves")).unwrap())
        } else {
            first(r)
        }
    });
    assert_eq!(human_cast(&mut g, P0, "Raise Dead", "hand"), None);
    assert_eq!(g.player(P0).hand, vec![small]);
    assert!(g.player(P0).gy.contains(&big));
    assert_eq!(h.asked_kind("target").len(), 1, "asked once, at cast");
}

#[test]
fn raise_dead_does_nothing_when_the_chosen_card_left_the_graveyard_in_response() {
    let mut g = game();
    fund(&mut g, P0);
    let small = gy(&mut g, P0, "Llanowar Elves");
    let big = gy(&mut g, P0, "Ulamog's Dreadsire");
    let c = hand(&mut g, P0, &["Raise Dead"])[0];
    let h = person(&mut g, P0, first);
    // the target was named as it was cast, then the card is exiled before the spell resolves
    g.player_mut(P0).gy.retain(|&x| x != small);
    g.player_mut(P0).exile.push(small);
    let ctx = sim_core::state::Ctx { cards: vec![small], ..Default::default() };
    sim_core::dsl::resolve_spell(&mut g, P0, c, &ctx).unwrap();
    assert!(g.player(P0).hand == vec![c] && g.player(P0).gy.contains(&big), "no other card is picked");
    assert!(h.asked().is_empty(), "no second prompt");
}

#[test]
fn raise_dead_cannot_be_cast_without_a_creature_card_in_the_graveyard() {
    let mut g = game();
    fund(&mut g, P0);
    gy(&mut g, P0, "Sol Ring");
    gy(&mut g, P1, "Grave Titan");
    let c = hand(&mut g, P0, &["Raise Dead"])[0];
    assert!(sim_core::human::specs::problem(&g, P0, c).is_some());
    gy(&mut g, P0, "Llanowar Elves");
    assert!(sim_core::human::specs::problem(&g, P0, c).is_none());
}

// ------------------------------------------------------------------ Read the Bones: the bottom order (T2-5)

fn scry_two(bottom_a: bool, bottom_b: bool, to_gy: bool, order_pick: usize) -> (Vec<sim_core::ids::CardId>, usize) {
    let mut g = game();
    let lib = ["Mountain", "Forest", "Swamp", "Island"].map(|n| card(&g, n)).to_vec();
    g.player_mut(P0).library = lib; // the top is the end: Island, Swamp
    let mut seen = 0;
    let h = person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Scry:") || r.prompt.starts_with("Surveil:") {
            seen += 1;
            Answer::Pick(usize::from(if seen == 1 { bottom_a } else { bottom_b }))
        } else if r.prompt.to_lowercase().contains("order") {
            Answer::Pick(order_pick)
        } else {
            first(r)
        }
    });
    sim_core::human::choices::scry(&mut g, P0, 2, to_gy).unwrap();
    let orders = h.asked().iter().filter(|r| r.prompt.to_lowercase().contains("order the cards put")).count();
    (g.player(P0).library.clone(), orders)
}

#[test]
fn two_cards_bottomed_by_a_scry_are_ordered_by_the_person() {
    let (a, asked_a) = scry_two(true, true, false, 0);
    let (b, asked_b) = scry_two(true, true, false, 1);
    assert_ne!(a, b);
    assert_eq!((asked_a, asked_b), (1, 1));
    // answering 0 keeps today's library: the two scried cards (Island, then Swamp) go under it in that order
    let g = game();
    let [m, f, s, i] = ["Mountain", "Forest", "Swamp", "Island"].map(|n| card(&g, n));
    assert_eq!(a, vec![i, s, m, f]);
    assert_eq!(b, vec![s, i, m, f]);
}

#[test]
fn one_card_bottomed_or_a_surveil_to_the_graveyard_is_not_ordered() {
    assert_eq!(scry_two(true, false, false, 1).1, 0);
    assert_eq!(scry_two(false, true, false, 1).1, 0);
    assert_eq!(scry_two(true, true, true, 1).1, 0, "surveil: the graveyard is not ordered");
}

// ------------------------------------------------------------------ Sheoldred's Edict (T2-6)

#[test]
fn sheoldreds_edict_shows_three_distinct_modes() {
    let mut g = game();
    fund(&mut g, P0);
    let h = person(&mut g, P0, |r| if r.prompt.contains("choose a mode") { Answer::Pick(0) } else { first(r) });
    token(&mut g, P1, 1);
    assert_eq!(human_cast(&mut g, P0, "Sheoldred's Edict", "hand"), None);
    let asked = h.asked();
    let ask = asked.iter().find(|r| r.prompt.contains("choose a mode")).expect("mode choice");
    assert_eq!(
        ask.choices,
        vec![
            "a player sacrifices (nontoken creature)",
            "a player sacrifices (creature token)",
            "a player sacrifices (planeswalker)",
        ]
    );
}

#[test]
fn a_person_victim_of_the_token_mode_is_offered_only_tokens() {
    let mut g = game();
    fund(&mut g, P0);
    let real = perm(&mut g, P1, "Ulamog's Dreadsire");
    let tok = token(&mut g, P1, 20);
    person(&mut g, P0, |r| if r.prompt.contains("choose a mode") { Answer::Pick(1) } else { first(r) });
    let victim = person(&mut g, P1, first);
    assert_eq!(human_cast(&mut g, P0, "Sheoldred's Edict", "hand"), None);
    assert!(g.perm(real).on_bf && !g.perm(tok).on_bf);
    let asked = victim.asked();
    let ask = asked.iter().find(|r| r.prompt.contains("sacrifice which")).expect("the victim chooses");
    assert!(ask.choices.iter().all(|s| !s.contains("Ulamog's Dreadsire")), "{:?}", ask.choices);
}

// ------------------------------------------------------------------ Stroke of Genius, a person (T2-7)

#[test]
fn a_person_names_the_player_for_stroke_of_genius_then_x_and_may_cancel_at_the_target() {
    let mut g = game();
    pool(&mut g, P0, &[('U', 1), ('C', 5)]);
    let name = g.player(P1).name.to_string();
    let h = person(&mut g, P0, move |r| {
        if r.prompt.contains("choose X") {
            Answer::Pick(2)
        } else if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|s| s.contains(&name)).unwrap())
        } else {
            first(r)
        }
    });
    assert_eq!(human_cast(&mut g, P0, "Stroke of Genius", "hand"), None);
    assert_eq!(g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>(), vec![0, 2, 0]);
    let order: Vec<String> = h.asked().iter().map(|r| r.kind.to_string()).collect();
    let (t, x) = (
        order.iter().position(|k| k == "target").unwrap(),
        h.asked().iter().position(|r| r.prompt.contains("choose X")).unwrap(),
    );
    assert!(t < x, "target, then X (proposed limit T3-ORDER)");

    let mut g = game();
    pool(&mut g, P0, &[('U', 1), ('C', 5)]);
    person(&mut g, P0, |r| if r.kind == "target" { Answer::Decline } else { first(r) });
    let c = hand(&mut g, P0, &["Stroke of Genius"])[0];
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(g.player(P0).hand.contains(&c));
    assert_eq!(g.player(P0).pool.total(), 6, "nothing paid");
}

// ------------------------------------------------------------------ Ulamog's Dreadsire's ward, a person (T2-9)

#[test]
fn a_person_chooses_which_permanent_pays_the_dreadsire_ward_or_lets_it_be_countered() {
    for decline in [false, true] {
        let mut g = game();
        let dread = perm(&mut g, P0, "Ulamog's Dreadsire");
        let elves = perm(&mut g, P1, "Llanowar Elves");
        let ring = perm(&mut g, P1, "Sol Ring");
        let h = person(&mut g, P1, move |r| {
            if r.prompt.to_lowercase().contains("ward") {
                if decline {
                    Answer::Decline
                } else {
                    Answer::Pick(r.choices.iter().position(|s| s.contains("Sol Ring")).unwrap())
                }
            } else {
                first(r)
            }
        });
        let paid = sim_core::engine::ward::pay_ward(&mut g, P1, dread).unwrap();
        assert_eq!(paid, !decline);
        assert_eq!((g.perm(elves).on_bf, g.perm(ring).on_bf), (true, decline), "decline={decline}");
        let asks = h.asked();
        let ask = asks.iter().find(|r| r.prompt.to_lowercase().contains("ward")).expect("asked");
        assert_eq!(ask.choices.iter().filter(|s| s.contains("Sol Ring") || s.contains("Llanowar Elves")).count(), 2);
        // the owner is never asked
        assert!(sim_core::engine::ward::pay_ward(&mut g, P0, dread).unwrap());
        assert_eq!(h.asked().len(), asks.len());
    }
}
