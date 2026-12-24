//! Adversarial T3b (independent reviewer): scenarios built to break "compiled dies listeners look back across a wipe"
//! (`dsl::fire_inner`, `note_batch_death`, `Game::batch_dead_listeners`). Each test states the Oracle-correct result.
//! A failing test here is a finding; the passing ones are things checked and found clean.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, removal, stack, zones};
use sim_core::hooks::TrigAct;
use sim_core::ids::PermId;
use sim_core::state::Ctx;
use std::sync::Arc;

fn game() -> Game {
    let mut g = table(&["noctis_retired", "mikaeus", "molecule_man"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g.active = Some(P0);
    g
}

fn open(g: &mut Game) -> Option<u32> {
    g.batch += 1;
    let prev = g.cur_batch.replace(g.batch);
    g.resolving += 1;
    prev
}

fn close(g: &mut Game, prev: Option<u32>) {
    g.cur_batch = prev;
    g.resolving -= 1;
}

fn wipe(g: &mut Game, order: &[PermId]) {
    let prev = open(g);
    for &m in order {
        zones::die(g, m, "destroy").unwrap();
    }
    close(g, prev);
}

/// queued compiled triggers whose source is any of these
fn queued_any(g: &Game, srcs: &[PermId]) -> usize {
    g.trig_queue.iter().filter(|t| matches!(&t.act, TrigAct::Dsl { src, .. } if srcs.contains(src))).count()
}

fn queued(g: &Game, src: PermId) -> usize {
    queued_any(g, &[src])
}

fn settle(g: &mut Game) {
    stack::flush_triggers(g).unwrap();
    stack::settle_stack(g).unwrap();
}

/// every permanent ever created with this name (dead or alive)
fn all_named(g: &Game, name: &str) -> Vec<PermId> {
    (0..g.perms.len() as u32).map(PermId).filter(|&m| &*g.perm(m).name == name).collect()
}

// ----------------------------------------------------------------------------------------------------------------
// FINDING A: a listener with undying (Mikaeus) / persist returns INSIDE the wipe, so the returned one and the look-back
// of the dead one both see the later deaths. Rules: Butcher leaves with the tokens, sees 3 deaths (CR 603.10a); the
// returned Butcher is a new object that enters after the wipe and sees none of them.
// ----------------------------------------------------------------------------------------------------------------

#[test]
fn undying_listener_returning_mid_wipe_is_not_counted_twice() {
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    wipe(&mut g, &[butcher, a, b]);
    let all = all_named(&g, "Butcher of Malakir");
    let live: Vec<PermId> = all.iter().copied().filter(|&m| g.perm(m).on_bf).collect();
    println!("Butcher objects {all:?}, live {live:?}, triggers {}", queued_any(&g, &all));
    assert_eq!(live.len(), 1, "undying brought Butcher back inside the wipe (engine: die_rest, before the wipe ends)");
    assert_eq!(
        queued_any(&g, &all),
        3,
        "Butcher left with the two tokens: three dies triggers; the returned Butcher is a new object and sees none"
    );
}

#[test]
fn undying_listener_returning_mid_wipe_noble_life_gain() {
    // the same through resolved effects: Falkenrath Noble (Vampire, non-Human: gets undying from Mikaeus), P0 starts at 40
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let noble = perm(&mut g, P0, "Falkenrath Noble");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    let life0 = g.player(P0).life;
    let (opp1, opp2) = (g.player(P1).life, g.player(P2).life);
    wipe(&mut g, &[noble, a, b]);
    settle(&mut g);
    // each of the three deaths drains 1 once (Noble, a, b); Mikaeus himself survives
    let live = all_named(&g, "Falkenrath Noble").into_iter().filter(|&m| g.perm(m).on_bf).count();
    assert_eq!(
        live, 1,
        "undying brought the Noble back inside the wipe; the returned one drains for none of the three"
    );
    assert_eq!(g.player(P0).life - life0, 3, "P0 gains 3 (one per death)");
    // "target player": the AI re-picks the most threatening opponent for each trigger, and a drained opponent's threat falls
    // with its life (`values::threat`), so the three drains may be split between P1 and P2. Count what both lost.
    let (l1, l2) = (opp1 - g.player(P1).life, opp2 - g.player(P2).life);
    println!("P1 lost {l1}, P2 lost {l2}");
    assert_eq!(l1 + l2, 3, "the opponents lose 3 between them (one per death)");
}

// ----------------------------------------------------------------------------------------------------------------
// FINDING B: "each player sacrifices a creature" (Merciless Executioner, Fleshbag, Plaguecrafter, Accursed Marauder) is
// one simultaneous event (CR 701.21a); the engine sacrifices player by player with no batch, so a listener sacrificed by
// its controller misses what the other players sacrifice with it.
// ----------------------------------------------------------------------------------------------------------------

#[test]
#[ignore = "limit T3b-EACH-SAC (proposed, not accepted): each-player sacrifice is not a batch, so a listener sacrificed in it misses the others"]
fn each_player_sacrifices_is_one_event_a_listener_sacrificed_in_it_sees_the_other_sacrifices() {
    let mut g = game();
    let noble = perm(&mut g, P0, "Falkenrath Noble");
    token(&mut g, P1, 1);
    // P2 resolves Merciless Executioner: each player sacrifices a creature. P0's only creature is the Noble; P2's only
    // creature is the Executioner itself.
    g.active = Some(P2);
    let life0 = g.player(P0).life;
    let _ = perm(&mut g, P2, "Merciless Executioner");
    settle(&mut g);
    assert!(!g.perm(noble).on_bf, "P0 had to sacrifice its only creature");
    // Noble, P1's token and the Executioner all died at once: Noble drains for each (3 triggers, +3 life for P0)
    assert_eq!(g.player(P0).life - life0, 3, "Noble sees all three sacrifices (CR 603.10a)");
}

// ----------------------------------------------------------------------------------------------------------------
// FINDING C: state-based deaths of several creatures at once (toughness 0 after a non-wipe effect) are not a batch.
// ----------------------------------------------------------------------------------------------------------------

#[test]
#[ignore = "limit T3b-SBA (proposed, not accepted): state-based mass deaths outside a wipe are not a batch"]
fn two_creatures_dying_to_state_based_toughness_at_once_see_each_other() {
    let mut g = game();
    g.resolving += 1; // hold the triggers
    let noble = perm(&mut g, P0, "Falkenrath Noble");
    let t = token(&mut g, P0, 1);
    // the toughness drops to 0 for both at once (e.g. an "-X/-X until end of turn" effect that is not a wipe card)
    g.perm_mut(noble).eot_pt = (-9, -9);
    g.perm_mut(t).eot_pt = (-9, -9);
    sim_core::engine::life::check_state(&mut g).unwrap();
    g.resolving -= 1;
    assert!(!g.perm(noble).on_bf && !g.perm(t).on_bf);
    // they died together: Noble triggers for itself and for the token whichever the order
    assert_eq!(queued(&g, noble), 2, "Noble and the token died in the same state-based action");
}

// ----------------------------------------------------------------------------------------------------------------
// FINDING D (side effect): the dead listener's own "put a +1/+1 counter on ~" resolves against a permanent that is gone.
// ----------------------------------------------------------------------------------------------------------------

#[test]
fn a_dead_elenda_does_not_collect_counters_for_the_later_deaths() {
    let mut g = game();
    let elenda = perm(&mut g, P0, "Elenda, the Dusk Rose");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P1, 1));
    wipe(&mut g, &[elenda, a, b]);
    settle(&mut g);
    assert!(!g.perm(elenda).on_bf);
    assert_eq!(g.perm(elenda).plus, 0, "a permanent that is not on the battlefield cannot get counters");
}

#[test]
fn a_dead_elenda_does_not_wake_a_wildwood_scourge() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Wildwood Scourge"])[0];
    let _ = c;
    let scourge = perm(&mut g, P0, "Wildwood Scourge");
    let elenda = perm(&mut g, P0, "Elenda, the Dusk Rose");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P1, 1));
    let plus0 = g.perm(scourge).plus;
    wipe(&mut g, &[elenda, a, b]);
    settle(&mut g);
    assert_eq!(g.perm(scourge).plus, plus0, "counters put on a dead Elenda are not counters on a creature you control");
}

// ----------------------------------------------------------------------------------------------------------------
// clean checks through the REAL cast path (real wipe path, stack, resolution)
// ----------------------------------------------------------------------------------------------------------------

fn cast_wipe(g: &mut Game, p: PlayerId, name: &str) {
    lands(g, p, "Swamp", 8, false);
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn real_cast_damnation_and_toxic_deluge_treasures_do_not_depend_on_plunderer_position() {
    for name in ["Damnation", "Toxic Deluge"] {
        for first in [true, false] {
            let mut g = game();
            let mut pl = None;
            if first {
                pl = Some(perm(&mut g, P0, "Pitiless Plunderer"));
            }
            token(&mut g, P0, 1);
            token(&mut g, P0, 1);
            perm(&mut g, P0, "Llanowar Elves");
            token(&mut g, P1, 1);
            if !first {
                pl = Some(perm(&mut g, P0, "Pitiless Plunderer"));
            }
            let pl = pl.unwrap();
            // Toxic Deluge: pay 3 life for -3/-3 : every creature dies
            g.player_mut(P2).life = 40;
            cast_wipe(&mut g, P2, name);
            settle(&mut g);
            assert!(!g.perm(pl).on_bf, "{name} first={first}: Plunderer died");
            assert_eq!(g.player(P0).treasures, 3, "{name} first={first}: a Treasure for each of the other three");
        }
    }
}

#[test]
fn real_cast_grave_pact_and_dictate_make_each_other_player_sacrifice_per_creature() {
    for name in ["Grave Pact", "Dictate of Erebos"] {
        for first in [true, false] {
            let mut g = game();
            let mut pact = None;
            if first {
                pact = Some(perm(&mut g, P0, name));
            }
            token(&mut g, P0, 1);
            token(&mut g, P0, 1);
            if !first {
                pact = Some(perm(&mut g, P0, name));
            }
            // P1 and P2 each have 4 creatures that will be sacrificed one by one if the triggers fire; wipe is cast by P2
            for _ in 0..4 {
                token(&mut g, P1, 1);
            }
            let c = hand(&mut g, P2, &["Damnation"])[0];
            lands(&mut g, P2, "Swamp", 4, false);
            let _ = c;
            let pact = pact.unwrap();
            g.resolving += 1;
            removal::apply_wipe(&mut g, P2, "destroy", Some(c), &Ctx::default()).unwrap();
            g.resolving -= 1;
            // two P0 creature deaths: the enchantment is destroyed by Damnation? No (creatures only): it stays
            assert!(g.perm(pact).on_bf, "{name}: Damnation destroys creatures only");
            assert_eq!(queued(&g, pact), 2, "{name} first={first}: one per creature of P0 that died");
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------
// a copy of a listener (Clever Impersonator as Grave Pact)
// ----------------------------------------------------------------------------------------------------------------

#[test]
fn a_clone_that_copied_grave_pact_looks_back_like_grave_pact() {
    let mut g = game();
    let pact = perm(&mut g, P0, "Grave Pact");
    let before = g.player(P0).perms.clone();
    perm(&mut g, P0, "Clever Impersonator");
    let copy = *g.player(P0).perms.iter().find(|x| !before.contains(x)).expect("the copy entered");
    assert_eq!(&*g.perm(copy).name, "Grave Pact");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    wipe(&mut g, &[copy, a, b]);
    assert_eq!(queued(&g, copy), 2, "the copy is on the battlefield until the wipe kills it; it sees a and b");
    assert!(g.perm(pact).on_bf);
}

// ----------------------------------------------------------------------------------------------------------------
// state: stale entries, clone, Debug
// ----------------------------------------------------------------------------------------------------------------

#[test]
fn clone_of_the_game_keeps_the_list_and_a_clone_run_matches() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    let prev = open(&mut g);
    zones::die(&mut g, butcher, "destroy").unwrap();
    let mut h = g.clone();
    zones::die(&mut g, a, "destroy").unwrap();
    zones::die(&mut h, a, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), queued(&h, butcher));
    assert_eq!(g.batch_dead_listeners, h.batch_dead_listeners);
    zones::die(&mut g, b, "destroy").unwrap();
    close(&mut g, prev);
    assert_eq!(queued(&g, butcher), 3);
    assert!(format!("{:?}", g.batch_dead_listeners).len() > 2);
}

#[test]
fn a_listener_recorded_in_a_wipe_does_not_leak_into_the_next_wipe_even_with_no_dies_event_between() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let t = token(&mut g, P0, 1);
    wipe(&mut g, &[butcher, t]);
    // flush by hand WITHOUT any dies event (drain the queue), then a second wipe of other creatures
    g.trig_queue.clear();
    let (c, d) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    wipe(&mut g, &[c, d]);
    assert_eq!(queued(&g, butcher), 0, "the dead Butcher is not part of the second wipe");
}

#[test]
fn performance_a_wipe_of_many_tokens_with_six_dead_listeners_stays_quick() {
    let mut g = game();
    let mut order = vec![];
    for n in [
        "Grave Pact",
        "Dictate of Erebos",
        "Bastion of Remembrance",
        "Butcher of Malakir",
        "Pitiless Plunderer",
        "Falkenrath Noble",
    ] {
        order.push(perm(&mut g, P0, n));
    }
    let mut toks = 0;
    for _ in 0..80 {
        let spec = sim_core::engine::zones::Tokens { sick: false, ..sim_core::engine::zones::Tokens::new(1, 1) };
        if let Ok(v) = sim_core::engine::zones::make_tokens(&mut g, P0, spec) {
            order.extend(v);
            toks += 1;
        }
    }
    let t0 = std::time::Instant::now();
    wipe(&mut g, &order);
    let dt = t0.elapsed();
    println!("wipe of {} permanents ({toks} token batches): {dt:?}, queue {}", order.len(), g.trig_queue.len());
    assert!(dt.as_millis() < 3000, "{dt:?}");
}
