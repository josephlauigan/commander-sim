//! Repairs after the fifth shared-deck review: the Finale's reading, Containment Priest and creature lands, and the
//! rest of the round by item.

use sim_core::engine::{life, stack, turn};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KIN: &str = "kinnan-bonder-mana-combo";
const KR: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";
const EDGAR: &str = "edgar-markov-mardu-vampires";
const MARWYN: &str = "marwyn-mono-green-elves";

fn seats(keys: &[&str]) -> Game {
    let mut g = table(keys);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..keys.len() {
        g.player_mut(PlayerId(q as u8)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn body(g: &mut Game, who: PlayerId, p: i32, t: i32) -> PermId {
    let m = token(g, who, p.max(1));
    g.perm_mut(m).pow = p;
    g.perm_mut(m).tgh = t;
    m
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

// ------------------------------------------------------------------ a creature land under Containment Priest

/// Dryad Arbor is a creature that wasn't cast however it comes: played or fetched, it is exiled, and nothing that
/// watches lands entering sees it
#[test]
fn a_creature_land_never_enters_past_the_priest() {
    for (priest, fetched) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut g = seats(&[MARWYN, KR]);
        perm(&mut g, P, "Rampaging Baloths");
        if priest {
            perm(&mut g, Q, "Containment Priest");
        }
        settle(&mut g);
        let before = creatures(&g, P);
        let arbor = card(&g, "Dryad Arbor");
        if fetched {
            g.player_mut(P).library = vec![arbor];
            let c = hand(&mut g, P, &["Windswept Heath"])[0];
            turn::play_land_card(&mut g, P, c, "hand").unwrap();
        } else {
            let c = hand(&mut g, P, &["Dryad Arbor"])[0];
            turn::play_land_card(&mut g, P, c, "hand").unwrap();
        }
        settle(&mut g);
        let there = g.player(P).lands.iter().filter(|&&l| g.perm(l).card() == arbor).count();
        assert_eq!(there, usize::from(!priest), "priest {priest} fetched {fetched}: {:?}", g.log);
        assert_eq!(g.player(P).exile.contains(&arbor), priest, "{:?}", g.log);
        // Baloths: a 4/4 for each land that entered (the Heath, and the Arbor where it got in)
        let entered = usize::from(fetched) + usize::from(!priest);
        assert_eq!(creatures(&g, P), before + entered, "priest {priest} fetched {fetched}: {:?}", g.log);
        assert_eq!(g.player(P).lands_played, 1);
    }
}

// ------------------------------------------------------------------ the Finale's reading

const THRASIOS_LINE: &str = "Thrasios (draw";

/// Kinnan, Basalt and Thrasios out, both creatures tapped, Finale in hand
fn finale_board() -> Game {
    let mut g = seats(&[KIN, KR, KRENKO, EDGAR]);
    for n in ["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
        g.perm_mut(m).tapped = n.contains(',');
    }
    lands(&mut g, P, "Forest", 2, false);
    hand(&mut g, P, &["Finale of Devastation"]);
    g.player_mut(P).library = vec![card(&g, "Wastes"); 10];
    for q in [Q, R, S] {
        g.player_mut(q).life = 900;
    }
    g
}

fn taken(g: &Game) -> Vec<PlayerId> {
    let i = combos::combo_index(THRASIOS_LINE).unwrap();
    if combos::ready_to_go(g, P, i) { combos::all()[i].takes.unwrap()(g, P).who } else { vec![] }
}

/// menace: one creature cannot block it, so it gets past a lone blocker
#[test]
fn one_blocker_does_not_stop_a_menace_attacker() {
    let mut g = finale_board();
    let a = body(&mut g, P, 1, 1);
    g.perm_mut(a).eot_kw.push("menace");
    body(&mut g, P, 1, 1);
    body(&mut g, R, 2, 2);
    g.player_mut(S).life = 5000;
    let mut who = taken(&g);
    who.sort_by_key(|q| q.0);
    assert_eq!(who, vec![Q, R], "{:?}", g.log);
}

/// the flying of a creature card is read as the creature will have it
#[test]
fn the_found_creature_flies_over_a_ground_blocker() {
    let mut g = finale_board();
    let birds = card(&g, "Birds of Paradise");
    g.player_mut(P).library.push(birds);
    body(&mut g, Q, 2, 2);
    g.player_mut(R).life = 5000;
    g.player_mut(S).life = 5000;
    assert_eq!(taken(&g), vec![Q], "{:?}", g.log);
}

// ------------------------------------------------------------------ W1: attackers to spare

/// the walker takes what kills it and no more; the rest stays on the player
#[test]
fn a_walker_gets_no_attacker_it_can_do_without() {
    for (powers, loyalty, sent) in [(&[1, 2, 4][..], 5, &[1, 4][..]), (&[2, 3], 3, &[3]), (&[1, 1, 5], 5, &[5])] {
        let mut g = seats(&["arzakon", KR]);
        let w = perm(&mut g, Q, "Karn, the Great Creator");
        g.perm_mut(w).loyalty = Some(loyalty);
        let atk: Vec<PermId> = powers.iter().map(|&p| body(&mut g, P, p, p)).collect();
        let mut got: Vec<i32> = sim_core::engine::combat::walker_attacks(&g, P, &atk, Q, &[])
            .iter()
            .map(|x| g.perm(x.0).pow)
            .collect();
        got.sort_unstable();
        assert_eq!(got, sent, "{powers:?} at {loyalty}");
    }
}

/// of the attackers one player can't block, only as many as kill it are kept from the others
#[test]
fn a_certain_kill_holds_back_no_more_than_it_needs() {
    let mut g = seats(&["arzakon", KR, KRENKO]);
    g.player_mut(Q).life = 3;
    g.player_mut(R).life = 3;
    let atk: Vec<PermId> = (0..2).map(|_| body(&mut g, P, 3, 3)).collect();
    let split = sim_core::engine::combat::split_attack(&g, P, Q, &atk, &[]);
    let at = |q| split.iter().find(|x| x.0 == q).map_or(0, |x| x.1.len());
    assert_eq!((at(Q), at(R)), (1, 1), "{split:?}");
}

// ------------------------------------------------------------------ mandatory loops run until a player is out

/// every drain with every feeder, started by a life gain and by a life loss: nothing cuts the loop short
#[test]
fn a_drain_and_a_feeder_run_until_the_opponents_are_out() {
    for drain in sim_core::impls::t4::DRAINERS {
        for feeder in sim_core::impls::t4::FEEDERS {
            for by_loss in [false, true] {
                let mut g = seats(&[MARWYN, KR]);
                perm(&mut g, P, drain);
                perm(&mut g, P, feeder);
                settle(&mut g);
                if by_loss {
                    life::lose_life(&mut g, Q, 1, Some(P), "burn", None).unwrap();
                } else {
                    life::gain(&mut g, P, 1).unwrap();
                }
                settle(&mut g);
                assert!(!g.player(Q).alive, "{drain} + {feeder} (loss {by_loss}): Q at {}", g.player(Q).life);
            }
        }
    }
}
