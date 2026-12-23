//! Repairs after the third review of the Vivi list's branch.

use sim_core::ai::guards;
use sim_core::engine::{life, stack, turn, zones};
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
use sim_core::tag::Tag;
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

/// P plays deck `key` in main 1 against two others, all hands empty
fn seat3(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
    }
    g
}

fn fill(g: &mut Game, p: PlayerId, name: &str, n: usize) {
    g.player_mut(p).library = vec![card(g, name); n];
}

fn tags_of(g: &Game, name: &str) -> (Option<String>, Option<String>) {
    let d = g.db.get(card(g, name));
    (d.tags.str(Tag::Rem).map(str::to_string), d.tags.str(Tag::Tgt).map(str::to_string))
}

// ================================================================== 2. Eldrazi Confluence's tags
#[test]
fn a_tag_an_override_writes_is_not_replaced_by_the_one_its_abilities_suggest() {
    let g = table(&["cloud", "yshtola"]);
    assert_eq!(tags_of(&g, "Eldrazi Confluence"), (Some("shrink3".into()), Some("c".into())));
}

// ================================================================== 5 and 10. the cards a library must keep
#[test]
fn the_reserve_is_what_the_next_draws_need() {
    let reserve = |board: &[(PlayerId, &str)]| {
        let mut g = seat3("arzakon");
        for &(p, name) in board {
            perm(&mut g, p, name);
        }
        guards::library_reserve(&g, P)
    };
    assert_eq!(reserve(&[]), 1, "the draw step");
    assert_eq!(reserve(&[(Q, "Howling Mine")]), 2);
    assert_eq!(reserve(&[(P, "Phyrexian Arena")]), 2);
    assert_eq!(reserve(&[(P, "Necropotence")]), 0);
    assert_eq!(reserve(&[(P, "Solitary Confinement")]), 0);
    assert_eq!(reserve(&[(P, "Necropotence"), (Q, "Howling Mine")]), 0, "a skipped step has no Howling Mine");
    assert_eq!(reserve(&[(P, "Platinum Angel"), (Q, "Howling Mine")]), 0);
    assert_eq!(reserve(&[(P, "Laboratory Maniac")]), 0);
}

#[test]
fn a_skipped_draw_step_has_no_howling_mine_draw() {
    for (board, drawn) in [(None, 2), (Some("Necropotence"), 0)] {
        let mut g = seat3("arzakon");
        perm(&mut g, Q, "Howling Mine");
        if let Some(b) = board {
            perm(&mut g, P, b);
        }
        fill(&mut g, P, "Island", 20);
        g.player_mut(P).lands_played = 1;
        g.player_mut(P).life = 1; // Necropotence's own cards cost life: none are taken
        turn::take_turn(&mut g, P).unwrap();
        assert_eq!(20 - g.player(P).library.len(), drawn, "{board:?}");
    }
}

#[test]
fn a_draw_from_an_empty_library_still_takes_out_a_player_who_can_lose() {
    let mut g = seat3("arzakon");
    g.player_mut(P).library.clear();
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(P).alive);
}

// ================================================================== 15. a person's last life
#[test]
fn the_ai_at_one_life_keeps_its_last_life() {
    let mut g = seat3("arzakon");
    g.player_mut(P).life = 1;
    let c = hand(&mut g, P, &["Force of Will", "Ponder"])[0];
    let spell = card(&g, "Serra Angel");
    assert!(!stack::pay_counter(&mut g, P, c, Some(spell)).unwrap());
    assert_eq!(g.player(P).life, 1);
}
