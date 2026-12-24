//! T3b (2026-12-11): compiled "dies" listeners look back across a wipe (CR 603.10a). A creature or enchantment with a
//! compiled non-self dies trigger that dies in a wipe still triggers for the creatures that die after it in the same wipe
//! (`dsl::fire_inner`, `Game::batch_dead_listeners`). Outside a wipe nothing changes.
//!
//! The differential half proves that: a dead listener's triggers are counted with the listener killed first and killed
//! last, outside a wipe, across wipes, and for whole seeded games (`seeded_games_digest`).

mod play_common;
use play_common::*;
use sim_core::dsl::model::Ability;
use sim_core::engine::{
    control::{Duration, gain_control},
    removal, stack, zones,
};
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

/// open a wipe by hand: its deaths are one batch and their triggers wait (as `removal::apply_wipe` does)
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

/// kill these in this order inside one new wipe, leaving its triggers on the queue
fn wipe(g: &mut Game, order: &[PermId]) -> Option<u32> {
    let prev = open(g);
    for &m in order {
        zones::die(g, m, "destroy").unwrap();
    }
    close(g, prev);
    prev
}

/// queued compiled triggers whose source is `src`
fn queued(g: &Game, src: PermId) -> usize {
    g.trig_queue.iter().filter(|t| matches!(&t.act, TrigAct::Dsl { src: s, .. } if *s == src)).count()
}

fn settle(g: &mut Game) {
    stack::flush_triggers(g).unwrap();
    stack::settle_stack(g).unwrap();
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

/// every card in the db with a compiled "dies" trigger that is not "when ~ dies", permanents only
fn listeners() -> Vec<String> {
    let mut v: Vec<String> = db()
        .iter()
        .filter(|d| d.perm)
        .filter(|d| {
            d.abilities.iter().any(|a| {
                matches!(a, Ability::Triggered { event, source, .. } if event == "dies" && source.as_deref() != Some("self"))
            })
        })
        .map(|d| d.name.to_string())
        .collect();
    v.sort();
    v
}

/// P0: the listener, two 1/1 tokens and Llanowar Elves; P1: two 1/1 tokens. Returns the listener and the kill order
/// with it first or last.
fn differential_board(g: &mut Game, name: &str, listener_first: bool) -> (PermId, Vec<PermId>) {
    let mut order = vec![];
    let l = if listener_first { Some(perm(g, P0, name)) } else { None };
    order.extend(l);
    order.push(token(g, P0, 1));
    order.push(token(g, P0, 1));
    order.push(perm(g, P0, "Llanowar Elves"));
    order.push(token(g, P1, 1));
    order.push(token(g, P1, 1));
    let l = l.unwrap_or_else(|| perm(g, P0, name));
    if !listener_first {
        order.push(l);
    }
    (l, order)
}

#[test]
fn the_census_has_at_least_the_21_listeners() {
    let l = listeners();
    for n in [
        "Butcher of Malakir",
        "Pitiless Plunderer",
        "Grave Pact",
        "Dictate of Erebos",
        "Falkenrath Noble",
        "Bastion of Remembrance",
        "The Meathook Massacre",
        "Sangromancer",
    ] {
        assert!(l.iter().any(|x| x == n), "{n} is a compiled dies listener");
    }
    assert!(l.len() >= 21, "the census of 21: {l:?}");
}

/// The core test: for every compiled dies listener in the db, the dead listener's triggers do not depend on where it
/// stands in the wipe's order (CR 603.10a: it sees every death of the wipe, before and after its own).
#[test]
fn every_listener_counts_the_same_whether_it_dies_first_or_last_in_a_wipe() {
    let mut table = vec![];
    for name in listeners() {
        let mut counts = [0usize; 2];
        for (i, first) in [true, false].into_iter().enumerate() {
            let mut g = game();
            let (l, order) = differential_board(&mut g, &name, first);
            wipe(&mut g, &order);
            counts[i] = queued(&g, l);
            assert!(!g.perm(l).on_bf, "{name} died in the wipe");
        }
        table.push(format!("{name:40} first={:2} last={:2}", counts[0], counts[1]));
        assert_eq!(counts[0], counts[1], "{name}: killed first {}, killed last {}", counts[0], counts[1]);
    }
    println!(
        "{}\n(compiled dies listeners: triggers queued from the dead listener, listener first / last)",
        table.join("\n")
    );
}

#[test]
fn butcher_triggers_once_for_each_creature_of_its_controller_that_died_in_the_wipe_first_or_last() {
    for first in [true, false] {
        let mut g = game();
        let (butcher, order) = differential_board(&mut g, "Butcher of Malakir", first);
        wipe(&mut g, &order);
        // P0's creatures: Butcher, two tokens, Llanowar Elves (P1's creatures do not count)
        assert_eq!(queued(&g, butcher), 4, "first={first}");
    }
}

#[test]
fn butcher_alone_triggers_exactly_once_for_its_own_death_in_a_wipe() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    wipe(&mut g, &[butcher]);
    assert_eq!(queued(&g, butcher), 1, "the dying push and the look-back list do not both add it");
    assert_eq!(g.batch_dead_listeners.len(), 1);
}

#[test]
fn plunderer_does_not_trigger_on_its_own_death_but_does_for_each_other_creature_in_a_wipe() {
    for first in [true, false] {
        let mut g = game();
        let (plunderer, order) = differential_board(&mut g, "Pitiless Plunderer", first);
        wipe(&mut g, &order);
        assert_eq!(queued(&g, plunderer), 3, "first={first}: two tokens and Elves, not itself, not P1's tokens");
        stack::flush_triggers(&mut g).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.player(P0).tokens_there().treasures, 3, "first={first}: a Treasure for each");
    }
}

#[test]
fn plunderer_and_an_enchantment_wipe_pay_out_after_the_wipe_ends() {
    // Austere Command-style (enchantments and creatures): the real wipe path, order chosen by the engine
    let mut g = game();
    perm(&mut g, P0, "Pitiless Plunderer");
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    token(&mut g, P1, 1);
    g.batch += 1;
    let prev = g.cur_batch.replace(g.batch);
    g.resolving += 1;
    removal::wipe_victim(&mut g, P2, "austere2", P0, None, &["ench", "cre"], None).unwrap();
    g.cur_batch = prev;
    g.resolving -= 1;
    settle(&mut g);
    assert_eq!(creatures(&g, P0), 0);
    assert_eq!(g.player(P0).tokens_there().treasures, 2, "two other creatures died with it");
}

#[test]
fn damnation_through_the_real_wipe_path_still_triggers_butcher_for_the_creatures_after_it() {
    for first in [true, false] {
        let mut g = game();
        let (butcher, _) = differential_board(&mut g, "Butcher of Malakir", first);
        let c = hand(&mut g, P2, &["Damnation"])[0];
        g.resolving += 1;
        removal::apply_wipe(&mut g, P2, "destroy", Some(c), &Ctx::default()).unwrap();
        g.resolving -= 1;
        assert!(!g.perm(butcher).on_bf);
        // Butcher, two tokens and Elves died: four triggers whatever the order
        assert_eq!(queued(&g, butcher), 4, "first={first}");
    }
}

#[test]
fn grave_pact_and_dictate_see_the_creatures_after_them_in_a_wipe() {
    for name in ["Grave Pact", "Dictate of Erebos"] {
        for first in [true, false] {
            let mut g = game();
            let (pact, order) = differential_board(&mut g, name, first);
            // an enchantment is not in `differential_board`'s creature order when first: it is, as the first entry
            wipe(&mut g, &order);
            // P0's creatures that died: two tokens and Elves (the enchantment itself is not a creature)
            assert_eq!(queued(&g, pact), 3, "{name} first={first}");
            assert!(g.batch_dead_listeners.iter().any(|&(_, x)| x == pact || !first), "{name} first={first}");
        }
    }
}

#[test]
fn a_recorded_listener_that_is_on_the_battlefield_again_is_not_added_as_a_dead_source() {
    // PermIds are never reused, so this cannot happen in play; the check is the guard that keeps one object from being
    // both a live and a dead source, pinned here by forcing the state
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    let prev = open(&mut g);
    zones::die(&mut g, butcher, "destroy").unwrap();
    let after_own = queued(&g, butcher);
    g.perm_mut(butcher).on_bf = true;
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), after_own, "a listener on the battlefield is not also a dead one");
    g.perm_mut(butcher).on_bf = false;
    zones::die(&mut g, b, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), after_own + 1, "off the battlefield again, it sees the next death of the wipe");
    close(&mut g, prev);
}

#[test]
fn a_wipe_that_includes_the_listener_and_only_the_listener_is_covered_by_the_dying_push_alone() {
    let mut g = game();
    let noble = perm(&mut g, P0, "Falkenrath Noble");
    wipe(&mut g, &[noble]);
    assert_eq!(queued(&g, noble), 1);
}

#[test]
fn only_listeners_are_recorded_not_every_dying_permanent() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let t = token(&mut g, P0, 1);
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let ench = perm(&mut g, P0, "Grave Pact");
    let ring = perm(&mut g, P0, "Sol Ring");
    wipe(&mut g, &[t, elves, ring, butcher, ench]);
    let recorded: Vec<PermId> = g.batch_dead_listeners.iter().map(|&(_, x)| x).collect();
    assert_eq!(recorded, vec![butcher, ench], "tokens, Elves and Sol Ring are not listeners");
    assert!(recorded.iter().all(|&x| !g.perm(x).on_bf), "every list entry is off the battlefield");
}

// ---------------------------------------------------------------------------- outside a wipe: unchanged

#[test]
fn outside_a_wipe_a_dead_listener_sees_nothing_more_and_nothing_is_recorded() {
    let mut g = game();
    g.resolving += 1; // hold the triggers, as in a wipe, but open none
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let t = token(&mut g, P0, 1);
    zones::die(&mut g, butcher, "destroy").unwrap();
    let after_own = queued(&g, butcher);
    assert_eq!(after_own, 1);
    zones::die(&mut g, t, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), after_own, "a token dying alone does not trigger the dead Butcher");
    assert!(g.batch_dead_listeners.is_empty(), "nothing is recorded outside a wipe");
    g.resolving -= 1;
}

#[test]
fn a_wipe_that_does_not_contain_the_listener_does_not_give_it_triggers() {
    let mut g = game();
    g.resolving += 1;
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    zones::die(&mut g, butcher, "sac").unwrap();
    let before = queued(&g, butcher);
    let a = token(&mut g, P0, 1);
    let b = token(&mut g, P1, 1);
    g.resolving -= 1;
    wipe(&mut g, &[a, b]);
    assert_eq!(queued(&g, butcher), before, "the wipe is a later event, the dead listener is not in it");
    assert!(g.batch_dead_listeners.is_empty());
}

#[test]
fn a_listener_that_leaves_by_another_route_does_not_see_a_later_wipe() {
    let mut g = game();
    let bounced = perm(&mut g, P0, "Pitiless Plunderer");
    let exiled = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    let b = token(&mut g, P0, 1);
    zones::bounce(&mut g, bounced).unwrap();
    zones::exile_perm(&mut g, exiled).unwrap();
    wipe(&mut g, &[a, b]);
    assert_eq!(queued(&g, bounced) + queued(&g, exiled), 0);
    assert!(g.batch_dead_listeners.is_empty());
    assert!(!g.perm(bounced).on_bf, "a returned Plunderer would be a new PermId");
}

#[test]
fn a_listener_that_died_in_one_wipe_does_not_see_a_later_wipe_in_the_same_turn() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    let b = token(&mut g, P0, 1); // made now: making a token between the wipes would flush the queue
    wipe(&mut g, &[butcher, a]);
    let after_first = queued(&g, butcher);
    assert_eq!(after_first, 2);
    wipe(&mut g, &[b]);
    assert_eq!(g.batch, 2, "two wipes, two batch numbers");
    assert_eq!(queued(&g, butcher), after_first, "the second wipe's death is not the first wipe's");
}

#[test]
fn nested_wipes_filter_by_their_own_number() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let (a, b, c) = (token(&mut g, P0, 1), token(&mut g, P0, 1), token(&mut g, P0, 1));
    g.resolving += 1; // an outside hold: a death with nothing held would flush the queue
    let outer = open(&mut g);
    zones::die(&mut g, butcher, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), 1);
    let inner = open(&mut g);
    zones::die(&mut g, a, "destroy").unwrap();
    close(&mut g, inner);
    assert_eq!(queued(&g, butcher), 1, "a death in the inner wipe is not the outer wipe's");
    zones::die(&mut g, b, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), 2, "back in the outer wipe, the later death is seen");
    close(&mut g, outer);
    zones::die(&mut g, c, "destroy").unwrap();
    assert_eq!(queued(&g, butcher), 2, "the first wipe is over");
    assert!(g.cur_batch.is_none());
    g.resolving -= 1;
}

#[test]
fn the_list_is_emptied_by_the_next_dies_event_outside_a_wipe() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    wipe(&mut g, &[butcher, a]);
    assert_eq!(g.batch_dead_listeners.len(), 1);
    let t = token(&mut g, P1, 1);
    zones::die(&mut g, t, "destroy").unwrap();
    assert!(g.batch_dead_listeners.is_empty());
}

// ---------------------------------------------------------------------------- who sees what

#[test]
fn a_stolen_listener_triggers_for_its_new_controller_only() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    assert!(gain_control(&mut g, P1, butcher, Duration::Permanent));
    let (mine, theirs) = (token(&mut g, P0, 1), token(&mut g, P1, 1));
    let other = token(&mut g, P2, 1);
    wipe(&mut g, &[butcher, mine, theirs, other]);
    let q: Vec<PlayerId> = g
        .trig_queue
        .iter()
        .filter_map(|t| match &t.act {
            TrigAct::Dsl { src, p, .. } if *src == butcher => Some(*p),
            _ => None,
        })
        .collect();
    assert_eq!(q, vec![P1, P1], "its own death and P1's token, both under P1; not P0's or P2's creature");
}

#[test]
fn teysa_doubles_the_dead_listeners_triggers() {
    if db().id("Teysa Karlov").is_none() {
        return;
    }
    let mut g = game();
    let teysa = perm(&mut g, P0, "Teysa Karlov");
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    wipe(&mut g, &[teysa, butcher, a]);
    assert_eq!(queued(&g, butcher), 6, "Teysa, Butcher and the token died: each triggers it twice");
}

#[test]
fn an_indestructible_creature_does_not_die_so_it_does_not_trigger() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let colossus = perm(&mut g, P0, "Darksteel Colossus");
    let a = token(&mut g, P0, 1);
    wipe(&mut g, &[butcher, colossus, a]);
    assert_eq!(queued(&g, butcher), 2, "Butcher and the token died, the indestructible Colossus did not");
    assert!(g.perm(colossus).on_bf);
}

#[test]
fn a_regeneration_shield_stops_the_death_so_nothing_triggers_for_it() {
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    let theirs = token(&mut g, P1, 1);
    g.player_mut(P1).regen_turn = Some(g.turn_stamp());
    wipe(&mut g, &[butcher, a, theirs]);
    assert!(g.perm(theirs).on_bf && g.perm(theirs).tapped, "regenerated, not dead");
    assert_eq!(queued(&g, butcher), 2, "Butcher and its token; P1's regenerated token is not P0's anyway");
    // a damnation-style wipe says it can't be regenerated: the same shield does nothing, and P0's own dead listener
    // still sees the death of P0's other creature
    let mut g = game();
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    g.player_mut(P0).regen_turn = Some(g.turn_stamp());
    g.noregen = true;
    wipe(&mut g, &[butcher, a]);
    g.noregen = false;
    assert_eq!(queued(&g, butcher), 2);
}

#[test]
fn a_commander_that_goes_to_the_command_zone_still_triggers_the_dead_listener() {
    let mut g = game();
    set_commander(&mut g, P0, "Falkenrath Noble");
    let noble = perm(&mut g, P0, "Falkenrath Noble");
    g.player_mut(P0).cmd_in_zone = false;
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    wipe(&mut g, &[butcher, noble]);
    assert_eq!(queued(&g, butcher), 2, "Butcher and the commander both died");
    assert!(g.player(P0).cmd_zone_of(card(&g, "Falkenrath Noble")) || !g.perm(noble).on_bf);
}

#[test]
fn rest_in_peace_means_nothing_dies_so_nothing_is_recorded_or_triggered() {
    let mut g = game();
    perm(&mut g, P1, "Rest in Peace");
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    let a = token(&mut g, P0, 1);
    wipe(&mut g, &[butcher, a]);
    assert_eq!(queued(&g, butcher), 0);
    assert!(g.batch_dead_listeners.is_empty());
}

#[test]
fn a_listener_with_its_abilities_off_gets_no_look_back_triggers() {
    // Butcher turned into an Elk (Kenrith's Transformation: `neutered`): the look-back adds nothing for the creatures
    // that die after it. (Its own death still fires as it did before T3b: the dying-permanent path ignores `neutered`,
    // like every live listener; reported as a noticed defect, not changed here.)
    for first in [true, false] {
        let mut g = game();
        let (butcher, order) = differential_board(&mut g, "Butcher of Malakir", first);
        g.perm_mut(butcher).neutered = true;
        wipe(&mut g, &order);
        let own_death_and_earlier = if first { 1 } else { 4 };
        assert_eq!(queued(&g, butcher), own_death_and_earlier, "first={first}");
    }
}

#[test]
fn doubling_season_and_panharmonicon_do_not_change_how_many_dies_triggers_there_are() {
    let mut base = None;
    for extra in [None, Some("Panharmonicon"), Some("Doubling Season")] {
        let mut g = game();
        if let Some(e) = extra {
            perm(&mut g, P0, e);
        }
        let (plunderer, order) = differential_board(&mut g, "Pitiless Plunderer", true);
        let order: Vec<PermId> = order;
        wipe(&mut g, &order);
        let n = queued(&g, plunderer);
        match base {
            None => base = Some(n),
            Some(b) => assert_eq!(n, b, "{extra:?}: the number of triggers is the same"),
        }
        settle(&mut g);
        if extra == Some("Doubling Season") {
            assert!(
                g.player(P0).tokens_there().treasures >= 3,
                "Doubling Season only adds to the Treasures the triggers make"
            );
        } else {
            assert_eq!(g.player(P0).tokens_there().treasures, 3);
        }
    }
}

#[test]
fn triggers_of_dead_listeners_go_on_the_stack_in_apnap_order_and_a_person_orders_their_own() {
    let mut g = game();
    // P0 is active. Each of P0, P1 and P2 has a dead Falkenrath Noble (any creature) and a dead Grave Pact
    let mut order = vec![];
    for p in [P1, P2, P0] {
        order.push(perm(&mut g, p, "Falkenrath Noble"));
        order.push(perm(&mut g, p, "Grave Pact"));
    }
    order.push(token(&mut g, P2, 1));
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(json!({"do": "pass"}))
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    wipe(&mut g, &order);
    let apnap: Vec<PlayerId> = stack::apnap(&g, g.trig_queue.clone()).iter().map(|t| t.controller).collect();
    let mut seen = vec![];
    for q in &apnap {
        if seen.last() != Some(q) {
            seen.push(*q);
        }
    }
    assert_eq!(seen, vec![P0, P1, P2], "active player first, then turn order: {apnap:?}");
    let before = h.asked().len();
    settle(&mut g);
    let asked: Vec<_> =
        h.asked()[before..].iter().filter(|r| r.prompt.contains("which resolves first")).cloned().collect();
    assert!(!asked.is_empty(), "the person orders their own simultaneous triggers");
    assert!(asked.iter().all(|r| r.choices.iter().any(|c| c.contains("Grave Pact") || c.contains("Falkenrath Noble"))));
}

// ---------------------------------------------------------------------------- the differential on whole games

/// Whole seeded games of ordinary pods (no compiled dies listener can die in a wipe in them) must be bit-identical to
/// the T3a tip: the log, the final state, the RNG. Set `T3B_DIGESTS=write:<file>` on the T3a tip and
/// `T3B_DIGESTS=compare:<file>` on T3b; without it the digests are only printed. The last pod holds JD's listeners
/// and is printed, not compared.
#[test]
fn seeded_games_digest() {
    fn fnv(h: &mut u64, s: &str) {
        for b in s.bytes() {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let pods: Vec<(&str, Vec<&str>, bool)> = vec![
        ("t1", sim_core::testkit::tier("t1").into_iter().take(4).collect(), true),
        ("t2", sim_core::testkit::tier("t2").into_iter().take(4).collect(), true),
        ("mine-ordinary", vec!["jin_gitaxias", "captain_sisay", "scion_dragons_retired", "tymna_esior"], true),
        (
            "listeners",
            vec!["noctis_retired", "mikaeus", "yawgmoth-mono-black-aristocrats", "korvold-jund-sacrifice"],
            false,
        ),
    ];
    let mut lines = vec![];
    for (name, keys, ordinary) in &pods {
        for seed in [500_001u64, 500_002] {
            let g = sim_core::testkit::play(keys, seed, true);
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            for l in g.log.as_ref().unwrap() {
                fnv(&mut h, l);
            }
            for l in parity_fingerprint(&g) {
                fnv(&mut h, &l);
            }
            fnv(&mut h, &format!("{:?} round={} work={} winner={:?}", g.rng, g.round, g.work, g.winner));
            println!(
                "  ({name} {seed}: {} log lines, {} rounds, {} engine steps, winner {:?})",
                g.log.as_ref().unwrap().len(),
                g.round,
                g.work,
                g.winner
            );
            lines.push(format!("{name} {seed} {} {h:016x}", if *ordinary { "ordinary" } else { "informational" }));
        }
    }
    let text = lines.join("\n");
    println!("{text}");
    match std::env::var("T3B_DIGESTS") {
        Ok(v) if v.starts_with("write:") => std::fs::write(&v[6..], format!("{text}\n")).unwrap(),
        Ok(v) if v.starts_with("compare:") => {
            let base = std::fs::read_to_string(&v[8..]).unwrap();
            let base: Vec<&str> = base.lines().collect();
            for (a, b) in lines.iter().zip(base.iter()) {
                if a.contains(" ordinary ") {
                    assert_eq!(a, b, "an ordinary game changed");
                } else if a != b {
                    println!("INFORMATIONAL DIFFERENCE (a pod with listeners): {b} -> {a}");
                }
            }
            assert_eq!(lines.len(), base.len());
        }
        _ => {}
    }
}

fn parity_fingerprint(g: &Game) -> Vec<String> {
    let mut out = vec![];
    for pl in &g.players {
        let names = |v: &[sim_core::ids::CardId]| {
            let mut n: Vec<String> = v.iter().map(|&c| g.db.get(c).name.to_string()).collect();
            n.sort();
            n
        };
        out.push(format!("P{} alive={} life={} poison={}", pl.id.index(), pl.alive, pl.life, pl.poison));
        out.push(format!("hand={:?} gy={:?} exile={:?}", names(&pl.hand), names(&pl.gy), names(&pl.exile)));
        out.push(format!("library={}:{:?}", pl.library.len(), names(&pl.library)));
        let mut perms: Vec<String> = pl
            .lands
            .iter()
            .chain(pl.perms.iter())
            .map(|&m| format!("{} {} {}/{}", g.perm(m).name, g.perm(m).tapped, g.perm(m).pow, g.perm(m).tgh))
            .collect();
        perms.sort();
        out.push(format!("perms={perms:?}"));
    }
    out
}

/// the differential on ordinary death scenarios: the same full-state fingerprint with the wipe machinery idle
#[test]
fn ordinary_deaths_leave_the_same_state_with_or_without_the_listener_list() {
    // the list is only ever read inside a wipe: no wipe, no list, every outcome is the dying-push path as before
    let mut g = game();
    let n = perm(&mut g, P0, "Falkenrath Noble");
    let b = perm(&mut g, P0, "Butcher of Malakir");
    let (t0, t1) = (token(&mut g, P0, 1), token(&mut g, P1, 1));
    for m in [t0, b, t1, n] {
        zones::die(&mut g, m, "destroy").unwrap();
        settle(&mut g);
        assert!(g.batch_dead_listeners.is_empty());
    }
    assert_eq!(g.player(P0).life, 40 + 3 + 1, "Noble: its own death and P0's token, then the others it saw");
}

#[test]
fn apply_wipe_real_path_matches_the_by_hand_wipe() {
    for first in [true, false] {
        let mut g = game();
        let (butcher, _) = differential_board(&mut g, "Butcher of Malakir", first);
        g.resolving += 1;
        removal::apply_wipe(&mut g, P2, "destroy", None, &Ctx::default()).unwrap();
        g.resolving -= 1;
        assert_eq!(queued(&g, butcher), 4, "first={first}: Butcher, two tokens and Elves");
    }
}

// ---------------------------------------------------------------------------- a listener that returns inside the wipe

/// every permanent ever created with this name (dead or alive)
fn all_named(g: &Game, name: &str) -> Vec<PermId> {
    (0..g.perms.len() as u32).map(PermId).filter(|&m| &*g.perm(m).name == name).collect()
}

#[test]
fn an_undying_listener_that_returns_inside_the_wipe_sees_the_wipe_once_wherever_it_dies_in_the_order() {
    // Butcher with undying (Mikaeus) and two tokens die together: the dead Butcher looks back at all three deaths (CR 603.10a);
    // the Butcher that comes back is a new object that enters after the wipe and sees none of them
    for pos in 0..3 {
        let mut g = game();
        perm(&mut g, P0, "Mikaeus, the Unhallowed");
        let butcher = perm(&mut g, P0, "Butcher of Malakir");
        let mut order = vec![token(&mut g, P0, 1), token(&mut g, P0, 1)];
        order.insert(pos, butcher);
        wipe(&mut g, &order);
        let all = all_named(&g, "Butcher of Malakir");
        assert_eq!(all.iter().filter(|&&m| g.perm(m).on_bf).count(), 1, "pos={pos}: undying returned it in the wipe");
        let n: usize = all.iter().map(|&m| queued(&g, m)).sum();
        assert_eq!(n, 3, "pos={pos}: one trigger per death, none for the returned object");
    }
}

#[test]
fn a_listener_that_returned_in_an_earlier_wipe_sees_a_later_wipe() {
    // the returned Butcher is on the battlefield before the second wipe begins, so it sees that wipe's deaths
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let butcher = perm(&mut g, P0, "Butcher of Malakir");
    wipe(&mut g, &[butcher]);
    let back: Vec<PermId> = all_named(&g, "Butcher of Malakir").into_iter().filter(|&m| g.perm(m).on_bf).collect();
    assert_eq!(back.len(), 1);
    g.trig_queue.clear();
    let (c, d) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    wipe(&mut g, &[c, d]);
    assert_eq!(queued(&g, back[0]), 2, "it was not created inside the second wipe");
}

// ---------------------------------------------------------------------------- wipes opened by a trigger

/// The Meathook Massacre's enters trigger and Sunblast Angel's resolve at `resolving` 0 (a trigger holds nothing), so the
/// wipe must hold it itself: no trigger of the first deaths resolves before the rest of the batch has died (CR 603.3,
/// 603.10a). P0 owns the Pact and a doomed token; P1 has a doomed token and a creature that lives. By the rules the
/// Pact's controller's token and P1's token die together, so P1's only creature left is the one that lives, and the
/// Pact makes P1 sacrifice it. If the trigger resolved between the deaths, P1 would sacrifice its doomed token instead.
#[test]
fn meathook_wipe_holds_the_trigger_queue_until_the_whole_batch_has_died() {
    let mut g = game();
    perm(&mut g, P0, "Grave Pact");
    let mine = token(&mut g, P0, 1);
    let doomed = token(&mut g, P1, 1);
    let lives = token(&mut g, P1, 6);
    let (life0, opp0, opp2) = (g.player(P0).life, g.player(P1).life, g.player(P2).life);
    let c = take(&mut g, P0, "The Meathook Massacre");
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, x: 2, ..Default::default() }).unwrap();
    settle(&mut g);
    assert!(!g.perm(mine).on_bf && !g.perm(doomed).on_bf, "-2/-2 kills both 1/1 tokens");
    assert_eq!(g.resolving, 0, "the hold is released");
    assert!(!g.perm(lives).on_bf, "Grave Pact: P1 had only the surviving creature left when the trigger resolved");
    // Meathook: P0's token died (each opponent loses 1), P1's token and then P1's sacrificed creature died (P0 gains 2)
    assert_eq!(g.player(P0).life - life0, 2);
    assert_eq!(opp0 - g.player(P1).life, 1);
    assert_eq!(opp2 - g.player(P2).life, 1);
}

#[test]
fn sunblast_angel_wipe_holds_the_trigger_queue_until_the_whole_batch_has_died() {
    let mut g = game();
    perm(&mut g, P0, "Grave Pact");
    let mine = token(&mut g, P0, 1);
    let doomed = token(&mut g, P1, 1);
    let lives = token(&mut g, P1, 6);
    g.perm_mut(mine).tapped = true;
    g.perm_mut(doomed).tapped = true;
    perm(&mut g, P0, "Sunblast Angel");
    settle(&mut g);
    assert!(!g.perm(mine).on_bf && !g.perm(doomed).on_bf, "both tapped tokens were destroyed");
    assert_eq!(g.resolving, 0, "the hold is released");
    assert!(!g.perm(lives).on_bf, "Grave Pact: P1 had only the untapped creature left when the trigger resolved");
}
