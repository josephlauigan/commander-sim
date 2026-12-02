//! The Gix discard engine, batch A1: one `zones::discard_cards` call is one discard event. Every card discarded fires
//! `Event::Discard`, then the call fires `Event::DiscardBatch` once ("one or more cards"), with the trigger queue held
//! while the cards move. Every discard chooser reads the cards really in the hand (`values::hand_proper`: not the
//! exiled cards held in `hand` with a permission to play them), and Necropotence is a late `Event::Discard` trigger.
//!
//! Probe hooks sit on Sol Ring (a card with no discard rules of its own) and write to a thread-local log.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, repl, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::Src;
use sim_core::ids::CardId;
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
        cast::cast_card(&mut a, P0, c, "hand", Ctx::default()).unwrap();
        // what the opponent's AI discards by choice, three cards, as one discard
        cast::discard_worst(&mut b, P1, 3).unwrap();
        assert_eq!(gy_names(&a, P1), gy_names(&b, P1), "the opponent chose its three worst cards, seed {seed}");
    }
}
