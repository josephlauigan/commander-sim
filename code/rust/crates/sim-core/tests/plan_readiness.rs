//! The goldfish report's "Plan lines": `plan_data::readiness` says, per `pieces` row of a plan, whether its pieces are
//! held (hand, battlefield, command zone, a `?cond` that holds) and whether they are in play (battlefield only, but an
//! instant or sorcery counts where it is found). A catalogue `combo` row has no entry.

use sim_core::ai::plan_data;
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);

const PLAN: &str = r#"
deck = "x"

[sets]
yard = ["Demonic Tutor"]

[[line]]
name = "bf only"
pieces = [["bf:Sol Ring"]]

[[line]]
name = "counts"
pieces = [["Sol Ring"], ["Mana Vault", "Lotus Petal"]]
counts = [1, 2]

[[line]]
name = "catalogue"
combo = "Thassa's Oracle + Demonic Consultation / Tainted Pact"

[[line]]
name = "graveyard condition"
pieces = [["Mana Crypt", "?gy:yard>=1"]]

[[line]]
name = "a spell and a rock"
pieces = [["Brainstorm"], ["Sol Ring"]]

[[line]]
name = "a land"
pieces = [["Swamp"]]

[[line]]
name = "two lands"
pieces = [["Swamp", "Island"]]
counts = [2]

[[line]]
name = "not live"
pieces = [["Sol Ring"]]
when = ["lands>=99"]
"#;

/// p0 with these cards in hand, on the battlefield and in the graveyard
fn position(in_hand: &[&str], on_bf: &[&str], in_gy: &[&str]) -> Game {
    let mut g = table_with(&["yoshimaru", "sisay-legends-toolbox", "yshtola", "sauron"], 5, 40);
    hand(&mut g, P0, in_hand);
    for n in on_bf {
        perm(&mut g, P0, n);
    }
    for n in in_gy {
        let c = take(&mut g, P0, n);
        g.player_mut(P0).gy.push(c);
    }
    g
}

#[test]
fn readiness_reads_held_and_in_play_per_pieces_row() {
    let l = plan_data::load("x", PLAN).unwrap();
    // rows, in file order, without the catalogue row: bf only, counts, graveyard condition, spell and rock, a land,
    // two lands, not live
    let n = ["bf only", "counts", "graveyard condition", "a spell and a rock", "a land", "two lands", "not live"].len();

    // everything in hand: held where the cards are, nothing in play except the spell (it counts in hand), the `bf:`
    // piece and the rock not held, the condition group filled by the graveyard but not in play
    let g = position(&["Sol Ring", "Mana Vault", "Lotus Petal", "Brainstorm"], &[], &["Demonic Tutor"]);
    let r = plan_data::readiness(&l, &g, P0);
    assert_eq!(r.len(), n);
    assert_eq!(r[0], (false, false), "bf: Sol Ring in hand is not held");
    assert_eq!(r[1], (true, false), "counts [1, 2]: Sol Ring, Mana Vault and Lotus Petal in hand");
    assert_eq!(r[2], (true, false), "a ?gy: condition that holds fills the group, but nothing is in play");
    assert_eq!(r[3], (true, false), "Brainstorm counts in hand, Sol Ring is not on the battlefield");
    assert_eq!(r[4], (false, false), "no Swamp");
    assert_eq!(r[5], (false, false));
    assert_eq!(r[6], (false, false), "the row's when does not hold");

    // one of the two cards the second group needs: counts [1, 2] is not met
    let g = position(&["Sol Ring", "Mana Vault"], &[], &[]);
    let r = plan_data::readiness(&l, &g, P0);
    assert_eq!(r[1], (false, false), "one of two");
    assert_eq!(r[2], (false, false), "no Mana Crypt and an empty graveyard");

    // on the battlefield: the `bf:` piece and the counts row are in play, and so is the spell row (Brainstorm in hand)
    let g = position(&["Brainstorm"], &["Sol Ring", "Mana Vault", "Lotus Petal"], &[]);
    let r = plan_data::readiness(&l, &g, P0);
    assert_eq!(r[0], (true, true), "bf: Sol Ring on the battlefield");
    assert_eq!(r[1], (true, true));
    assert_eq!(r[3], (true, true));
    assert_eq!(r[4], (false, false), "no Swamp");
    assert_eq!(r[6], (false, false));

    // a land: in hand it is held but not in play; on the battlefield (in `Player::lands`) it is both
    let g = position(&["Swamp"], &[], &[]);
    let r = plan_data::readiness(&l, &g, P0);
    assert_eq!(r[4], (true, false), "Swamp in hand");
    let mut g = position(&["Island"], &[], &[]);
    lands(&mut g, P0, "Swamp", 1, false);
    let r = plan_data::readiness(&l, &g, P0);
    assert_eq!(r[4], (true, true), "Swamp on the battlefield");
    assert_eq!(
        r[5],
        (true, false),
        "counts [2]: a Swamp on the battlefield and an Island in hand: two held, one in play"
    );
    lands(&mut g, P0, "Island", 1, false);
    let r = plan_data::readiness(&l, &g, P0);
    assert_eq!(r[5], (true, true), "a Swamp and an Island on the battlefield");
}
