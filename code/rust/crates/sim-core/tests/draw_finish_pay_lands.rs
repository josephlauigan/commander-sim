//! The mana a draw loop's finish counts on (`combos::draw_finish`) from the lands it puts into play, above all those
//! that may be paid for with life ("As this land enters, you may pay 2 life. If you don't, it enters tapped."). Each is
//! asked once, by life alone: asking what it would let the player cast reads the loop's own options again for every land.

use sim_core::engine::turn;
use sim_core::ids::{CardId, PlayerId};
use sim_core::impls::combos;
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// Chulane (tapped), Intruder Alarm and Birds of Paradise out, Shrieking Drake in hand, and a library of `finisher` and
/// `lands`. The Birds make one mana for the finisher (they pay the Drake each round and have none to spare); the lands
/// have to make the rest
fn alarm_board(finisher: &str, lands: &[&str]) -> Game {
    let mut g = table(&["chulane-bant-value-combo", "seph", "sauron"]);
    let ch = perm(&mut g, P0, "Chulane, Teller of Tales");
    g.perm_mut(ch).tapped = true;
    perm(&mut g, P0, "Intruder Alarm");
    perm(&mut g, P0, "Birds of Paradise");
    hand(&mut g, P0, &["Shrieking Drake"]);
    let lib: Vec<CardId> = [finisher].iter().chain(lands).map(|n| card(&g, n)).collect();
    g.player_mut(P0).library = lib;
    g.player_mut(P0).life = 40;
    g
}

fn ready(g: &Game) -> bool {
    combos::ready_to_go(g, P0, combos::combo_index("Intruder Alarm + Shrieking Drake").unwrap())
}

#[test]
fn a_shock_land_of_the_library_pays_for_the_finisher_while_life_is_comfortable() {
    assert!(!ready(&alarm_board("Thassa's Oracle", &[])), "the Birds alone make one {{U}}");
    assert!(ready(&alarm_board("Thassa's Oracle", &["Island"])));
    let mut g = alarm_board("Thassa's Oracle", &["Hallowed Fountain"]);
    for (life, want) in [(40, true), (13, true), (12, false), (1, false)] {
        g.player_mut(P0).life = life;
        assert_eq!(ready(&g), want, "at {life} life");
    }
    g.player_mut(P0).life = 40;
    g.player_mut(P0).life_locked = true;
    assert!(!ready(&g), "life that can't change can't be paid");
}

#[test]
fn two_shock_lands_are_paid_for_out_of_one_life_total() {
    let mut g = alarm_board("Laboratory Maniac", &["Hallowed Fountain", "Breeding Pool"]);
    for (life, want) in [(15, true), (14, false)] {
        g.player_mut(P0).life = life;
        assert_eq!(ready(&g), want, "at {life} life");
    }
}

#[test]
fn spelunking_brings_a_shock_land_in_untapped_at_any_life() {
    let mut g = alarm_board("Thassa's Oracle", &["Hallowed Fountain"]);
    g.player_mut(P0).life = 5;
    assert!(!ready(&g));
    perm(&mut g, P0, "Spelunking");
    assert!(ready(&g), "untapped and nothing is paid");
}

#[test]
fn only_a_land_that_asks_for_life_is_paid_for() {
    for land in ["Glacial Fortress", "Azorius Chancery", "Flooded Strand"] {
        assert!(!ready(&alarm_board("Thassa's Oracle", &[land])), "{land} enters tapped, or counts as tapped");
    }
}

#[test]
fn an_opposing_thalia_leaves_a_basic_land_untapped() {
    for (land, want) in [("Island", true), ("Hallowed Fountain", false)] {
        let mut g = alarm_board("Thassa's Oracle", &[land]);
        perm(&mut g, P1, "Thalia, Heretic Cathar");
        assert_eq!(ready(&g), want, "{land}: only what Thalia taps stops the line");
    }
}

#[test]
fn a_land_that_asks_for_three_life_needs_one_life_more() {
    let mut g = alarm_board("Laboratory Maniac", &["Island", "The Black Gate"]);
    for (life, want) in [(14, true), (13, false)] {
        g.player_mut(P0).life = life;
        assert_eq!(ready(&g), want, "at {life} life");
    }
}

#[test]
fn the_ai_pays_for_the_shock_land_the_finish_needs_as_its_land_drop() {
    let mut g = alarm_board("Laboratory Maniac", &["Breeding Pool"]);
    perm(&mut g, P0, "Lightning Greaves"); // (the AI's options are read only for a board with an ability)
    let fountain = card(&g, "Hallowed Fountain");
    assert!(!ready(&g), "the Birds and the Breeding Pool: two mana of three");
    g.player_mut(P0).hand.push(fountain);
    assert!(ready(&g), "the shock land in hand is the third");
    g.player_mut(P0).hand.pop();
    turn::play_land_card(&mut g, P0, fountain, "plays").unwrap();
    assert_eq!(g.player(P0).life, 38, "paid for");
    assert!(ready(&g), "and the finish stands");
}
