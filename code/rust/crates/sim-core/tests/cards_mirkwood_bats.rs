//! Mirkwood Bats ("Whenever you create or sacrifice a token, each opponent loses 1 life."): every token created
//! (creature tokens, token copies, the Orc Army) and every token sacrificed (permanent tokens and the Treasure / Food /
//! Clue / Blood counters) drains each opponent. Each expectation follows the Oracle text.

use sim_core::engine::zones::{self, Tokens};
use sim_core::hooks::{Call, Event, Sacrificed};
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

/// seats: P0 (the Bats' owner) and two opponents
fn tbl() -> Game {
    let mut g = table(&["seph", "cloud", "kefka"]);
    for p in g.players.iter_mut() {
        p.hand.clear();
    }
    g
}

fn lives(g: &Game) -> [i32; 3] {
    [g.player(P0).life, g.player(P1).life, g.player(P2).life]
}

/// each opponent's life change since `before`, and the owner's own
fn drained(g: &Game, before: [i32; 3]) -> (i32, i32, i32) {
    let now = lives(g);
    (before[1] - now[1], before[2] - now[2], before[0] - now[0])
}

#[test]
fn creature_tokens_drain_one_each() {
    // Grave Titan's pair of Zombies: two tokens created, so two life
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    zones::make_tokens(&mut g, P0, Tokens::new(2, 2)).unwrap();
    assert_eq!(drained(&g, before), (2, 2, 0));
}

#[test]
fn a_servo_counts_once() {
    // an artifact creature token is one token created: the creation trigger once, not once per kind
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    zones::make_tokens(&mut g, P0, Tokens { types: vec!["servo", "artifact"], ..Tokens::new(1, 1) }).unwrap();
    assert_eq!(drained(&g, before), (1, 1, 0));
}

#[test]
fn treasure_path_is_not_doubled() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert_eq!(drained(&g, before), (1, 1, 0));
}

#[test]
fn a_token_copy_counts() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let rat = card(&g, "Burglar Rat");
    let before = lives(&g);
    let m = zones::enter_token_copy(&mut g, P0, rat).unwrap().expect("the copy enters");
    assert!(g.perm(m).token);
    assert_eq!(drained(&g, before), (1, 1, 0));
}

#[test]
fn amass_counts_the_army_once() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    zones::amass(&mut g, P0, 2).unwrap();
    assert_eq!(drained(&g, before), (1, 1, 0));
    // the Army exists now: more counters make no new token
    let before = lives(&g);
    zones::amass(&mut g, P0, 1).unwrap();
    assert_eq!(drained(&g, before), (0, 0, 0));
}

#[test]
fn zero_toughness_token_still_counts() {
    // a 0/0 token dies to state-based actions, but it was created
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    let made = zones::make_tokens(&mut g, P0, Tokens { tgh: Some(0), ..Tokens::new(1, 0) }).unwrap();
    assert!(made.is_empty(), "the token died as a state-based action");
    assert_eq!(drained(&g, before), (1, 1, 0));
}

#[test]
fn anointed_procession_doubles_the_drain() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    perm(&mut g, P0, "Anointed Procession");
    let before = lives(&g);
    zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
    assert_eq!(drained(&g, before), (2, 2, 0));
}

#[test]
fn chatterfang_squirrels_count() {
    // the token, and the Squirrel Chatterfang makes with it: two tokens created
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    perm(&mut g, P0, "Chatterfang, Squirrel General");
    let before = lives(&g);
    zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
    assert_eq!(drained(&g, before), (2, 2, 0));
}

#[test]
fn an_opponents_tokens_do_not_count() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    zones::make_tokens(&mut g, P1, Tokens::new(2, 1)).unwrap();
    assert_eq!(lives(&g), before);
}

#[test]
fn elesh_norn_and_hushbringer_do_not_stop_creation() {
    // Bats triggers on the creation event, not on a permanent entering
    for blocker in ["Elesh Norn, Mother of Machines", "Hushbringer"] {
        let mut g = tbl();
        perm(&mut g, P0, "Mirkwood Bats");
        perm(&mut g, P1, blocker);
        let before = lives(&g);
        zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
        assert_eq!(drained(&g, before), (1, 1, 0), "{blocker}");
    }
}

#[test]
fn artifact_listeners_do_not_hear_creature_tokens() {
    // Reckless Fireweaver pings for an artifact token entering, not for a creature token
    let mut g = tbl();
    perm(&mut g, P0, "Reckless Fireweaver");
    let before = lives(&g);
    zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
    assert_eq!(lives(&g), before, "no Bats: a creature token pings nobody");
    // with Bats beside it, exactly the Bats' one life
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
    assert_eq!(drained(&g, before), (1, 1, 0));
}

// ------------------------------------------------------------------ the sacrifice half
#[test]
fn sacrificed_token_drains() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let t = zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap()[0];
    let before = lives(&g);
    zones::die(&mut g, t, "sac").unwrap();
    assert_eq!(drained(&g, before), (1, 1, 0));
}

#[test]
fn destroyed_token_does_not() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let t = zones::make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap()[0];
    let before = lives(&g);
    zones::die(&mut g, t, "destroy").unwrap();
    assert_eq!(lives(&g), before);
}

#[test]
fn sacrificed_nontoken_does_not() {
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let before = lives(&g);
    zones::die(&mut g, elves, "sac").unwrap();
    assert_eq!(lives(&g), before);
}

#[test]
fn blood_token_sacrifice_drains() {
    // `sheoldred::sac_blood` is private: the event it fires for a Blood token, fired the same way
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    let before = lives(&g);
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        Event::Sacrifice,
        Call::Sacrifice { p: P0, what: Sacrificed::Token("Blood") },
    )
    .unwrap();
    assert_eq!(drained(&g, before), (1, 1, 0));
}

#[test]
fn treasure_mana_drains() {
    // a Treasure spent as mana is sacrificed
    let mut g = tbl();
    perm(&mut g, P0, "Mirkwood Bats");
    zones::add_treasure(&mut g, P0, 1).unwrap();
    let before = lives(&g);
    assert!(sim_core::engine::mana::pay(&mut g, P0, 1, "", false).unwrap());
    assert_eq!(g.player(P0).tokens_there().treasures, 0);
    assert_eq!(drained(&g, before), (1, 1, 0));
}
