//! Emiel the Blessed's three loops must end the turn, in the AI's hands. Emiel's {3} blink on a creature that untaps or
//! refunds mana (Village Bell-Ringer with creature mana of {3} or {4}+; Eyeless Watcher or Kozilek's Predator with a token
//! doubler: each blink makes tokens that sacrifice for {C}) can be activated again and again. With Guardian Project out, every
//! blink of a nontoken creature with a name of its own also draws a card, so a loop with no end decks its player.
//!
//! The AI must stop each turn (no hang, no `OutOfWork` step-cap trip) and must not deck its own player.

use sim_core::engine::turn;
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);

const EMIEL: &str = "Emiel the Blessed";
const WATCHER: &str = "Eyeless Watcher";
const PREDATOR: &str = "Kozilek's Predator";
const RINGER: &str = "Village Bell-Ringer";

/// the cap on the AI's use of a compiled activated ability that costs mana: three a round for each source
/// (`dsl::activated_utility`, `act_uses`). It is Emiel's blink cap: no card code adds a lower one
const CAP: usize = 3;
const LIB: usize = 60;
const TURNS: usize = 3;

/// P0 plays a pool deck against two inert goldfish; its library is `LIB` Wastes (nothing else to cast or draw into), its hand
/// is empty, and it is on its fifth turn
fn board(emiel_board: &[&str], mana_creatures: usize) -> Game {
    let mut g = table(&["marwyn-mono-green-elves", "kraum-tymna-blue-breach-midrange", "dack-fayden-white-stax"]);
    for i in 1..3 {
        let q = PlayerId(i);
        let wastes: Vec<_> = (0..60).map(|_| card(&g, "Wastes")).collect();
        let pl = g.player_mut(q);
        pl.key = intern(&format!("goldfish-{}", i + 1));
        pl.hand.clear();
        pl.library = wastes;
    }
    let wastes: Vec<_> = (0..LIB).map(|_| card(&g, "Wastes")).collect();
    {
        let pl = g.player_mut(P0);
        pl.hand.clear();
        pl.library = wastes;
        pl.turns = 5;
    }
    g.round = 5;
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    perm(&mut g, P0, EMIEL);
    for n in emiel_board {
        perm(&mut g, P0, n);
    }
    for _ in 0..mana_creatures {
        perm(&mut g, P0, "Llanowar Elves");
    }
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    g.log = Some(vec![]);
    g
}

fn blinks(g: &Game) -> usize {
    g.log.as_ref().map_or(0, |l| l.iter().filter(|x| x.contains("is blinked")).count())
}

/// P0's next turn: the AI plays it out; the turn must end (no step-cap trip)
fn one_turn(g: &mut Game) -> usize {
    let before = blinks(g);
    g.round += 1;
    turn::play_turn(g, P0).expect("the turn ended without tripping the engine's step cap (a runaway loop)");
    assert!(!g.stopped, "the game was not stopped as a runaway");
    blinks(g) - before
}

/// the loop `emiel_board` + `mana_creatures` Llanowar Elves, TURNS turns of the AI
fn run_loop(label: &str, emiel_board: &[&str], mana_creatures: usize) -> (Game, Vec<usize>) {
    let mut g = board(emiel_board, mana_creatures);
    let lib0 = g.player(P0).library.len();
    let mut per_turn = vec![];
    for _ in 0..TURNS {
        per_turn.push(one_turn(&mut g));
        assert!(g.player(P0).alive, "{label}: the AI did not lose (no deck-out)");
        assert!(!g.over, "{label}: the game is still on");
    }
    let lib = g.player(P0).library.len();
    assert!(lib > lib0 - TURNS * (CAP + 2), "{label}: it drew {} cards in {TURNS} turns", lib0 - lib);
    assert!(lib >= 30, "{label}: the library is far from empty ({lib} left)");
    for (i, &b) in per_turn.iter().enumerate() {
        assert!(b <= CAP, "{label}: turn {i}: {b} blinks, more than the cap of {CAP}");
    }
    assert_eq!(per_turn.iter().copied().max(), Some(CAP), "{label}: the cap is what ended the loop ({per_turn:?})");
    (g, per_turn)
}

/// Emiel + Bell-Ringer, creature mana of exactly {3}: every blink costs {3} and refunds {3}
#[test]
fn bell_ringer_loop_with_three_mana_of_creatures_ends_the_turn() {
    let (_, n) = run_loop("ringer {3}", &[RINGER, "Guardian Project"], 3);
    eprintln!("ringer {{3}}: blinks per turn {n:?}");
}

/// creature mana of {5}: every blink nets {2}
#[test]
fn bell_ringer_loop_with_five_mana_of_creatures_ends_the_turn() {
    let (_, n) = run_loop("ringer {5}", &[RINGER, "Guardian Project"], 5);
    eprintln!("ringer {{5}}: blinks per turn {n:?}");
}

/// Emiel + Watcher + Doubling Season: four Scions a blink, {4} back for {3}
#[test]
fn watcher_with_doubling_season_loop_ends_the_turn() {
    let (_, n) = run_loop("watcher + Doubling Season", &[WATCHER, "Doubling Season", "Guardian Project"], 0);
    eprintln!("watcher: blinks per turn {n:?}");
}

/// Emiel + Predator + Parallel Lives + Doubling Season: eight Spawn a blink
#[test]
fn predator_with_both_doublers_loop_ends_the_turn() {
    let (_, n) =
        run_loop("predator + both doublers", &[PREDATOR, "Parallel Lives", "Doubling Season", "Guardian Project"], 0);
    eprintln!("predator: blinks per turn {n:?}");
}
