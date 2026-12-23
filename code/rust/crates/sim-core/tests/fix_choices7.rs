//! Repairs for the fifth review of the card choices (adv_fix_choices6.rs). Oracle source:
//! code/data/scryfall_cache.json.

use sim_core::impls::combos;
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";

fn game_of(keys: &[&str], seed: u64) -> Game {
    let mut g = table_with(keys, seed, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

// ------------------------------------------------------------------ speed: the name-to-lines table
/// the gate `plan_lines` and `offer` used: does any piece name of the line sit in p's hand or on p's battlefield
fn old_gate(g: &Game, p: PlayerId, i: usize) -> bool {
    let pl = g.player(p);
    let out = pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd);
    let held: Vec<&str> = pl.hand.iter().copied().chain(out).map(|c| &*g.db.get(c).name).collect();
    combos::all()[i].groups.iter().any(|grp| grp.iter().any(|n| held.contains(n)))
}

/// on every deck, over boards holding random halves of its lines' pieces, the table offers what the old test offered
#[test]
fn the_piece_table_gates_the_lines_as_the_name_test_did() {
    let (mut boards, mut touched, mut offered) = (0, 0, 0);
    for d in decks() {
        for seed in 1..9u64 {
            let mut g = game_of(&[&d.key, KRAUM], seed);
            for i in combos::deck_combos(&g, P) {
                for grp in combos::all()[i].groups {
                    for name in grp.iter().filter(|n| d.cards.iter().any(|c| &**c == **n)) {
                        let c = card(&g, name);
                        match g.rng.below(seed.min(5) + 3) {
                            0 => {
                                hand(&mut g, P, &[name]);
                            }
                            1..=4 if g.db.get(c).perm => {
                                let m = perm(&mut g, P, name);
                                g.perm_mut(m).sick = false;
                                g.perm_mut(m).phased = g.rng.below(8) == 0;
                            }
                            _ => {}
                        }
                    }
                }
            }
            lands(&mut g, P, "Command Tower", 12, false);
            let t = combos::touched_lines(&g, P);
            for (i, &x) in t.iter().enumerate() {
                assert_eq!(x, old_gate(&g, P, i), "{} seed {seed}, {}", d.key, combos::all()[i].name);
                touched += usize::from(x);
            }
            for (i, _) in combos::plan_lines(&g, P, false) {
                let c = combos::all()[i];
                assert!(old_gate(&g, P, i) || !c.steps.is_empty() && (c.ready)(&g, P).0, "{} {}", d.key, c.name);
                offered += 1;
            }
            boards += 1;
        }
    }
    assert!(boards > 400 && touched > 400 && offered > 30, "{boards} {touched} {offered}");
}
