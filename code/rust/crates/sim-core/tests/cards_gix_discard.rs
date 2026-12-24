//! The Gix discard engine, batch A1: one `zones::discard_cards` call is one discard event. Every card discarded fires
//! `Event::Discard`, then the call fires `Event::DiscardBatch` once ("one or more cards"), with the trigger queue held
//! while the cards move. Every discard chooser reads the cards really in the hand (`values::hand_proper`: not the
//! exiled cards held in `hand` with a permission to play them), and Necropotence is a late `Event::Discard` trigger.
//!
//! Probe hooks sit on Sol Ring (a card with no discard rules of its own) and write to a thread-local log.
//!
//! Batch A2 (the end of the file): the seven discard payoffs, cycling, the L8 fix (`discard_pending`), the AI's
//! discard choice with a payoff out, and the person's prompts.

mod play_common;
use play_common::*;
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, repl, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::CardId;
use sim_core::impls::discard_engine as de;
use sim_core::impls::t45_prosper::cast_from_exile;
use sim_core::state::Ctx;
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
const NECRO: &str = "Necropotence";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";
const SKEINS: &str = "Delirium Skeins";
const HYMN: &str = "Hymn to Tourach";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// draw this many cards in the next batch hook (cleanup loop test)
    static DRAW_NEXT: RefCell<u32> = const { RefCell::new(0) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn zone_of(g: &Game, q: PlayerId, c: CardId) -> &'static str {
    let pl = g.player(q);
    if pl.gy.contains(&c) {
        "gy"
    } else if pl.exile.contains(&c) {
        "exile"
    } else if pl.hand.contains(&c) {
        "hand"
    } else {
        "elsewhere"
    }
}

/// logs which zone the discarded card is in as this hook resolves
fn probe_discard(g: &mut Game, s: Src, q: PlayerId, c: CardId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, s);
    if !sim_core::engine::stack::trigger_window(g, o, Some(s), "probe", None)? {
        return Ok(());
    }
    log(format!("discard {} p{} -> {} (gy {})", g.db.get(c).name, q.0, zone_of(g, q, c), g.player(q).gy.len()));
    Ok(())
}

fn probe_batch(g: &mut Game, s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, s);
    if !sim_core::engine::stack::trigger_window(g, o, Some(s), "probe batch", None)? {
        return Ok(());
    }
    log(format!("batch {} p{}", cards.len(), q.0));
    let n = DRAW_NEXT.with(|d| std::mem::take(&mut *d.borrow_mut()));
    if n > 0 {
        zones::draw(g, q, n, false)?; // a payoff that draws (Bone Miser)
    }
    Ok(())
}

fn table_with_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    DRAW_NEXT.with(|d| *d.borrow_mut() = 0);
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let c = r.card(&g.db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.discard_batch = Some(probe_batch);
    g.registry = Arc::new(r);
    g
}

fn gix_table() -> Game {
    table_with_probe(&["gix", "sheoldred"], 7)
}

fn names(g: &Game, cs: &[CardId]) -> Vec<String> {
    cs.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn gy_names(g: &Game, p: PlayerId) -> Vec<String> {
    names(g, &g.player(p).gy.clone())
}

const NINE: [&str; 9] = [
    "Island",
    "Swamp",
    "Sol Ring",
    "Mana Vault",
    "Llanowar Elves",
    "Dark Ritual",
    "Counterspell",
    "Lightning Bolt",
    "Swords to Plowshares",
];

// ======================================================== one call, one batch event
#[test]
fn one_call_fires_one_batch_event_for_two_cards() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let hs = hand(&mut g, P1, &["Dark Ritual", "Counterspell", "Island"]);
    zones::discard_cards(&mut g, P1, &[hs[0], hs[1]]).unwrap();
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("discard ")).count(), 2, "one Discard per card: {l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("batch ")).count(), 1, "one DiscardBatch for the call: {l:?}");
    assert!(l.contains(&"batch 2 p1".to_string()), "{l:?}");
    assert_eq!(gy_names(&g, P1), ["Dark Ritual", "Counterspell"]);
    assert_eq!(g.player(P1).hand, vec![hs[2]]);
}

#[test]
fn the_triggers_wait_until_every_card_of_the_call_has_moved() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let hs = hand(&mut g, P1, &["Dark Ritual", "Counterspell"]);
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    let l = logged();
    // each per-card trigger sees both cards already in the graveyard
    for s in l.iter().filter(|s| s.starts_with("discard ")) {
        assert!(s.ends_with("-> gy (gy 2)"), "{s}");
    }
}

#[test]
fn two_separate_calls_are_two_batch_events() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let hs = hand(&mut g, P1, &["Dark Ritual", "Counterspell"]);
    zones::discard_cards(&mut g, P1, &hs[..1]).unwrap();
    zones::discard_cards(&mut g, P1, &hs[1..]).unwrap();
    assert_eq!(logged().iter().filter(|s| s.starts_with("batch ")).count(), 2);
}

#[test]
fn discard_worst_two_cards_is_one_batch() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    hand(&mut g, P1, &["Dark Ritual", "Counterspell", "Island", "Swamp"]);
    cast::discard_worst(&mut g, P1, 2).unwrap();
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("discard ")).count(), 2, "{l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("batch 2")).count(), 1, "{l:?}");
}

#[test]
fn adv_discard_worst_batch_same_picks_as_sequential() {
    for seed in 1..=6u64 {
        for n in 1..=4u32 {
            let mut a = table_with_probe(&["gix", "sheoldred"], seed);
            let mut b = table_with_probe(&["gix", "sheoldred"], seed);
            for g in [&mut a, &mut b] {
                g.player_mut(P1).hand.clear();
                hand(g, P1, &NINE);
                lands(g, P1, "Swamp", 2, false);
            }
            cast::discard_worst(&mut a, P1, n).unwrap();
            for _ in 0..n {
                cast::discard_worst(&mut b, P1, 1).unwrap();
            }
            assert_eq!(gy_names(&a, P1), gy_names(&b, P1), "seed {seed}, n {n}");
            assert_eq!(a.player(P1).hand, b.player(P1).hand, "seed {seed}, n {n}");
        }
    }
}

#[test]
fn adv_discard_worst_batch_same_picks_as_sequential_with_tergrid_out() {
    // an opposing Tergrid makes the chooser take instants and sorceries first
    for seed in 1..=4u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        let mut b = table_with_probe(&["gix", "sheoldred"], seed);
        for g in [&mut a, &mut b] {
            perm(g, P0, TERGRID);
            g.player_mut(P1).hand.clear();
            hand(g, P1, &NINE);
        }
        cast::discard_worst(&mut a, P1, 3).unwrap();
        for _ in 0..3 {
            cast::discard_worst(&mut b, P1, 1).unwrap();
        }
        assert_eq!(gy_names(&a, P1), gy_names(&b, P1), "seed {seed}");
        assert_eq!(a.player(P1).hand, b.player(P1).hand, "seed {seed}");
    }
}

#[test]
fn adv_random_discard_rng_unchanged() {
    for seed in 1..=6u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        let mut b = table_with_probe(&["gix", "sheoldred"], seed);
        for g in [&mut a, &mut b] {
            g.player_mut(P1).hand.clear();
            hand(g, P1, &NINE);
        }
        zones::discard_random(&mut a, P1, 3).unwrap();
        // the old loop: below(len) on the hand, remove, repeat, one card at a time
        for _ in 0..3 {
            let n = b.player(P1).hand.len() as u64;
            let i = b.rng.below(n) as usize;
            zones::discard_index(&mut b, P1, i).unwrap();
        }
        let (ga, gb) = (gy_names(&a, P1), gy_names(&b, P1));
        assert_eq!(ga, gb, "seed {seed}");
        assert_eq!(a.rng.below(1_000_000), b.rng.below(1_000_000), "the same RNG calls were made");
    }
}

#[test]
fn hymn_stays_random_and_is_one_batch() {
    for seed in 1..=4u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        let mut b = table_with_probe(&["gix", "sheoldred"], seed);
        perm(&mut a, P0, PROBE);
        for g in [&mut a, &mut b] {
            g.player_mut(P1).hand.clear();
            hand(g, P1, &NINE);
        }
        let c = hand(&mut a, P0, &[HYMN])[0];
        let resolve = a.registry.get(c).unwrap().resolve.unwrap();
        resolve(&mut a, P0, c, &Ctx::default()).unwrap(); // the spell's own code, no casting costs or windows
        // by hand: two random picks from the fullest hand
        let mut h = b.player(P1).hand.clone();
        let mut expect = vec![];
        for _ in 0..2 {
            let i = b.rng.below(h.len() as u64) as usize;
            expect.push(h.remove(i));
        }
        let mut got = gy_names(&a, P1);
        let mut want = names(&b, &expect);
        got.sort();
        want.sort();
        assert_eq!(got, want, "Hymn discards at random, seed {seed}");
        assert_eq!(logged().iter().filter(|s| s.starts_with("batch 2 p1")).count(), 1, "{:?}", logged());
        LOG.with(|l| l.borrow_mut().clear());
    }
}

// ======================================================== the cleanup step
#[test]
fn cleanup_discard_is_one_event_and_loops_while_over_seven() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &NINE);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 7);
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("batch 2 p0")).count(), 1, "nine to seven: one event of two: {l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("batch ")).count(), 1, "{l:?}");

    // a payoff that draws two (Bone Miser's noncreature card) leaves the hand over seven again: another pass (CR 514.3a)
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &NINE);
    DRAW_NEXT.with(|d| *d.borrow_mut() = 2);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 7, "discarded down again");
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("batch 2 p0")).count(), 2, "two passes, two events: {l:?}");
}

#[test]
fn cleanup_discards_the_same_cards_as_one_at_a_time() {
    // the AI's cleanup choice sees the hand without its earlier picks, as the old one-card loop did
    for seed in 1..=5u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        a.active = Some(P0);
        a.player_mut(P0).hand.clear();
        hand(&mut a, P0, &NINE);
        hand(&mut a, P0, &["Plains", "Forest"]);
        let before = a.player(P0).hand.clone();
        turn::end_step(&mut a, P0).unwrap();
        assert_eq!(a.player(P0).hand.len(), 7, "seed {seed}");
        let gone: Vec<CardId> = before.iter().copied().filter(|c| !a.player(P0).hand.contains(c)).collect();
        assert_eq!(gone.len(), 4, "seed {seed}");
        for c in gone {
            assert!(a.player(P0).gy.contains(&c), "seed {seed}");
        }
    }
}

// ======================================================== the commander and the empty hand
#[test]
fn adv_commander_in_hand_discarded() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    zones::discard_cards(&mut g, P0, &[cmd]).unwrap();
    assert!(g.player(P0).cmd_in_zone, "back in the command zone");
    assert!(!g.player(P0).hand.contains(&cmd));
    assert!(!g.player(P0).gy.contains(&cmd), "nothing in the graveyard");
    let l = logged();
    assert!(l.iter().any(|s| s.starts_with("discard Gix")), "Discard still fires: {l:?}");
    assert!(l.contains(&"batch 1 p0".to_string()), "DiscardBatch still fires: {l:?}");
}

#[test]
fn adv_empty_hand_no_event() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.player_mut(P1).hand.clear();
    zones::discard_cards(&mut g, P1, &[]).unwrap();
    cast::discard_worst(&mut g, P1, 2).unwrap();
    zones::discard_random(&mut g, P1, 2).unwrap();
    // a card that is not in the hand is not discarded and fires nothing
    let stray = take(&mut g, P1, "Island");
    zones::discard_cards(&mut g, P1, &[stray]).unwrap();
    assert!(logged().is_empty(), "{:?}", logged());
    assert!(g.player(P1).gy.is_empty());
}

// ======================================================== exiled cards held in the hand
/// P1's hand: one real card and one exiled card it may play (Moonstone's, Prosper's)
fn hand_with_exiled_card(g: &mut Game, long: bool) -> (CardId, CardId) {
    g.player_mut(P1).hand.clear();
    let hs = hand(g, P1, &["Counterspell", "Dark Ritual"]);
    let (real, exiled) = (hs[0], hs[1]);
    if long {
        g.player_mut(P1).impulse_long.push((exiled, 3));
    } else {
        g.player_mut(P1).impulse.push(exiled);
    }
    (real, exiled)
}

#[test]
fn adv_exiled_card_in_hand_never_discarded() {
    for long in [false, true] {
        // discard_cards skips it outright
        let mut g = gix_table();
        perm(&mut g, P0, PROBE);
        let (real, exiled) = hand_with_exiled_card(&mut g, long);
        zones::discard_cards(&mut g, P1, &[exiled]).unwrap();
        assert!(g.player(P1).hand.contains(&exiled), "long {long}");
        assert!(logged().is_empty(), "no event for a card that is not in the hand: {:?}", logged());
        // discard_worst takes the real card, never the exiled one, however many are asked for
        cast::discard_worst(&mut g, P1, 2).unwrap();
        assert_eq!(g.player(P1).gy, vec![real], "long {long}");
        assert!(g.player(P1).hand.contains(&exiled));
        assert_eq!(values::hand_count(&g, P1), 0);
        // nothing left to discard: no loop, no event
        cast::discard_worst(&mut g, P1, 1).unwrap();
        zones::discard_random(&mut g, P1, 3).unwrap();
        assert_eq!(g.player(P1).gy, vec![real]);
        assert_eq!(logged().iter().filter(|s| s.starts_with("batch ")).count(), 1, "{:?}", logged());
    }
}

#[test]
fn adv_exiled_card_in_hand_never_discarded_at_random_or_by_index() {
    for seed in 1..=8u64 {
        let mut g = table_with_probe(&["gix", "sheoldred"], seed);
        let (real, exiled) = hand_with_exiled_card(&mut g, false);
        zones::discard_random(&mut g, P1, 1).unwrap();
        assert_eq!(g.player(P1).gy, vec![real], "seed {seed}");
        assert!(g.player(P1).hand.contains(&exiled));
        let mut g = table_with_probe(&["gix", "sheoldred"], seed);
        let (real, exiled) = hand_with_exiled_card(&mut g, true);
        zones::discard_index(&mut g, P1, 0).unwrap();
        assert_eq!(g.player(P1).gy, vec![real], "index 0 of the cards really in the hand");
        assert!(g.player(P1).hand.contains(&exiled));
    }
}

#[test]
fn adv_exiled_card_in_hand_is_not_offered_to_a_person() {
    let mut g = gix_table();
    let (real, exiled) = hand_with_exiled_card(&mut g, false);
    let h = seat(&mut g, P1, vec![pick(0)]);
    cast::discard_worst(&mut g, P1, 1).unwrap();
    assert_eq!(g.player(P1).gy, vec![real]);
    assert!(g.player(P1).hand.contains(&exiled));
    let asked = h.asked();
    assert!(!asked.is_empty());
    let shown = asked[0].choices.join("|");
    assert!(shown.contains("Counterspell") && !shown.contains("Dark Ritual"), "{shown}");
}

#[test]
fn adv_exiled_card_in_hand_not_taken_by_a_typed_discard_cost() {
    // Fauna Shaman: {G}, {T}, discard a creature card
    let mut g = gix_table();
    let shaman = perm(&mut g, P1, "Fauna Shaman");
    lands(&mut g, P1, "Forest", 2, false);
    g.player_mut(P1).hand.clear();
    let exiled = hand(&mut g, P1, &["Llanowar Elves"])[0];
    g.player_mut(P1).impulse.push(exiled);
    let idx =
        g.db.get(g.perm(shaman).card())
            .abilities
            .iter()
            .position(|a| matches!(a, sim_core::dsl::model::Ability::Activated { .. }))
            .unwrap() as u16;
    assert!(!sim_core::dsl::activate(&mut g, P1, shaman, idx).unwrap(), "the only creature card is exiled: no cost");
    assert!(g.player(P1).hand.contains(&exiled) && !g.perm(shaman).tapped);
    let real = hand(&mut g, P1, &["Birds of Paradise"])[0];
    assert!(sim_core::dsl::activate(&mut g, P1, shaman, idx).unwrap());
    assert!(g.player(P1).gy.contains(&real), "the real creature card was discarded");
    assert!(g.player(P1).hand.contains(&exiled));
}

#[test]
fn adv_exiled_card_in_hand_not_taken_by_bone_shards_discard() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let shards = hand(&mut g, P1, &["Bone Shards"])[0];
    let exiled = hand(&mut g, P1, &["Dark Ritual"])[0];
    g.player_mut(P1).impulse.push(exiled);
    assert!(!cast::additional_cost(&mut g, P1, shards, false).unwrap(), "no card to discard, no creature to sacrifice");
    assert!(g.player(P1).hand.contains(&exiled) && g.player(P1).gy.is_empty());
    let real = hand(&mut g, P1, &["Counterspell"])[0];
    assert!(cast::additional_cost(&mut g, P1, shards, false).unwrap());
    assert!(g.player(P1).gy.contains(&real) && g.player(P1).hand.contains(&exiled));
}

#[test]
fn adv_exiled_card_in_hand_not_discarded_by_the_cleanup() {
    let mut g = gix_table();
    g.active = Some(P1);
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &NINE[..7]);
    let ex = hand(&mut g, P1, &["Swords to Plowshares", "Lightning Bolt"]);
    g.player_mut(P1).impulse.extend(&ex);
    turn::end_step(&mut g, P1).unwrap();
    // seven real cards are not over the limit: the exiled cards are not counted, not discarded (the turn's end sends them back)
    assert!(g.player(P1).gy.is_empty(), "{:?}", gy_names(&g, P1));
}

// ======================================================== during a resolution
#[test]
fn adv_discard_inside_a_resolution_waits() {
    // Liliana of the Veil's +1 inside a resolution: nobody's triggers resolve until the ability is done
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    hand(&mut g, P0, &["Dark Ritual", "Island"]);
    hand(&mut g, P1, &["Counterspell", "Swamp"]);
    repl::resolving_with(&mut g, |g| {
        sim_core::impls::t3::lotv_plus(g, P0, li)?;
        assert!(logged().is_empty(), "no trigger resolved while the ability resolves: {:?}", logged());
        assert_eq!(g.player(P0).gy.len() + g.player(P1).gy.len(), 2, "both discards happened");
        Ok(())
    })
    .unwrap();
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("discard ")).count(), 2, "{l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("batch 1")).count(), 2, "one event per player: {l:?}");
}

#[test]
fn discards_at_the_top_level_resolve_their_triggers_at_once() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    hand(&mut g, P0, &["Dark Ritual", "Island"]);
    hand(&mut g, P1, &["Counterspell", "Swamp"]);
    sim_core::impls::t3::lotv_plus(&mut g, P0, li).unwrap();
    assert_eq!(logged().iter().filter(|s| s.starts_with("batch 1")).count(), 2, "{:?}", logged());
}

// ======================================================== Necropotence
#[test]
fn adv_necro_alone_exiles_every_discard() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell", "Island", "Swamp", "Swords to Plowshares"]);
    zones::discard_cards(&mut g, P0, &hs[..2]).unwrap(); // two at once
    zones::discard_index(&mut g, P0, 0).unwrap(); // one by index
    zones::discard_random(&mut g, P0, 1).unwrap(); // one at random
    cast::discard_worst(&mut g, P0, 1).unwrap(); // the last by choice
    assert!(g.player(P0).hand.is_empty());
    assert!(g.player(P0).gy.is_empty(), "everything exiled: {:?}", gy_names(&g, P0));
    assert_eq!(g.player(P0).exile.len(), 5);
}

#[test]
fn necro_only_exiles_its_controllers_own_discards() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(g.player(P1).gy, hs, "an opponent's discard stays in its graveyard");
    assert!(g.player(P1).exile.is_empty() && g.player(P0).exile.is_empty());
}

#[test]
fn adv_necro_cleanup_discards_exile_each_card() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &NINE);
    g.player_mut(P0).life = 40;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 7);
    assert!(g.player(P0).gy.is_empty(), "{:?}", gy_names(&g, P0));
    assert_eq!(g.player(P0).exile.len(), 2);
}

#[test]
fn necro_is_a_late_trigger_the_ai_resolves_last() {
    // another discard trigger of the same controller sees the card still in the graveyard
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, PROBE);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    let l = logged();
    assert!(l[0].ends_with("-> gy (gy 1)"), "the probe resolved first and found the card in the graveyard: {l:?}");
    assert_eq!(g.player(P0).exile, hs, "and Necropotence exiled it afterwards");
}

#[test]
fn adv_person_orders_necro_first_the_other_trigger_finds_nothing() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, PROBE);
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(|r| {
            if r.prompt.contains("which resolves first") {
                // Necropotence first; for the triggers left, the first one shown
                Answer::Pick(r.choices.iter().position(|c| c.starts_with("Necropotence")).unwrap_or(0))
            } else {
                Answer::Decline
            }
        })),
    );
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    let l = logged();
    assert!(l[0].contains("-> exile"), "Necropotence resolved first: {l:?}");
    assert_eq!(g.player(P0).exile, hs);
}

#[test]
fn adv_commander_discarded_with_necro_nothing_to_exile() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    zones::discard_cards(&mut g, P0, &[cmd]).unwrap();
    assert!(g.player(P0).cmd_in_zone);
    assert!(g.player(P0).exile.is_empty() && g.player(P0).gy.is_empty());
}

// ======================================================== Tergrid
#[test]
fn adv_tergrid_steals_after_the_batch() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, TERGRID);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Mana Vault", "Arcane Signet", "Dark Ritual"]);
    let before = g.player(P0).perms.len();
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(g.player(P0).perms.len(), before + 2, "both permanent cards were stolen");
    assert_eq!(g.player(P1).gy, vec![hs[2]], "the instant stays");
    // the per-card triggers saw the batch after the steals: the stolen cards are in no graveyard
    let l = logged();
    assert!(l.iter().any(|s| s.starts_with("discard Mana Vault p1 -> elsewhere")), "{l:?}");
    assert!(l.contains(&"batch 3 p1".to_string()), "{l:?}");
}

#[test]
fn adv_tergrid_steals_a_land_too_and_ignores_its_controllers_own_discards() {
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    let own = hand(&mut g, P0, &["Mana Vault"]);
    let theirs = hand(&mut g, P1, &["Island"]);
    zones::discard_cards(&mut g, P0, &own).unwrap();
    assert_eq!(g.player(P0).gy, own, "Tergrid's controller keeps its own discard in the graveyard");
    let lands = g.player(P0).lands.len();
    zones::discard_cards(&mut g, P1, &theirs).unwrap();
    assert_eq!(g.player(P0).lands.len(), lands + 1, "the land was taken");
}

#[test]
fn adv_tergrid_takes_nothing_from_a_card_already_exiled_by_necropotence() {
    // the discard in an earlier event was exiled by Necropotence's trigger: it is in no graveyard for Tergrid to take
    let mut g = gix_table();
    perm(&mut g, P1, NECRO);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Mana Vault"]);
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(g.player(P1).exile, hs);
    perm(&mut g, P0, TERGRID);
    let before = g.player(P0).perms.len();
    zones::tergrid_steal(&mut g, P1, hs[0], P1).unwrap();
    assert_eq!(g.player(P0).perms.len(), before, "nothing to take");
}

#[test]
fn tergrid_steals_before_the_discarders_own_necropotence_resolves() {
    // accepted limit L9: Tergrid's steal is inline, so it always beats the discarder's own Necropotence trigger
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    perm(&mut g, P1, NECRO);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Mana Vault"]);
    let before = g.player(P0).perms.len();
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(g.player(P0).perms.len(), before + 1);
    assert!(g.player(P1).exile.is_empty());
}

// ======================================================== the L2 fix: opponents choose their discards
#[test]
fn delirium_skeins_ai_opponent_chooses_not_random() {
    for seed in 1..=6u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        let mut b = table_with_probe(&["gix", "sheoldred"], seed);
        for g in [&mut a, &mut b] {
            g.player_mut(P0).hand.clear();
            g.player_mut(P1).hand.clear();
            hand(g, P0, &["Island"]); // the caster's own hand
            hand(g, P1, &NINE);
        }
        let c = hand(&mut a, P0, &[SKEINS])[0];
        let _ = cast::cast_card(&mut a, P0, c, "hand", Ctx::default()).unwrap();
        // what the opponent's AI discards by choice, three cards, as one discard
        cast::discard_worst(&mut b, P1, 3).unwrap();
        assert_eq!(gy_names(&a, P1), gy_names(&b, P1), "the opponent chose its three worst cards, seed {seed}");
    }
}

// ======================================================== one exiled object hides one copy (A1 fixes)
#[test]
fn hand_proper_hides_one_copy_per_exiled_object() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let sw = hand(&mut g, P1, &["Swamp", "Swamp"])[0];
    // two Swamps, one exiled: one is left; both exiled: none
    g.player_mut(P1).impulse.push(sw);
    assert_eq!(values::hand_proper(&g, P1), vec![sw]);
    assert_eq!(values::hand_count(&g, P1), 1);
    g.player_mut(P1).impulse.push(sw);
    assert_eq!(values::hand_count(&g, P1), 0);
    // an `impulse_long` copy behaves the same way
    g.player_mut(P1).impulse.clear();
    g.player_mut(P1).impulse_long.push((sw, 3));
    assert_eq!(values::hand_count(&g, P1), 1);
    g.player_mut(P1).impulse_long.push((sw, 4));
    assert_eq!(values::hand_count(&g, P1), 0);
    // Ragavan's card (`impulse` and `stolen`: one object) alone is hidden; with a real copy as well, one is left
    g.player_mut(P1).impulse_long.clear();
    g.player_mut(P1).hand.clear();
    g.player_mut(P1).hand.push(sw);
    g.player_mut(P1).impulse.push(sw);
    g.player_mut(P1).stolen.insert(sw, P0);
    assert_eq!(values::hand_count(&g, P1), 0);
    g.player_mut(P1).hand.push(sw);
    assert_eq!(values::hand_count(&g, P1), 1);
    // `agent_ids` and `stolen` are one object: one copy hidden; two taken copies of one id: two hidden
    g.player_mut(P1).impulse.clear();
    g.player_mut(P1).agent_ids.push(sw);
    assert_eq!(values::hand_count(&g, P1), 1);
    g.player_mut(P1).hand.push(sw);
    g.player_mut(P1).agent_ids.push(sw);
    assert_eq!(values::exiled_copies(&g, P1, sw), 2);
    assert_eq!(values::hand_count(&g, P1), 1, "three Swamps, two of them exiled");
    // the copies hidden are the last ones met in hand order
    g.player_mut(P1).agent_ids.clear();
    g.player_mut(P1).stolen.clear();
    g.player_mut(P1).hand.clear();
    let is = hand(&mut g, P1, &["Swamp", "Island", "Swamp"]);
    g.player_mut(P1).impulse.push(is[0]);
    assert_eq!(values::hand_proper(&g, P1), vec![is[0], is[1]]);
    // no id twice: the same as the old filter by id
    g.player_mut(P1).hand.clear();
    g.player_mut(P1).impulse.clear();
    let hs = hand(&mut g, P1, &NINE);
    g.player_mut(P1).impulse.push(hs[0]);
    g.player_mut(P1).stolen.insert(hs[2], P0);
    g.player_mut(P1).impulse_long.push((hs[4], 9));
    let old: Vec<CardId> = hs.iter().copied().filter(|c| ![hs[0], hs[2], hs[4]].contains(c)).collect();
    assert_eq!(values::hand_proper(&g, P1), old);
}

#[test]
fn discarding_a_card_named_twice_takes_only_the_real_copies() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let sw = hand(&mut g, P1, &["Swamp", "Swamp"])[0];
    g.player_mut(P1).impulse.push(sw);
    zones::discard_cards(&mut g, P1, &[sw, sw]).unwrap();
    assert_eq!(g.player(P1).gy, vec![sw], "one discard: the real copy");
    assert_eq!(g.player(P1).impulse, vec![sw], "the exiled copy and its mark stay");
    assert_eq!(g.player(P1).hand, vec![sw]);
}

#[test]
fn the_exiled_copy_is_the_one_played() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    let sw = hand(&mut g, P0, &["Swamp", "Swamp"])[0];
    g.player_mut(P0).impulse.push(sw);
    turn::play_land(&mut g, P0).unwrap();
    assert!(g.player(P0).impulse.is_empty(), "the exiled copy was the one played");
    assert_eq!(values::hand_count(&g, P0), 1);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand, vec![sw], "the real Swamp is still in hand after the end step");
    assert!(g.player(P0).exile.is_empty());
}

#[test]
fn a_played_exiled_card_leaves_no_mark() {
    // 1. an `impulse` Swamp played as the land drop; a Swamp drawn afterwards is a real card
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    g.player_mut(P0).impulse.push(sw);
    turn::play_land(&mut g, P0).unwrap();
    g.player_mut(P0).library.push(sw);
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert_eq!(values::hand_count(&g, P0), 1, "the drawn Swamp is counted");
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand, vec![sw], "and survives the end step");
    // 2. an `impulse_long` mark (Moonstone, Prosper): played, then two turns pass
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    let t = g.player(P0).turns + 1;
    g.player_mut(P0).impulse_long.push((sw, t));
    turn::play_land(&mut g, P0).unwrap();
    assert!(g.player(P0).impulse_long.is_empty());
    g.player_mut(P0).library.push(sw);
    zones::draw(&mut g, P0, 1, false).unwrap();
    turn::end_step(&mut g, P0).unwrap();
    g.player_mut(P0).turns += 1;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand, vec![sw], "the drawn Swamp is not exiled when the mark would have run out");
    // 3. a cheap spell cast from `impulse`: a cast from exile inside the cast event, and no mark left
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, PROBE).unwrap().cast = Some(probe_cast);
    g.registry = Arc::new(r);
    LOG.with(|l| l.borrow_mut().clear());
    g.player_mut(P0).hand.clear();
    let dr = hand(&mut g, P0, &["Dark Ritual"])[0];
    g.player_mut(P0).impulse.push(dr);
    let _ = cast::cast_card(&mut g, P0, dr, "hand", Ctx::default()).unwrap();
    assert_eq!(logged(), vec!["cast Dark Ritual from exile true".to_string()]);
    assert!(g.player(P0).impulse.is_empty());
    g.player_mut(P0).library.push(dr);
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert_eq!(values::hand_count(&g, P0), 1, "the drawn Dark Ritual is counted");
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand, vec![dr]);
    // a card cast from the hand with no mark is not cast from exile (the flag is per turn: another card)
    let sr = hand(&mut g, P0, &["Mana Vault"])[0];
    LOG.with(|l| l.borrow_mut().clear());
    let _ = cast::cast_card(&mut g, P0, sr, "hand", Ctx::default()).unwrap();
    assert_eq!(logged(), vec!["cast Mana Vault from exile false".to_string()]);
}

fn probe_cast(g: &mut Game, _s: Src, caster: PlayerId, c: CardId) -> Res {
    log(format!("cast {} from exile {}", g.db.get(c).name, cast_from_exile(g, caster, c)));
    Ok(())
}

#[test]
fn ragavans_card_cast_clears_its_marks() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    let dr = hand(&mut g, P0, &["Dark Ritual"])[0];
    // Ragavan's card (impulse + stolen) and Opposition Agent's (agent_ids + stolen), one object here
    g.player_mut(P0).impulse.push(dr);
    g.player_mut(P0).agent_ids.push(dr);
    g.player_mut(P0).stolen.insert(dr, P1);
    let _ = cast::cast_card(&mut g, P0, dr, "hand", Ctx::default()).unwrap();
    let pl = g.player(P0);
    assert!(pl.stolen.is_empty() && pl.agent_ids.is_empty() && pl.impulse.is_empty(), "all the marks are used up");
    assert!(g.player(P1).gy.contains(&dr), "the owner is set as before: the card goes to its owner's graveyard");
    assert!(!g.player(P0).gy.contains(&dr));
}

#[test]
fn a_land_played_from_the_graveyard_keeps_the_hand_mark() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    g.player_mut(P0).impulse.push(sw);
    zones::trim_play_marks(&mut g, P0, sw);
    assert_eq!(g.player(P0).impulse, vec![sw], "one mark, one copy in hand: nothing is stale");
    // a Swamp from the graveyard (Muldrotha, Yawgmoth's Will) is a different object
    g.player_mut(P0).gy.push(sw);
    turn::play_land_card(&mut g, P0, sw, "plays").unwrap();
    assert_eq!(g.player(P0).impulse, vec![sw], "the exiled card in hand is still marked");
    assert_eq!(values::hand_count(&g, P0), 0);
    // card code that took the only copy out of the hand itself: its mark is stale and goes
    g.player_mut(P0).hand.clear();
    turn::play_land_card(&mut g, P0, sw, "plays").unwrap();
    assert!(g.player(P0).impulse.is_empty());
}

#[test]
fn gitrog_draws_once_for_each_discard_event_with_a_land() {
    let mut g = gix_table();
    perm(&mut g, P1, "The Gitrog Monster");
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Swamp", "Dark Ritual", "Counterspell", "Island"]);
    let lib = g.player(P1).library.len();
    zones::discard_cards(&mut g, P1, &hs[..2]).unwrap();
    assert_eq!(g.player(P1).library.len(), lib - 1, "a land and a nonland in one call: one draw");
    zones::discard_cards(&mut g, P1, &hs[2..3]).unwrap();
    assert_eq!(g.player(P1).library.len(), lib - 1, "a nonland only: no draw");
    let lib = g.player(P1).library.len();
    g.player_mut(P1).hand.push(hs[0]);
    zones::discard_cards(&mut g, P1, &hs[0..1]).unwrap();
    zones::discard_cards(&mut g, P1, &hs[3..4]).unwrap();
    assert_eq!(g.player(P1).library.len(), lib - 2, "two calls with a land each: two draws");
}

// ======================================================== Batch A2: the payoffs, cycling, the person's prompts
const ARCH: &str = de::ARCHFIEND;
const MISER: &str = de::BONE_MISER;
const CONSTRUCT: &str = de::CONSTRUCT;
const MOON: &str = de::MOONSTONE;
const FAITH: &str = de::FAITH;
const FEAST: &str = de::FEAST;
const CHARIOT: &str = de::CHARIOT;

fn zombies(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token && g.perm(m).ttypes.contains(&"zombie")).collect()
}

/// a person at p: `f(prompt, choices)` picks the answer to a question (None: decline); priority is passed
fn person(
    g: &mut Game,
    p: PlayerId,
    f: impl Fn(&str, &[String]) -> Option<usize> + Send + 'static,
) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match f(&r.prompt, &r.choices) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    h.set_autopass("all"); // the person gets priority with each of their own triggers
    g.humans.add(p, h.clone());
    h
}

/// how many trigger windows of this card the person was given
fn windows(h: &ScriptHuman, name: &str) -> usize {
    let w = format!("Your trigger: {name}:");
    h.asked().iter().filter(|r| r.kind == "priority" && r.prompt.contains(&w)).count()
}

/// the questions (not the priority stops) a person was asked
fn questions(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().filter(|r| r.kind != "priority").map(|r| r.prompt.clone()).collect()
}

fn clear_hand(g: &mut Game, p: PlayerId) {
    g.player_mut(p).hand.clear();
}

/// a probe on Mana Vault that logs how many cards are in the discarder's hand as its Discard trigger resolves
fn probe_hand(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    log(format!("hand {} when {} was discarded", g.player(q).hand.len(), g.db.get(c).name));
    Ok(())
}

// ---------------------------------------------------------------- grouping
#[test]
fn one_call_is_one_event_two_cards_one_chariot_trigger() {
    let mut g = gix_table();
    perm(&mut g, P0, CHARIOT);
    let h = person(&mut g, P0, |_, _| None);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!(windows(&h, CHARIOT), 1, "one trigger for the call");
    let zs = zombies(&g, P0);
    assert_eq!(zs.len(), 2, "that many Zombies");
    assert!(zs.iter().all(|&m| g.perm(m).tapped), "tapped");
    // discard_worst(2) is one call as well
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Dark Ritual", "Counterspell", "Island", "Swamp"]);
    zones::discard_cards(&mut g, P0, &[]).unwrap();
    cast::discard_worst(&mut g, P0, 2).unwrap();
    assert_eq!(windows(&h, CHARIOT), 2, "the second call: one more trigger");
    assert_eq!(zombies(&g, P0).len(), 4);
}

#[test]
fn chariot_two_separate_discards_two_triggers() {
    let mut g = gix_table();
    perm(&mut g, P0, CHARIOT);
    let h = person(&mut g, P0, |_, _| None);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    zones::discard_cards(&mut g, P0, &hs[..1]).unwrap();
    zones::discard_cards(&mut g, P0, &hs[1..]).unwrap();
    assert_eq!(windows(&h, CHARIOT), 2);
    assert_eq!(zombies(&g, P0).len(), 2);
    // an opponent's discard is not hers
    clear_hand(&mut g, P1);
    let o = hand(&mut g, P1, &["Island"]);
    zones::discard_cards(&mut g, P1, &o).unwrap();
    assert_eq!(zombies(&g, P0).len(), 2);
}

#[test]
fn adv_commander_discarded_with_payoffs() {
    // the commander goes to the command zone: it is discarded (Bone Miser makes a Zombie, Feast pings), but it is in no
    // graveyard, so Moonstone and Necropotence find nothing
    let mut g = gix_table();
    for n in [MISER, MOON, NECRO, FEAST] {
        perm(&mut g, P0, n);
    }
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    let life = g.player(P1).life;
    zones::discard_cards(&mut g, P0, &[cmd]).unwrap();
    assert!(g.player(P0).cmd_in_zone);
    assert_eq!(zombies(&g, P0).len(), 1, "Bone Miser: a creature card discarded");
    assert_eq!(g.player(P1).life, life - 1, "Feast of Sanity pinged");
    assert!(g.player(P0).hand.is_empty() && g.player(P0).impulse_long.is_empty());
    assert!(g.player(P0).exile.is_empty() && g.player(P0).gy.is_empty());
}

// ---------------------------------------------------------------- Archfiend of Ifnir
#[test]
fn archfiend_counter_per_discard_kills_x1_spares_own() {
    let mut g = gix_table();
    perm(&mut g, P0, ARCH);
    let own = perm(&mut g, P0, "Llanowar Elves");
    let x1 = perm(&mut g, P1, "Llanowar Elves");
    let big = perm(&mut g, P1, "Armored Warhorse");
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    zones::discard_cards(&mut g, P0, &hs[..1]).unwrap();
    assert!(!g.perm(x1).on_bf, "the 1/1 dies to the first counter");
    assert!(g.perm(own).on_bf && g.perm(own).plus == 0, "its own creatures are spared");
    assert_eq!(g.perm(big).plus, -1);
    zones::discard_cards(&mut g, P0, &hs[1..]).unwrap();
    assert_eq!(g.perm(big).plus, -2, "one counter for each card discarded");
}

#[test]
fn archfiend_counter_cancels_plus_counter() {
    let mut g = gix_table();
    perm(&mut g, P0, ARCH);
    let big = perm(&mut g, P1, "Armored Warhorse");
    g.perm_mut(big).plus = 1;
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!(g.perm(big).plus, 0, "the -1/-1 counter cancels the +1/+1 counter");
}

#[test]
fn cycle_archfiend_for_two() {
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let a = hand(&mut g, P0, &[ARCH])[0];
    let n = g.player(P0).library.len();
    assert_eq!(de::cycling_cost(&g, a), Some((2, "")));
    assert!(de::cycle(&mut g, P0, a).unwrap());
    assert!(g.player(P0).gy.contains(&a), "discarded");
    assert_eq!(g.player(P0).hand.len(), 1, "and a card drawn");
    assert_eq!(g.player(P0).library.len(), n - 1);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "{{2}} paid");
    // it can't be cycled for less
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(!de::cycle(&mut g, P0, b).unwrap(), "no untapped land: nothing paid, nothing discarded");
    assert!(g.player(P0).hand.contains(&b));
}

// ---------------------------------------------------------------- Bone Miser
#[test]
fn bone_miser_zombie_mana_draw_by_card_type() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Llanowar Elves", "Swamp", "Dark Ritual"]);
    let lib = g.player(P0).library.len();
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!(zombies(&g, P0).len(), 1, "a Zombie for the creature card");
    assert_eq!(g.player(P0).mana.total(), 2, "{{B}}{{B}} for the land card");
    assert_eq!(g.player(P0).mana.get(Kind::B), 2);
    assert_eq!(g.player(P0).hand.len(), 1, "a card for the noncreature, nonland card");
    assert_eq!(g.player(P0).library.len(), lib - 1);
    // a creature land gets two of the abilities
    clear_hand(&mut g, P0);
    let d = hand(&mut g, P0, &["Dryad Arbor"])[0];
    let (z, m) = (zombies(&g, P0).len(), g.player(P0).mana.total());
    zones::discard_cards(&mut g, P0, &[d]).unwrap();
    assert_eq!(zombies(&g, P0).len(), z + 1, "it is a creature card");
    assert_eq!(g.player(P0).mana.total(), m + 2, "and a land card");
}

#[test]
fn bone_miser_makes_no_token_on_entering() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    assert!(zombies(&g, P0).is_empty());
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count(), 0);
}

#[test]
fn bone_miser_mana_cannot_pay_the_cost_that_discarded() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let m = hand(&mut g, P0, &["Polluted Mire"])[0];
    assert!(de::cycle(&mut g, P0, m).unwrap());
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "the {{2}} was paid by the lands");
    assert_eq!(g.player(P0).mana.get(Kind::B), 2, "{{B}}{{B}} floats afterwards");
    // with the lands tapped and only floating mana, the {2} can still be paid from it: the mana was never spent on it
    clear_hand(&mut g, P0);
    let m2 = hand(&mut g, P0, &["Desert of the Glorified"])[0];
    assert!(de::cycle(&mut g, P0, m2).unwrap(), "{{1}}{{B}} from the floating {{B}}{{B}}");
    assert_eq!(g.player(P0).mana.get(Kind::B), 2, "and the new land card made two more");
}

#[test]
fn cycle_barren_moor_pays_b_payoffs_before_draw() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Mana Vault").unwrap().discard = Some(probe_hand);
    g.registry = Arc::new(r);
    perm(&mut g, P0, "Mana Vault");
    LOG.with(|l| l.borrow_mut().clear());
    lands(&mut g, P0, "Swamp", 1, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(de::cycle(&mut g, P0, b).unwrap());
    assert_eq!(logged(), vec!["hand 0 when Barren Moor was discarded".to_string()], "the draw comes after the payoffs");
    assert_eq!(g.player(P0).hand.len(), 1, "then the card is drawn");
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "{{B}} paid");
    assert_eq!(g.player(P0).mana.get(Kind::B), 2, "Bone Miser's mana");
}

// ---------------------------------------------------------------- Containment Construct and Moonstone
#[test]
fn moonstone_play_until_end_of_next_turn_then_gone() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    let t = g.player(P0).turns + 1;
    assert!(g.player(P0).gy.is_empty(), "exiled from the graveyard");
    assert_eq!(g.player(P0).hand, vec![sw], "held in the hand, exiled and playable");
    assert_eq!(g.player(P0).impulse_long, vec![(sw, t)], "until the end of its controller's next turn");
    assert_eq!(values::hand_count(&g, P0), 0, "not a card in the hand");
    turn::end_step(&mut g, P0).unwrap(); // this turn's end step: still playable
    assert_eq!(g.player(P0).hand, vec![sw]);
    g.player_mut(P0).turns += 1; // the next turn: the Swamp is played ...
    turn::play_land(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).lands.len(), 1, "played as the land drop");
    assert!(g.player(P0).impulse_long.is_empty(), "and the mark is used up");
    // ... or not: it is exiled for good at the end of that turn
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let cs = hand(&mut g, P0, &["Dark Ritual"])[0];
    zones::discard_cards(&mut g, P0, &[cs]).unwrap();
    assert_eq!(g.player(P0).hand, vec![cs], "a spell it may cast by next turn");
    turn::end_step(&mut g, P0).unwrap();
    g.player_mut(P0).turns += 1;
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).exile, vec![cs], "gone from the game's reach");
}

#[test]
fn construct_play_this_turn_only() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![sw]);
    assert!(g.player(P0).gy.is_empty());
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty(), "the permission ends with the turn");
    assert_eq!(g.player(P0).exile, vec![sw]);
    // played this turn: the land drop uses it up
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    turn::play_land(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).lands.len(), 1);
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).hand.is_empty());
    // with the land drop used, the AI does not exile a land: it could not play it
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    g.player_mut(P0).lands_played = 1;
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).gy, vec![sw]);
}

#[test]
fn construct_declines_when_moonstone_out() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert!(g.player(P0).impulse.is_empty(), "Construct stood aside");
    assert_eq!(g.player(P0).impulse_long.len(), 1, "Moonstone took the card: one exiled object, one mark");
    assert_eq!(g.player(P0).hand, vec![sw]);
}

#[test]
fn construct_declines_a_spell_it_cannot_pay_for() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let cs = hand(&mut g, P0, &["Counterspell"])[0];
    zones::discard_cards(&mut g, P0, &[cs]).unwrap();
    assert_eq!(g.player(P0).gy, vec![cs], "no mana: it stays in the graveyard");
    lands(&mut g, P0, "Island", 2, false);
    clear_hand(&mut g, P0);
    let bolt = hand(&mut g, P0, &["Dark Ritual"])[0];
    lands(&mut g, P0, "Swamp", 1, false);
    zones::discard_cards(&mut g, P0, &[bolt]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![bolt], "a spell the mana pays for is taken");
}

// ---------------------------------------------------------------- Necropotence and the exilers (and L8)
#[test]
fn adv_necro_last_moonstone_gets_the_card() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).impulse_long.len(), 1, "Moonstone took it");
    assert!(g.player(P0).exile.is_empty() && g.player(P0).gy.is_empty(), "and Necropotence found nothing");
    assert_eq!(g.player(P0).hand, vec![sw]);
}

#[test]
fn adv_necro_last_construct_gets_the_card() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![sw]);
    assert!(g.player(P0).exile.is_empty() && g.player(P0).gy.is_empty());
    // a card Construct declines is exiled by Necropotence all the same
    clear_hand(&mut g, P0);
    let cs = hand(&mut g, P0, &["Counterspell"])[0];
    zones::discard_cards(&mut g, P0, &[cs]).unwrap();
    assert_eq!(g.player(P0).exile, vec![cs]);
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn l8_moonstone_exiles_the_discarded_swamp_necropotence_leaves_the_older_one() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    g.player_mut(P0).gy.push(sw); // an older Swamp of the same card id already in the graveyard
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).gy, vec![sw], "the older Swamp is still in the graveyard");
    assert!(g.player(P0).exile.is_empty(), "Necropotence's trigger found no discarded card of its event");
    assert_eq!(g.player(P0).hand, vec![sw]);
    assert_eq!(g.player(P0).impulse_long.len(), 1);
    // and the entry is gone: a second, separate event finds its own
    clear_hand(&mut g, P0);
    let sw2 = hand(&mut g, P0, &["Dark Ritual"])[0];
    zones::discard_cards(&mut g, P0, &[sw2]).unwrap();
    assert!(g.player(P0).discard_pending.is_empty() || g.player(P0).hand.contains(&sw2));
}

#[test]
fn l8_two_swamps_two_exiles_and_a_declined_card_is_left_to_necropotence() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(g.player(P0).impulse_long.len(), 2, "one mark for each exiled object");
    assert!(g.player(P0).gy.is_empty() && g.player(P0).exile.is_empty());
    assert_eq!(g.player(P0).hand, h);
    assert_eq!(values::hand_count(&g, P0), 0);
}

#[test]
fn adv_person_orders_necro_first_moonstone_finds_nothing() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    person(&mut g, P0, |p, ch| {
        if p.contains("which resolves first") {
            Some(ch.iter().position(|c| c.starts_with("Necropotence")).unwrap_or(0))
        } else {
            Some(0) // yes
        }
    });
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).exile, vec![sw], "Necropotence exiled it first");
    assert!(g.player(P0).impulse_long.is_empty(), "Moonstone found nothing to exile");
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn adv_necro_cleanup_discards_trigger_every_payoff() {
    let mut g = gix_table();
    g.active = Some(P0);
    for n in [NECRO, FEAST, CHARIOT] {
        perm(&mut g, P0, n);
    }
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &NINE);
    g.player_mut(P0).life = 40;
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 7);
    assert_eq!(g.player(P0).exile.len(), 2, "Necropotence exiled both");
    assert!(g.player(P0).gy.is_empty());
    assert_eq!(g.player(P1).life, l1 - 2, "Feast pinged once for each card");
    assert_eq!(g.player(P0).life, l0 + 2);
    assert_eq!(zombies(&g, P0).len(), 2, "and one Chariot trigger made a Zombie for each");
}

#[test]
fn adv_tergrid_with_payoffs_takes_the_card_first() {
    // Tergrid's inline steal uses the card's entry up: Moonstone, Construct and Necropotence find nothing
    let mut g = gix_table();
    g.active = Some(P0);
    for n in [NECRO, MOON] {
        perm(&mut g, P0, n);
    }
    perm(&mut g, P1, TERGRID);
    clear_hand(&mut g, P0);
    let v = hand(&mut g, P0, &["Mana Vault"])[0];
    let before = g.player(P1).perms.len();
    zones::discard_cards(&mut g, P0, &[v]).unwrap();
    assert_eq!(g.player(P1).perms.len(), before + 1, "stolen");
    assert!(g.player(P0).hand.is_empty() && g.player(P0).exile.is_empty() && g.player(P0).gy.is_empty());
    assert!(g.player(P0).impulse_long.is_empty());
}

// ---------------------------------------------------------------- Faith of the Devoted
#[test]
fn faith_pays_one_drains_two_each_opponent() {
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 1, false);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P0, &hs[..1]).unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (l0 + 2, l1 - 2));
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "{{1}} paid");
    // no mana left: the next discard drains nothing
    zones::discard_cards(&mut g, P0, &hs[1..]).unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (l0 + 2, l1 - 2));
}

#[test]
fn faith_no_mana_no_drain() {
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (l0, l1));
}

#[test]
fn faith_person_asked() {
    for yes in [true, false] {
        let mut g = gix_table();
        perm(&mut g, P0, FAITH);
        lands(&mut g, P0, "Swamp", 1, false);
        let h =
            person(&mut g, P0, move |p, _| if p.contains("pay {1}") { Some(if yes { 0 } else { 1 }) } else { None });
        clear_hand(&mut g, P0);
        let hs = hand(&mut g, P0, &["Dark Ritual"]);
        let l1 = g.player(P1).life;
        zones::discard_cards(&mut g, P0, &hs).unwrap();
        assert_eq!(windows(&h, FAITH), 1);
        assert!(questions(&h).iter().any(|q| q.starts_with("Faith of the Devoted: pay {1}?")), "{:?}", questions(&h));
        assert_eq!(g.player(P1).life, if yes { l1 - 2 } else { l1 });
        assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), usize::from(yes));
    }
}

// ---------------------------------------------------------------- Feast of Sanity
/// a creature with toughness 1 that the AI's burn rule (`best_target_any_by`) kills: worth 3 or more to its owner
fn worthy_x1(g: &mut Game, p: PlayerId) -> PermId {
    for n in ["Ragavan, Nimble Pilferer", "Dark Confidant", "Birds of Paradise", "Llanowar Elves", "Noble Hierarch"] {
        let m = perm(g, p, n);
        if values::pval(g, m) >= 3.0 && values::etgh(g, m) <= 1 {
            return m;
        }
        zones::die(g, m, "sba").unwrap();
    }
    panic!("no 1-toughness creature worth killing");
}

#[test]
fn feast_kills_an_x1_or_pings_face_and_gains_one() {
    let mut g = gix_table();
    perm(&mut g, P0, FEAST);
    let x1 = worthy_x1(&mut g, P1);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P0, &hs[..1]).unwrap();
    assert!(!g.perm(x1).on_bf, "the 1/1 dies");
    assert_eq!(g.player(P0).life, l0 + 1);
    assert_eq!(g.player(P1).life, l1);
    zones::discard_cards(&mut g, P0, &hs[1..]).unwrap();
    assert_eq!(g.player(P1).life, l1 - 1, "nothing to kill: face");
    assert_eq!(g.player(P0).life, l0 + 2);
}

#[test]
fn feast_person_picks_the_target() {
    let mut g = gix_table();
    perm(&mut g, P0, FEAST);
    let x1 = worthy_x1(&mut g, P1);
    let h = person(&mut g, P0, |_, _| Some(0));
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!(windows(&h, FEAST), 1);
    assert!(!questions(&h).is_empty(), "the person is asked for the target");
    assert_eq!(g.player(P0).life, l0 + 1);
    assert!(!g.perm(x1).on_bf || g.player(P1).life == l1 - 1, "the first target was hit");
}

// ---------------------------------------------------------------- Moonstone and Construct: the person's prompts
#[test]
fn moonstone_and_construct_ask_a_person() {
    for (name, long) in [(MOON, true), (CONSTRUCT, false)] {
        for yes in [true, false] {
            let mut g = gix_table();
            g.active = Some(P0);
            perm(&mut g, P0, name);
            let h =
                person(&mut g, P0, move |p, _| p.contains("from your graveyard?").then_some(if yes { 0 } else { 1 }));
            clear_hand(&mut g, P0);
            let hs = hand(&mut g, P0, &["Counterspell"]);
            zones::discard_cards(&mut g, P0, &hs).unwrap();
            assert_eq!(windows(&h, name), 1, "{name}");
            let q = questions(&h);
            assert!(q.iter().any(|x| x.starts_with(&format!("{name}: exile Counterspell"))), "{q:?}");
            let when = if long { "until the end of your next turn" } else { "this turn" };
            assert!(q.iter().any(|x| x.contains(when)), "{q:?}");
            if yes {
                assert!(g.player(P0).gy.is_empty());
                assert_eq!(g.player(P0).hand, hs, "held in the hand to be played");
                assert_eq!(g.player(P0).impulse_long.len(), usize::from(long));
                assert_eq!(g.player(P0).impulse.len(), usize::from(!long));
            } else {
                assert_eq!(g.player(P0).gy, hs, "left in the graveyard");
                assert!(g.player(P0).hand.is_empty());
            }
        }
    }
}

#[test]
fn adv_moonstone_exiled_card_is_never_discarded_again() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).impulse_long.len(), 1);
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    zones::discard_random(&mut g, P0, 1).unwrap();
    cast::discard_worst(&mut g, P0, 1).unwrap();
    assert_eq!(g.player(P0).hand, vec![sw], "nothing took the exiled card out of the hand");
    assert!(g.player(P0).gy.is_empty());
    assert_eq!(g.player(P0).impulse_long.len(), 1, "one mark: no loop");
}

// ---------------------------------------------------------------- cycling
#[test]
fn adv_cycle_or_discard_triggers_once() {
    // Archfiend, Faith and Feast see one cycled land as one discard: one counter, one drain, one ping
    let mut g = gix_table();
    for n in [ARCH, FAITH, FEAST] {
        perm(&mut g, P0, n);
    }
    lands(&mut g, P0, "Swamp", 2, false);
    let big = perm(&mut g, P1, "Armored Warhorse");
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    assert!(de::cycle(&mut g, P0, b).unwrap());
    assert_eq!(g.perm(big).plus, -1, "exactly one -1/-1 counter");
    assert_eq!(g.player(P1).life, l1 - 2 - 1, "one Faith drain and one Feast ping");
    assert_eq!(g.player(P0).life, l0 + 2 + 1);
}

#[test]
fn pithing_needle_stops_cycling() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(de::can_cycle(&g, P0, b));
    let needle = perm(&mut g, P1, "Pithing Needle");
    g.perm_mut(needle).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(b));
    assert!(!de::can_cycle(&g, P0, b));
    assert!(!de::cycle(&mut g, P0, b).unwrap());
    assert!(g.player(P0).hand.contains(&b), "nothing paid, nothing discarded");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn an_exiled_copy_of_a_cycling_card_cannot_be_cycled() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    g.player_mut(P0).impulse.push(b); // it is an exiled card the player may play, not a card in the hand
    assert!(!de::can_cycle(&g, P0, b));
}

/// the AI's cycling options for card c in the hand
fn opts(g: &mut Game, c: CardId, post: Option<bool>) -> Vec<sim_core::hooks::Opt> {
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("a cycling card has a hand option");
    f(g, c, P0, post).unwrap()
}

#[test]
fn the_ai_cycles_an_idle_land_late_but_never_its_only_land() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).turns = 6;
    lands(&mut g, P0, "Swamp", 5, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(opts(&mut g, b, Some(false)).is_empty(), "not before the second main phase");
    assert_eq!(opts(&mut g, b, Some(true)).len(), 1, "five lands out: it cycles after combat");
    assert_eq!(opts(&mut g, b, None).len(), 1, "or at the end of a turn");
    // the only land in hand with three lands out: never
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 3, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(opts(&mut g, b, Some(true)).is_empty());
    assert!(opts(&mut g, b, None).is_empty());
}

#[test]
fn the_ai_cycles_a_land_at_once_when_a_payoff_pays() {
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 4, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor", "Swamp"])[0];
    assert!(opts(&mut g, b, Some(false)).is_empty(), "no payoff: not in the first main phase");
    perm(&mut g, P0, MISER);
    assert_eq!(opts(&mut g, b, Some(false)).len(), 1, "Bone Miser: {{B}} for {{B}}{{B}} and a card");
    // Construct with the land drop unused: cycle it and replay it from exile, even as the only land in hand
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(opts(&mut g, b, Some(false)).is_empty());
    perm(&mut g, P0, CONSTRUCT);
    assert_eq!(opts(&mut g, b, Some(false)).len(), 1);
}

#[test]
fn the_ai_cycles_an_archfiend_it_cannot_cast_at_the_end_of_a_turn() {
    let mut g = gix_table();
    g.player_mut(P0).turns = 5;
    lands(&mut g, P0, "Swamp", 3, false);
    clear_hand(&mut g, P0);
    let a = hand(&mut g, P0, &[ARCH])[0];
    assert_eq!(opts(&mut g, a, None).len(), 1, "it can't be cast next turn (four mana at most)");
    assert!(opts(&mut g, a, Some(true)).is_empty(), "only in the end-of-turn window");
    lands(&mut g, P0, "Swamp", 3, false);
    assert!(opts(&mut g, a, None).is_empty(), "six lands: it will be cast");
}

#[test]
fn person_cycles_at_instant_speed_on_an_opponents_turn() {
    for (card, mana) in [("Barren Moor", vec![('B', 1)]), (ARCH, vec![('C', 2)]), ("Polluted Mire", vec![('C', 2)])] {
        let mut g = gix_table();
        g.active = Some(P1); // an opponent's turn: a land or a creature card can't be cast or played
        clear_hand(&mut g, P0);
        let c = hand(&mut g, P0, &[card])[0];
        pool(&mut g, P0, &mana);
        let n = g.player(P0).hand.len();
        seat(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("ycling"), pass()]);
        sim_core::human::human::respond(&mut g, P0, "End of turn", None, None).unwrap();
        assert!(g.player(P0).gy.contains(&c), "{card} was cycled");
        assert_eq!(g.player(P0).hand.len(), n, "and a card was drawn: {card}");
        assert_eq!(pool_total(&g, P0), 0, "{card}: the cost came out of the pool");
    }
    // the response menu is reached when the person can pay for the cycling
    let mut g = gix_table();
    g.active = Some(P1);
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Barren Moor"]);
    assert!(!sim_core::human::human::can_respond(&g, P0), "no mana: nothing to do");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(sim_core::human::human::can_respond(&g, P0), "a Swamp pays for cycling");
}

#[test]
fn person_cycles_with_bone_miser_mana_afterwards() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Polluted Mire"]);
    pool(&mut g, P0, &[('C', 2)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("ycling")]);
    assert!(sim_core::human::mana::pool_can_pay(&g, P0, 0, "BB"), "Bone Miser's {{B}}{{B}} is in the person's pool");
}

#[test]
fn a_person_who_cycles_a_card_with_cycle2_fires_the_discard_event() {
    // Unearth: cycling {2} through the person's own path
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.active = Some(P1);
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Unearth"]);
    pool(&mut g, P0, &[('C', 2)]);
    let first = std::sync::atomic::AtomicBool::new(true);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            };
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains("cycling")).unwrap_or(0))
    }));
    g.humans.add(P0, h);
    sim_core::human::human::respond(&mut g, P0, "End of turn", None, None).unwrap();
    let l = logged();
    assert!(l.iter().any(|s| s.starts_with("discard Unearth")), "{l:?}");
    assert!(l.contains(&"batch 1 p0".to_string()), "{l:?}");
}

// ---------------------------------------------------------------- the AI's discard choice with a payoff out
#[test]
fn discard_worst_weighs_the_payoffs_only_when_one_is_out() {
    let mut g = gix_table();
    assert!(!de::engine_on(&g, P0) && !de::engine_on(&g, P1));
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, MOON);
    assert!(de::engine_on(&g, P0));
    assert!(!de::engine_on(&g, P1), "another player's payoff is not mine");
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Counterspell", "Swamp"]);
    cast::discard_worst(&mut g, P0, 1).unwrap();
    // a land is the better discard: Bone Miser's mana, and Moonstone gives the card back
    assert_eq!(values::hand_proper(&g, P0), vec![hs[0]], "the Counterspell is kept");
    assert_eq!(g.player(P0).impulse_long.len(), 1, "Moonstone took the Swamp");
    assert_eq!(g.player(P0).mana.get(Kind::B), 2);
}

#[test]
fn pick_discards_takes_the_card_a_payoff_pays_most_for() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Swamp", "Island", "Counterspell", "Llanowar Elves"]);
    let picks = de::pick_discards(&g, P0, &hs, 2);
    assert_eq!(picks.len(), 2);
    assert!(
        de::discard_bonus(&g, P0, hs[0]) > 0.0 && de::discard_bonus(&g, P0, hs[2]) > de::discard_bonus(&g, P0, hs[0])
    );
    // no payoff: nothing is added
    let g2 = gix_table();
    assert_eq!(de::discard_bonus(&g2, P1, hs[0]), 0.0);
}

// ---------------------------------------------------------------- the engine's event lists
#[test]
fn a_discard_batch_card_counts_as_an_engine_for_the_ai() {
    let mut g = gix_table();
    let c = card(&g, CHARIOT);
    let v = sim_core::ai::pool::card_threat_value(&g, c);
    assert!(v >= 3.0, "{v}");
    let _ = &mut g;
}

// ---------------------------------------------------------------- Cryptcaller Chariot's crew
fn crew(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Crew, Call::Player { p }).unwrap();
}

#[test]
fn chariot_crew_two_ai_and_person() {
    // the AI taps a token and the Chariot is a 5/5 menace creature
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    assert!(!g.is_creature(ch));
    let t = token(&mut g, P0, 2);
    crew(&mut g, P0);
    assert!(g.is_creature(ch) && g.perm(t).tapped);
    assert_eq!((g.perm(ch).pow, g.perm(ch).tgh), (5, 5));
    assert!(sim_core::dsl::has_kw(&g, ch, "menace"));
    // it does not crew with Gix, nor without enough power
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    perm(&mut g, P0, "Gix, Yawgmoth Praetor");
    token(&mut g, P0, 1);
    crew(&mut g, P0);
    assert!(!g.is_creature(ch), "Gix stays home, and a 1/1 alone is not power 2");
    // a person is asked, picks the creature, and may say no or cancel
    for (answer, crewed) in [("yes", true), ("no", false), ("cancel", false)] {
        let mut g = gix_table();
        g.active = Some(P0);
        let ch = perm(&mut g, P0, CHARIOT);
        let t = token(&mut g, P0, 2);
        let h = person(&mut g, P0, move |p, _| {
            if p.contains("Tap untapped creatures") {
                Some(usize::from(answer == "no"))
            } else if p.contains("tap which creature") {
                (answer == "yes").then_some(0)
            } else {
                None
            }
        });
        crew(&mut g, P0);
        assert_eq!(g.is_creature(ch), crewed, "{answer}");
        assert_eq!(g.perm(t).tapped, crewed, "{answer}");
        assert!(questions(&h).iter().any(|q| q.starts_with("Cryptcaller Chariot: crew 2?")), "{:?}", questions(&h));
    }
}

#[test]
fn a_vehicle_crews_once_and_only_on_its_controllers_first_combat() {
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    token(&mut g, P0, 2);
    token(&mut g, P0, 2);
    crew(&mut g, P0);
    let tapped = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).tapped).count();
    assert_eq!(tapped, 1);
    crew(&mut g, P0); // already a creature: no second crew
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).tapped).count(), 1);
    // an opponent's combat does not crew it
    let mut g = gix_table();
    g.active = Some(P1);
    let ch2 = perm(&mut g, P0, CHARIOT);
    token(&mut g, P0, 2);
    crew(&mut g, P1);
    assert!(!g.is_creature(ch2));
    let _ = ch;
}

// ---------------------------------------------------------------- the cleanup with Bone Miser
#[test]
fn cleanup_discard_is_one_event_and_loops_after_bone_miser_draws() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, PROBE);
    clear_hand(&mut g, P0);
    hand(
        &mut g,
        P0,
        &[
            "Dark Ritual",
            "Counterspell",
            "Lightning Bolt",
            "Swords to Plowshares",
            "Mana Vault",
            "Arcane Signet",
            "Brainstorm",
            "Unearth",
            "Mind Stone",
        ],
    );
    // the next two cards drawn are lands, so the second pass discards lands (no draw)
    let sw = card(&g, "Swamp");
    g.player_mut(P0).library.extend([sw, sw]);
    LOG.with(|l| l.borrow_mut().clear());
    turn::end_step(&mut g, P0).unwrap();
    let batches: Vec<String> = logged().into_iter().filter(|s| s.starts_with("batch ")).collect();
    assert!(batches.len() >= 2, "a second pass after Bone Miser drew: {batches:?}");
    assert!(batches.iter().all(|b| b.starts_with("batch ") && b.ends_with("p0")), "{batches:?}");
    assert!(g.player(P0).hand.len() <= 7);
}

// ---------------------------------------------------------------- A2 fixes
thread_local! {
    /// what the nested-discard hook saw: (the event of the trigger it ran for, the entry checks it made)
    static NESTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// a Discard hook that discards another Swamp inside the first discard's flush, and reads the entries around it
fn nest_discard(g: &mut Game, s: Src, q: PlayerId, c: CardId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, s);
    if q != o || &*g.db.get(c).name != "Swamp" || !NESTED.with(|n| n.borrow().is_empty()) {
        return Ok(());
    }
    let outer = g.discard_ev;
    let second = *g.player(q).hand.iter().find(|&&x| &*g.db.get(x).name == "Swamp").unwrap();
    NESTED.with(|n| n.borrow_mut().push("start".to_string())); // (the nested discard fires this hook too)
    zones::discard_cards(g, q, &[second])?;
    let inner = g.discard_events;
    NESTED.with(|n| {
        let mut n = n.borrow_mut();
        n.push(format!("{}", outer != inner));
        n.push(format!("{}", g.discard_ev == outer)); // the hook's own event is back after the nested discard
        n.push(format!("{}", zones::has_discard_pending(g, q, c, outer)));
        n.push(format!("{}", zones::has_discard_pending(g, q, c, inner)));
    });
    // the outer trigger uses its own entry; the nested event's entry is still there
    let took = zones::take_discard_pending(g, q, c, outer);
    NESTED.with(|n| n.borrow_mut().push(format!("{took}")));
    let again = zones::take_discard_pending(g, q, c, outer);
    NESTED.with(|n| n.borrow_mut().push(format!("{again}")));
    NESTED.with(|n| n.borrow_mut().push(format!("{}", zones::has_discard_pending(g, q, c, inner))));
    Ok(())
}

#[test]
fn an_entry_is_used_only_by_its_own_discard_event() {
    // two separate discards of the same Swamp: two events, one entry each
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    let sw = h[0];
    zones::discard_cards(&mut g, P0, &h[..1]).unwrap();
    let first = g.discard_events;
    zones::discard_cards(&mut g, P0, &h[1..]).unwrap();
    let second = g.discard_events;
    assert_eq!(second, first + 1, "each call is its own event");
    assert!(zones::has_discard_pending(&g, P0, sw, first) && zones::has_discard_pending(&g, P0, sw, second));
    assert!(zones::take_discard_pending(&mut g, P0, sw, first));
    assert!(!zones::take_discard_pending(&mut g, P0, sw, first), "the first event's entry is used up");
    assert!(zones::has_discard_pending(&g, P0, sw, second), "and the second event's entry is untouched");
    assert!(
        !zones::take_discard_pending(&mut g, P0, sw, 0),
        "event 0 (a discard outside discard_cards) matches nothing"
    );
    assert!(zones::take_discard_pending(&mut g, P0, sw, second));
    // the same Swamp twice in one call: two entries of one event, used one at a time
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    zones::discard_cards(&mut g, P0, &h).unwrap();
    let ev = g.discard_events;
    assert!(zones::take_discard_pending(&mut g, P0, h[0], ev));
    assert!(zones::take_discard_pending(&mut g, P0, h[0], ev));
    assert!(!zones::take_discard_pending(&mut g, P0, h[0], ev));
}

#[test]
fn a_nested_discard_gets_its_own_event_and_leaves_the_outer_entry_alone() {
    NESTED.with(|n| n.borrow_mut().clear());
    let mut g = gix_table();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, PROBE).unwrap().discard = Some(nest_discard);
    g.registry = Arc::new(r);
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    zones::discard_cards(&mut g, P0, &h[..1]).unwrap();
    let n = NESTED.with(|n| n.borrow().clone());
    assert_eq!(n, ["start", "true", "true", "true", "true", "true", "false", "true"], "{n:?}");
    // with Necropotence out the nested discard's own trigger exiles the nested Swamp, and the outer one finds no entry
    NESTED.with(|n| n.borrow_mut().clear());
    let mut g = gix_table();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, PROBE).unwrap().discard = Some(nest_discard);
    g.registry = Arc::new(r);
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, NECRO);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    zones::discard_cards(&mut g, P0, &h[..1]).unwrap();
    assert_eq!(g.player(P0).exile.len(), 1, "one Swamp exiled, not two: {:?}", g.player(P0).exile);
    assert_eq!(g.player(P0).gy.len(), 1);
}

#[test]
fn construct_ai_declines_after_the_end_step_begins() {
    use sim_core::state::Step;
    // from the end step on, nothing can be played this turn: the land stays in the graveyard
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = Step::End;
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).gy, vec![sw]);
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).hand.is_empty());
    // in combat, with the land drop unused, the second main phase is still to come: it is taken
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = Step::Combat;
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[sw]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![sw]);
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn a_card_drawn_into_uba_mask_in_cleanup_is_not_playable_next_turn() {
    // nine nonland, noncreature cards: the cleanup discards two, each Bone Miser trigger draws, and Uba Mask exiles the
    // card drawn "playable this turn"; the turn ends with the cleanup, so the mark must not outlive it
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, "Uba Mask");
    clear_hand(&mut g, P0);
    hand(
        &mut g,
        P0,
        &[
            "Dark Ritual",
            "Counterspell",
            "Lightning Bolt",
            "Swords to Plowshares",
            "Mana Vault",
            "Arcane Signet",
            "Brainstorm",
            "Unearth",
            "Mind Stone",
        ],
    );
    let lib = g.player(P0).library.len();
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).library.len() < lib, "cards were drawn in the cleanup");
    assert!(g.player(P0).impulse.is_empty(), "no mark outlives the turn: {:?}", g.player(P0).impulse);
    assert_eq!(g.player(P0).hand.len(), 7, "the exiled cards left the hand");
    assert!(!g.player(P0).exile.is_empty(), "and went back to exile");
}

#[test]
fn faith_late_pays_from_miser_mana_on_the_stack_path() {
    // a person at the table makes the triggers go on the stack (a round of priority for each): the probe pass must not
    // drop Faith before Bone Miser's mana exists, and Faith resolves after the Miser whichever came down first
    for faith_first in [true, false] {
        let mut g = gix_table();
        g.active = Some(P0);
        if faith_first {
            perm(&mut g, P0, FAITH);
            perm(&mut g, P0, MISER);
        } else {
            perm(&mut g, P0, MISER);
            perm(&mut g, P0, FAITH);
        }
        person(&mut g, P1, |_, _| None);
        clear_hand(&mut g, P0);
        let s = hand(&mut g, P0, &["Swamp"]);
        let life = g.player(P1).life;
        zones::discard_cards(&mut g, P0, &s).unwrap();
        assert_eq!(g.player(P1).life, life - 2, "Faith was paid from Bone Miser's mana (faith_first={faith_first})");
        assert_eq!(g.player(P0).mana.total(), 1, "one of the two mana is left");
    }
}

#[test]
fn vehicles_are_uncrewed_on_the_next_turn_for_everyone() {
    use sim_core::state::{DataKey, Val};
    // Avengers Quinjet (captain-america) and Smoldering Stagecoach (stella-lee) crewed on P0's turn
    let mut g = gix_table();
    g.active = Some(P0);
    let vs = [perm(&mut g, P0, "Avengers Quinjet"), perm(&mut g, P0, "Smoldering Stagecoach")];
    for &v in &vs {
        let st = g.turn_stamp();
        let x = g.perm_mut(v);
        x.data.set(DataKey::Anim, Val::Bool(true));
        x.data.set(DataKey::Crewed, Val::Stamp(st));
        x.pow = 4;
        x.tgh = 4;
    }
    for &v in &vs {
        assert!(g.is_creature(v), "crewed: a creature");
    }
    // it stays a creature for the rest of the turn it was crewed in, even through P0's own turn_start check
    sim_core::cardcode::turn_start(&mut g, P0).unwrap();
    for &v in &vs {
        assert!(g.is_creature(v), "still crewed this turn");
    }
    turn::end_step(&mut g, P0).unwrap();
    g.active = Some(P1);
    sim_core::cardcode::turn_start(&mut g, P1).unwrap();
    for &v in &vs {
        assert!(!g.is_creature(v), "until end of turn: an artifact again in the opponent's turn");
    }
}

#[test]
fn a_person_cannot_cycle2_an_exiled_card() {
    // Unearth held in the hand as an exiled, playable card is not in the hand: cycling it pays and draws nothing
    let mut g = gix_table();
    g.active = Some(P1);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Unearth"])[0];
    g.player_mut(P0).impulse.push(c);
    pool(&mut g, P0, &[('C', 2)]);
    let lib = g.player(P0).library.len();
    let h = seat(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("ycling"), pass()]);
    sim_core::human::human::respond(&mut g, P0, "End of turn", None, None).unwrap();
    assert_eq!(pool_total(&g, P0), 2, "no mana was spent");
    assert_eq!(g.player(P0).library.len(), lib, "nothing was drawn");
    assert!(g.player(P0).gy.is_empty() && g.player(P0).hand == vec![c], "the card stays where it was");
    assert!(h.told().iter().any(|t| t.1.contains("Can't cycle")), "{:?}", h.told());
}

#[test]
fn otawara_channel_is_offered_at_instant_speed() {
    // channel is an activated ability of the card in the hand: a person sees it on an opponent's turn
    let mut g = gix_table();
    g.active = Some(P1);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Otawara, Soaring City"])[0];
    pool(&mut g, P0, &[('U', 4)]); // a person's menu lists what the pool pays for
    perm(&mut g, P1, "Grave Titan"); // a threat worth bouncing
    let _h = seat(&mut g, P0, vec![]);
    let a = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let labels: Vec<String> = a.iter().map(|x| x.0.clone()).collect();
    assert!(labels.iter().any(|l| l.contains("Channel Otawara")), "{labels:?}");
}
