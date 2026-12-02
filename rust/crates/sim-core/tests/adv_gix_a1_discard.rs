//! Adversarial tests for the Gix discard engine, batch A1 (an independent reviewer's tests, not the author's): the
//! restructured `zones::discard_cards`, `choose_discards`, the held trigger queue, the cleanup loop, the `hand_proper`
//! guard, Necropotence as a trigger, Tergrid with batched discards, the compiled "each opponent discards" fix (L2),
//! the decks that already had a `Discard` hook, and the events.
//!
//! A test that passes stays and is named for what it protects. A test that exposes a defect carries
//! `#[ignore = "A1 defect: ..."]`; run them with `-- --ignored`. Probe hooks sit on Sol Ring (the same style as
//! `cards_gix_discard.rs`) and write to a thread-local log; a `CardId` is a card DEFINITION (two Swamps are the same id).

mod play_common;
use play_common::*;
use sim_core::engine::{cast, repl, turn, values, zones};
use sim_core::flow::{Res, Stop};
use sim_core::hooks::{Event, Registry, Src};
use sim_core::ids::CardId;
use sim_core::state::Ctx;
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
const HOOK2: &str = "Arcane Signet";
const NECRO: &str = "Necropotence";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// draw this many cards in the next batch hook of the probe
    static DRAW_NEXT: RefCell<u32> = const { RefCell::new(0) };
    /// the HOOK2 batch hook discards one more card once, when set
    static REENTER: RefCell<bool> = const { RefCell::new(false) };
    /// the HOOK2 batch hook draws this many cards every time it fires
    static ALWAYS_DRAW: RefCell<u32> = const { RefCell::new(0) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn count(prefix: &str) -> usize {
    logged().iter().filter(|s| s.starts_with(prefix)).count()
}

fn zone_of(g: &Game, q: PlayerId, c: CardId) -> &'static str {
    let pl = g.player(q);
    if pl.gy.contains(&c) {
        "gy"
    } else if pl.exile.contains(&c) {
        "exile"
    } else if pl.library.contains(&c) {
        "library"
    } else if pl.hand.contains(&c) {
        "hand"
    } else {
        "elsewhere"
    }
}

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
        zones::draw(g, q, n, false)?;
    }
    Ok(())
}

fn probe_gy(g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let names: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    log(format!("togy p{} {}", q.0, names.join("+")));
    Ok(())
}

/// HOOK2's batch hook: once (when REENTER is set), discards one more card of the same player; and draws ALWAYS_DRAW cards
fn hook2_batch(g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    log(format!("hook2 batch {} p{}", cards.len(), q.0));
    if REENTER.with(|r| std::mem::take(&mut *r.borrow_mut())) {
        let more = values::hand_proper(g, q);
        if let Some(&c) = more.first() {
            zones::discard_cards(g, q, &[c])?;
        }
    }
    let n = ALWAYS_DRAW.with(|d| *d.borrow());
    if n > 0 {
        zones::draw(g, q, n, false)?;
    }
    Ok(())
}

/// a run-now Discard hook that fails: the game stops
fn failing_discard(_g: &mut Game, _s: Src, _q: PlayerId, _c: CardId) -> Res {
    Err(Stop::OutOfWork)
}

fn table_hooks(keys: &[&str], seed: u64, f: impl FnOnce(&mut Registry, &sim_core::cards::CardDb)) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    DRAW_NEXT.with(|d| *d.borrow_mut() = 0);
    REENTER.with(|d| *d.borrow_mut() = false);
    ALWAYS_DRAW.with(|d| *d.borrow_mut() = 0);
    let mut g = table_with(keys, seed, 40);
    let db = g.db.clone();
    let mut r = sim_core::impls::registry(&db).unwrap();
    let c = r.card(&db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.discard_batch = Some(probe_batch);
    c.cards_to_gy = Some(probe_gy);
    let c = r.card(&db, HOOK2).unwrap();
    c.discard_batch = Some(hook2_batch);
    f(&mut r, &db);
    g.registry = Arc::new(r);
    g
}

fn table_with_probe(keys: &[&str], seed: u64) -> Game {
    table_hooks(keys, seed, |_, _| {})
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

fn on_bf(g: &Game, name: &str) -> usize {
    g.players.iter().map(|pl| pl.perms.iter().chain(pl.lands.iter()).filter(|&&m| g.perm(m).name == name).count()).sum()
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

// ======================================================== 1. choose_discards
#[test]
fn choose_discards_restores_the_hand_in_order_and_never_offers_an_exiled_card() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Dark Ritual", "Counterspell", "Island", "Lightning Bolt", "Swords to Plowshares"]);
    g.player_mut(P1).impulse.push(hs[2]); // the Island is exiled and playable
    let cmd = g.player(P1).cmd;
    g.player_mut(P1).cmd_in_zone = false;
    g.player_mut(P1).hand.insert(1, cmd); // a commander in hand (Command Beacon)
    let before = g.player(P1).hand.clone();
    let seen: RefCell<Vec<Vec<CardId>>> = RefCell::new(vec![]);
    let picks = zones::choose_discards(&mut g, P1, 3, |_, h| {
        seen.borrow_mut().push(h.to_vec());
        h.last().copied()
    });
    assert_eq!(g.player(P1).hand, before, "the hand is back, in its order");
    assert_eq!(picks.len(), 3);
    let seen = seen.into_inner();
    assert_eq!(seen[0].len(), 5, "hand_proper: six cards in the hand minus the exiled Island");
    assert!(seen.iter().all(|l| !l.contains(&hs[2])), "the exiled card is never offered");
    assert_eq!(seen[1].len(), 4, "the earlier pick is out of the hand while the next is chosen");
    assert_eq!(seen[2].len(), 3);
    // a chooser with nothing to say, and n beyond the hand
    assert!(zones::choose_discards(&mut g, P1, 3, |_, _| None).is_empty());
    assert_eq!(g.player(P1).hand, before);
    let all = zones::choose_discards(&mut g, P1, 50, |_, h| h.first().copied());
    assert_eq!(all.len(), 5, "only the cards really in the hand");
    assert_eq!(g.player(P1).hand, before);
}

#[test]
fn choose_discards_never_returns_a_card_twice() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &NINE);
    // a chooser that always asks for the first card it is shown
    let picks = zones::choose_discards(&mut g, P1, 5, |_, h| h.first().copied());
    let mut sorted: Vec<u16> = picks.iter().map(|c| c.0).collect();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 5, "five distinct cards: {:?}", names(&g, &picks));
}

#[test]
fn discard_worst_batch_equals_sequential_with_agent_stolen_and_exiled_cards_in_the_hand() {
    for seed in 1..=6u64 {
        for n in 1..=3u32 {
            let mut a = table_with_probe(&["gix", "sheoldred"], seed);
            let mut b = table_with_probe(&["gix", "sheoldred"], seed);
            for g in [&mut a, &mut b] {
                g.player_mut(P1).hand.clear();
                let hs = hand(g, P1, &NINE);
                let extra = hand(g, P1, &["Birds of Paradise", "Demonic Tutor"]);
                g.player_mut(P1).impulse.push(extra[0]);
                g.player_mut(P1).stolen.insert(extra[1], P0);
                let agent = take(g, P1, "Forest");
                zones::agent_take(g, P1, P0, agent); // (puts the card in P1's hand itself)
                lands(g, P1, "Swamp", 2, false);
                let _ = hs;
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

// ======================================================== 4. the hand_proper guard
#[test]
fn stolen_and_agent_cards_are_never_discarded_by_any_chooser() {
    for seed in 1..=4u64 {
        let mut g = table_with_probe(&["gix", "sheoldred"], seed);
        perm(&mut g, P0, PROBE);
        g.player_mut(P1).hand.clear();
        let real = hand(&mut g, P1, &["Counterspell"])[0];
        let stolen = hand(&mut g, P1, &["Dark Ritual"])[0];
        g.player_mut(P1).stolen.insert(stolen, P0);
        let agent = take(&mut g, P1, "Lightning Bolt");
        zones::agent_take(&mut g, P1, P0, agent); // (puts the card in P1's hand itself)
        zones::discard_cards(&mut g, P1, &[stolen, agent]).unwrap();
        assert!(g.player(P1).gy.is_empty(), "discard_cards skips them: {:?}", gy_names(&g, P1));
        assert_eq!(values::hand_count(&g, P1), 1);
        zones::discard_random(&mut g, P1, 5).unwrap();
        assert_eq!(g.player(P1).gy, vec![real], "seed {seed}");
        assert!(g.player(P1).hand.contains(&stolen) && g.player(P1).hand.contains(&agent));
        // nothing real left: nothing happens, nothing loops, no index
        cast::discard_worst(&mut g, P1, 3).unwrap();
        zones::discard_random(&mut g, P1, 3).unwrap();
        assert_eq!(g.player(P1).gy, vec![real]);
        assert_eq!(count("batch "), 1, "{:?}", logged());
    }
}

#[test]
fn a_person_with_only_exiled_cards_in_hand_is_asked_nothing() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let ex = hand(&mut g, P1, &["Dark Ritual"])[0];
    g.player_mut(P1).impulse.push(ex);
    let h = seat(&mut g, P1, vec![pick(0)]);
    cast::discard_worst(&mut g, P1, 2).unwrap();
    assert!(h.asked().is_empty(), "no prompt for a discard with no card to discard: {:?}", h.asked());
    assert!(g.player(P1).hand.contains(&ex) && g.player(P1).gy.is_empty());
}

#[test]
fn discard_random_zero_and_beyond_the_hand_make_the_old_loops_rng_calls() {
    let mut a = gix_table();
    let mut b = gix_table();
    for g in [&mut a, &mut b] {
        g.player_mut(P1).hand.clear();
        hand(g, P1, &["Island", "Dark Ritual"]);
    }
    zones::discard_random(&mut a, P1, 0).unwrap();
    assert_eq!(a.rng.below(1_000_000), b.rng.below(1_000_000), "n = 0 draws no random number");
    assert_eq!(a.player(P1).hand.len(), 2);
    assert_eq!(count("batch "), 0);
    // five asked of two cards: two picks, two RNG calls, then it stops (the old loop's `if h > 0`)
    zones::discard_random(&mut a, P1, 5).unwrap();
    for _ in 0..2 {
        let n = b.player(P1).hand.len() as u64;
        let i = b.rng.below(n) as usize;
        zones::discard_index(&mut b, P1, i).unwrap();
    }
    assert_eq!(a.rng.below(1_000_000), b.rng.below(1_000_000));
    assert!(a.player(P1).hand.is_empty() && b.player(P1).hand.is_empty());
}

// ======================================================== 4/1. the same card id twice (a CardId is a definition)
// Moonstone / Containment Construct (A2) exile a discarded card with "you may play it": the exiled card is held in the
// hand in `impulse` BY ID. A second copy of the same card (two Swamps) is a real card in the hand, but hand_proper
// filters by id and hides it.
#[test]
#[ignore = "A1 defect: hand_proper hides a real card when an exiled-and-playable copy of the same card id is also in hand (ids are definitions)"]
fn adv_dup_id_exiled_copy_hides_the_real_copy_from_discard_worst() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let sw = hand(&mut g, P1, &["Swamp", "Swamp"])[0];
    g.player_mut(P1).impulse.push(sw); // ONE of the two Swamps is the exiled card
    assert_eq!(values::hand_count(&g, P1), 1, "one real Swamp in the hand");
    cast::discard_worst(&mut g, P1, 1).unwrap();
    assert_eq!(g.player(P1).gy.len(), 1, "the real Swamp is discarded");
}

#[test]
#[ignore = "A1 defect: hand_proper hides a real card when an exiled-and-playable copy of the same card id is also in hand (ids are definitions)"]
fn adv_dup_id_exiled_copy_hides_the_real_copy_from_discard_cards_and_random() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let sw = hand(&mut g, P1, &["Swamp", "Swamp"])[0];
    g.player_mut(P1).impulse.push(sw);
    zones::discard_cards(&mut g, P1, &[sw]).unwrap();
    assert_eq!(g.player(P1).gy.len(), 1, "discard_cards of the real Swamp");
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    let sw = hand(&mut g, P1, &["Swamp", "Swamp"])[0];
    g.player_mut(P1).impulse_long.push((sw, 3));
    zones::discard_random(&mut g, P1, 1).unwrap();
    assert_eq!(g.player(P1).gy.len(), 1, "discard_random with an impulse_long copy");
}

#[test]
#[ignore = "A1 defect: hand_proper hides a real card when an exiled-and-playable copy of the same card id is also in hand (ids are definitions)"]
fn adv_dup_id_cleanup_counts_the_real_copy() {
    // eight real cards (a Swamp among them) and the exiled-and-playable Swamp: the hand is over seven
    let mut g = gix_table();
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &NINE[..8]);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    assert_eq!(hs[1], sw, "the same id as the Swamp already in hand");
    let t = g.player(P0).turns + 5;
    g.player_mut(P0).impulse_long.push((sw, t)); // Moonstone / Prosper style: kept past this end step
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 8, "eight real cards: one is discarded at cleanup (and the exiled copy stays)");
}

// ======================================================== 2. the held queue
#[test]
fn a_hook_that_discards_again_runs_cleanly_and_leaves_nothing_held() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, HOOK2);
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Dark Ritual", "Counterspell", "Island", "Swamp"]);
    REENTER.with(|r| *r.borrow_mut() = true);
    let two: Vec<CardId> = g.player(P1).hand[..2].to_vec();
    zones::discard_cards(&mut g, P1, &two).unwrap();
    assert_eq!(g.resolving, 0, "no hold is left raised");
    assert!(g.trig_queue.is_empty());
    assert_eq!(g.player(P1).hand.len(), 1, "two discarded, then the hook's own discard");
    assert_eq!(g.player(P1).gy.len(), 3);
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("hook2 batch")).count(), 2, "{l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("batch ")).count(), 2, "the probe saw both events: {l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("discard ")).count(), 3, "{l:?}");
}

#[test]
fn a_failing_run_now_hook_does_not_leave_the_hold_raised() {
    let mut g = table_hooks(&["gix", "sheoldred"], 7, |r, db| {
        let c = r.card(db, HOOK2).unwrap();
        c.discard = Some(failing_discard);
        *c = c.at_once(Event::Discard);
    });
    perm(&mut g, P0, HOOK2);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Dark Ritual", "Counterspell"]);
    let r = zones::discard_cards(&mut g, P1, &hs);
    assert!(matches!(r, Err(Stop::OutOfWork)), "{r:?}");
    assert_eq!(g.resolving, 0, "resolving_with released the hold on the early return");
}

#[test]
fn liliana_plus_two_players_the_active_players_trigger_resolves_first() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    hand(&mut g, P0, &["Dark Ritual", "Island"]);
    hand(&mut g, P1, &["Counterspell", "Swamp"]);
    repl::resolving_with(&mut g, |g| sim_core::impls::t3::lotv_plus(g, P0, li)).unwrap();
    let l: Vec<String> = logged().into_iter().filter(|s| s.starts_with("discard ")).collect();
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(l[0].contains(" p0 ") && l[1].contains(" p1 "), "APNAP: the active player's trigger first: {l:?}");
    assert!(l.iter().all(|s| s.contains("-> gy")), "{l:?}");
}

// ======================================================== 3. the cleanup loop
#[test]
fn cleanup_ends_when_every_pass_draws_more_cards_than_it_discards() {
    // a payoff that draws two for every discard event: the hand is over seven after each pass. The loop is bounded by
    // the engine's step budget (and the library), never a hang
    let mut g = gix_table();
    perm(&mut g, P0, HOOK2);
    g.active = Some(P0);
    g.work_cap = g.work + 400;
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &NINE);
    ALWAYS_DRAW.with(|d| *d.borrow_mut() = 2);
    let r = turn::end_step(&mut g, P0);
    assert!(r.is_err() || values::hand_count(&g, P0) <= 7 || !g.player(P0).alive, "{r:?}");
}

#[test]
#[ignore = "A1 defect: a person's cleanup is one pass, so a payoff that draws during it leaves the hand over seven (the AI loops; CR 514.3a)"]
fn adv_person_cleanup_loops_while_over_seven() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.active = Some(P0);
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(|r| {
            if r.prompt.contains("iscard") && !r.choices.is_empty() { Answer::Pick(0) } else { Answer::Decline }
        })),
    );
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &NINE);
    DRAW_NEXT.with(|d| *d.borrow_mut() = 2); // a payoff that draws two (Bone Miser) on the first discard event
    turn::end_step(&mut g, P0).unwrap();
    assert!(count("batch 2 p0") >= 1, "the discard event happened: {:?}", logged());
    assert_eq!(g.player(P0).hand.len(), 7, "discarded down again after the draw");
}

// ======================================================== 5. Necropotence
#[test]
fn two_necropotences_exile_the_card_once() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert!(g.player(P0).gy.is_empty());
    assert_eq!(g.player(P0).exile.len(), 2, "each card exiled once, none lost or doubled");
}

#[test]
fn an_opponents_necropotence_does_not_take_your_discard() {
    let mut g = gix_table();
    perm(&mut g, P1, NECRO);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!(g.player(P0).gy, hs);
    assert!(g.player(P0).exile.is_empty() && g.player(P1).exile.is_empty());
}

#[test]
fn a_phased_out_or_neutered_necropotence_exiles_nothing() {
    for neutered in [false, true] {
        let mut g = gix_table();
        let m = perm(&mut g, P0, NECRO);
        if neutered {
            g.perm_mut(m).neutered = true;
        } else {
            g.perm_mut(m).phased = true;
        }
        g.player_mut(P0).hand.clear();
        let hs = hand(&mut g, P0, &["Dark Ritual"]);
        zones::discard_cards(&mut g, P0, &hs).unwrap();
        assert_eq!(g.player(P0).gy, hs, "neutered {neutered}");
        assert!(g.player(P0).exile.is_empty());
    }
}

#[test]
fn necropotence_and_a_discarded_blightsteel_no_card_in_two_places() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Blightsteel Colossus", "Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert!(g.player(P0).library.contains(&hs[0]), "shuffled into the library, not exiled");
    assert!(!g.player(P0).exile.contains(&hs[0]) && !g.player(P0).gy.contains(&hs[0]));
    assert_eq!(g.player(P0).exile.len(), 1, "only the Dark Ritual");
}

#[test]
fn a_necropotence_cleanup_after_the_delivery_exiles_every_discard_and_keeps_seven() {
    // the end step's delivery put cards in hand; the cleanup then discards the excess, each exiled by the trigger
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, PROBE);
    g.active = Some(P0);
    g.player_mut(P0).life = 40;
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &NINE[..7]);
    let cs = [take(&mut g, P0, "Mana Vault"), take(&mut g, P0, "Dark Ritual")];
    let turns = g.player(P0).turns;
    g.player_mut(P0).necro_wait.extend(cs.iter().map(|&c| (c, turns)));
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 7);
    assert!(g.player(P0).gy.is_empty(), "{:?}", gy_names(&g, P0));
    assert_eq!(g.player(P0).exile.len(), 2);
    assert_eq!(count("discard "), 2, "the probe saw each discard: {:?}", logged());
}

// ======================================================== 7. Tergrid
#[test]
fn two_tergrids_take_a_discarded_card_once() {
    let mut g = table_with_probe(&["gix", "sheoldred", "urdragon"], 7);
    perm(&mut g, P0, TERGRID);
    perm(&mut g, P2, TERGRID);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Mana Vault", "Arcane Signet", "Island"]);
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(on_bf(&g, "Mana Vault"), 1, "one copy, not one for each Tergrid");
    assert_eq!(on_bf(&g, "Arcane Signet"), 1);
    assert!(g.player(P1).gy.is_empty(), "{:?}", gy_names(&g, P1));
}

#[test]
fn tergrid_and_necropotence_never_put_one_card_in_two_places() {
    // the discarder's own Necropotence loses to the inline steal (L9); the card is on the battlefield only
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    perm(&mut g, P1, NECRO);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Mana Vault", "Dark Ritual"]);
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(on_bf(&g, "Mana Vault"), 1);
    assert!(g.player(P1).exile.contains(&hs[1]) && !g.player(P1).exile.contains(&hs[0]));
    assert!(g.player(P1).gy.is_empty());
}

#[test]
fn a_commander_discard_is_not_stolen_and_not_exiled() {
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    perm(&mut g, P1, NECRO);
    let cmd = g.player(P1).cmd;
    g.player_mut(P1).cmd_in_zone = false;
    g.player_mut(P1).hand.push(cmd);
    let before = g.player(P0).perms.len();
    zones::discard_cards(&mut g, P1, &[cmd]).unwrap();
    assert!(g.player(P1).cmd_in_zone);
    assert_eq!(g.player(P0).perms.len(), before);
    assert!(g.player(P1).exile.is_empty() && g.player(P1).gy.is_empty());
}

// ======================================================== 9. the events
#[test]
fn cards_to_gy_is_for_the_cards_that_reached_a_graveyard_only_commander() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &[cmd, hs[0]]).unwrap();
    let l = logged();
    assert_eq!(count("discard "), 2, "Discard for the commander too: {l:?}");
    assert!(l.contains(&"togy p0 Dark Ritual".to_string()), "CardsToGy names only the card in the graveyard: {l:?}");
    assert!(l.contains(&"batch 2 p0".to_string()), "{l:?}");
    // a commander alone: no CardsToGy at all
    LOG.with(|l| l.borrow_mut().clear());
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    zones::discard_cards(&mut g, P0, &[cmd]).unwrap();
    assert_eq!(count("togy"), 0, "{:?}", logged());
    assert_eq!(count("batch 1"), 1);
}

#[test]
#[ignore = "A1 defect: CardsToGy lists a discarded Blightsteel Colossus, which is shuffled into the library and reached no graveyard (D1 step 5)"]
fn adv_cards_to_gy_leaves_out_a_discarded_blightsteel() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Blightsteel Colossus", "Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert!(g.player(P0).library.contains(&hs[0]));
    let l = logged();
    assert!(l.contains(&"togy p0 Dark Ritual".to_string()), "CardsToGy names only the Dark Ritual: {l:?}");
    assert_eq!(count("discard "), 2, "Blightsteel was still discarded: {l:?}");
}

#[test]
fn the_batch_event_lists_every_discarded_card_in_the_order_given_and_never_fires_empty() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Dark Ritual", "Counterspell", "Island"]);
    zones::discard_cards(&mut g, P1, &[hs[2], hs[0], hs[2]]).unwrap(); // the Island listed twice: it is in hand once
    assert_eq!(gy_names(&g, P1), ["Island", "Dark Ritual"]);
    assert_eq!(count("batch 2 p1"), 1, "{:?}", logged());
    assert_eq!(count("discard "), 2, "the repeated id fires once: {:?}", logged());
    // every card named is already gone: nothing fires
    LOG.with(|l| l.borrow_mut().clear());
    zones::discard_cards(&mut g, P1, &[hs[0]]).unwrap();
    assert!(logged().is_empty(), "{:?}", logged());
}

#[test]
fn two_copies_of_one_card_discarded_in_one_call_are_two_discards() {
    // a CardId is a definition: two Swamps in the hand are the same id twice
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    g.player_mut(P1).hand.clear();
    let sw = hand(&mut g, P1, &["Swamp", "Swamp", "Island"])[0];
    zones::discard_cards(&mut g, P1, &[sw, sw]).unwrap();
    assert_eq!(g.player(P1).gy.len(), 2);
    assert_eq!(g.player(P1).hand.len(), 1);
    assert_eq!(count("discard "), 2, "{:?}", logged());
    assert_eq!(count("batch 2"), 1);
}

// ======================================================== madness path unchanged
#[test]
fn markov_baron_madness_is_still_cast_from_a_discard_inside_the_hold() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Swamp", 3, false);
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Markov Baron", "Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &hs).unwrap();
    assert_eq!(on_bf(&g, "Markov Baron"), 1, "cast for its madness cost: {:?}", g.log);
    assert!(!g.player(P0).gy.contains(&hs[0]));
    assert_eq!(g.player(P0).gy, vec![hs[1]]);
    assert_eq!(g.resolving, 0);
    assert_eq!(count("batch 2 p0"), 1, "{:?}", logged());
}

// ======================================================== 8. drift: decks that already had a Discard hook
#[test]
fn per_card_payoffs_fire_once_for_each_card_of_a_batch() {
    let mut g = gix_table();
    for n in ["Sangromancer", "Liliana's Caress", "Megrim", "Geth's Grimoire", "Waste Not"] {
        perm(&mut g, P0, n);
    }
    g.player_mut(P0).life = 20;
    g.player_mut(P1).life = 40;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Swamp", "Dark Ritual", "Llanowar Elves"]);
    let (hand0, bf0) = (g.player(P0).hand.len(), g.player(P0).perms.len());
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(g.player(P0).life, 20 + 3 * 3, "Sangromancer: 3 life for each of three cards");
    assert_eq!(g.player(P1).life, 40 - 3 * 2 - 3 * 2, "Liliana's Caress and Megrim: 2 each, for each card");
    // Geth's Grimoire draws for each of the three, Waste Not draws for the noncreature nonland card
    assert_eq!(g.player(P0).hand.len(), hand0 + 3 + 1);
    assert_eq!(g.player(P0).perms.len(), bf0 + 1, "Waste Not: one Zombie for the creature card");
    assert_eq!(g.player(P0).mana.total(), 2, "Waste Not: {{B}}{{B}} for the land card");
}

#[test]
#[ignore = "A1 defect: The Gitrog Monster draws once per land card discarded; Oracle draws once for 'one or more land cards put into your graveyard' (one discard event, D1)"]
fn adv_gitrog_draws_once_for_a_batch_of_land_cards() {
    let mut g = gix_table();
    perm(&mut g, P1, "The Gitrog Monster");
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Swamp", "Island"]);
    let lib = g.player(P1).library.len();
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    assert_eq!(g.player(P1).library.len(), lib - 1, "one draw for the two land cards");
}

// ======================================================== 6. L2: opponents choose their discards
#[test]
fn smallpox_makes_each_player_choose_and_each_discard_is_its_own_event() {
    for seed in 1..=4u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        let mut b = table_with_probe(&["gix", "sheoldred"], seed);
        perm(&mut a, P0, PROBE);
        for g in [&mut a, &mut b] {
            g.player_mut(P0).hand.clear();
            g.player_mut(P1).hand.clear();
            hand(g, P0, &["Island", "Dark Ritual", "Counterspell"]);
            hand(g, P1, &NINE);
        }
        let c = hand(&mut a, P0, &["Smallpox"])[0];
        cast::cast_card(&mut a, P0, c, "hand", Ctx::default()).unwrap();
        cast::discard_worst(&mut b, P0, 1).unwrap();
        cast::discard_worst(&mut b, P1, 1).unwrap();
        let mine: Vec<String> = gy_names(&a, P0).into_iter().filter(|n| n != "Smallpox").collect();
        assert_eq!(mine, gy_names(&b, P0), "the caster chooses, seed {seed}");
        assert_eq!(gy_names(&a, P1), gy_names(&b, P1), "the opponent chooses, not at random, seed {seed}");
        assert_eq!(count("batch 1 p0") + count("batch 1 p1"), 2, "one event for each player: {:?}", logged());
    }
}

#[test]
fn a_person_opponent_is_still_asked_for_an_each_opponent_discard_and_three_players_all_choose() {
    // Rank Rat: when it enters, each opponent discards a card
    let mut g = table_with_probe(&["gix", "sheoldred", "urdragon"], 7);
    g.player_mut(P1).hand.clear();
    g.player_mut(P2).hand.clear();
    hand(&mut g, P1, &["Island", "Dark Ritual", "Counterspell"]);
    hand(&mut g, P2, &NINE);
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Counterspell")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    g.humans.add(P1, h.clone());
    let c = hand(&mut g, P0, &["Rank Rat"])[0];
    let r = cast::cast_card(&mut g, P0, c, "hand", Ctx::default());
    assert!(r.is_ok(), "{r:?} {:?}", logged());
    assert!(!h.asked().is_empty(), "the person is prompted");
    assert_eq!(gy_names(&g, P1), ["Counterspell"], "and their pick is the card discarded");
    assert_eq!(g.player(P2).gy.len(), 1, "the AI opponent discards one, by choice");
    let mut twin = table_with_probe(&["gix", "sheoldred", "urdragon"], 7);
    twin.player_mut(P2).hand.clear();
    hand(&mut twin, P2, &NINE);
    cast::discard_worst(&mut twin, P2, 1).unwrap();
    assert_eq!(gy_names(&g, P2), gy_names(&twin, P2), "the same card the AI's chooser takes");
}

#[test]
fn mind_twist_stays_random_and_is_one_batch() {
    for seed in 1..=4u64 {
        let mut a = table_with_probe(&["gix", "sheoldred"], seed);
        let mut b = table_with_probe(&["gix", "sheoldred"], seed);
        perm(&mut a, P0, PROBE);
        for g in [&mut a, &mut b] {
            g.player_mut(P1).hand.clear();
            hand(g, P1, &NINE);
        }
        let c = take(&mut a, P0, "Mind Twist");
        let resolve = a.registry.get(c).unwrap().resolve.unwrap();
        resolve(&mut a, P0, c, &Ctx { x: 4, ..Ctx::default() }).unwrap();
        let mut h = b.player(P1).hand.clone();
        let mut expect = vec![];
        for _ in 0..4 {
            let i = b.rng.below(h.len() as u64) as usize;
            expect.push(h.remove(i));
        }
        let (mut got, mut want) = (gy_names(&a, P1), names(&b, &expect));
        got.sort();
        want.sort();
        assert_eq!(got, want, "Mind Twist discards at random, seed {seed}");
        assert_eq!(count("batch 4 p1"), 1, "{:?}", logged());
    }
}

// ======================================================== counts that read the raw hand (A1 now skips the exiled card)
#[test]
#[ignore = "A1 defect: Dark Deal counts hand.len() (exiled-and-playable cards too) but discards only the cards in hand, so it draws one card too many"]
fn adv_dark_deal_draws_the_real_cards_discarded_minus_one() {
    let mut g = gix_table();
    g.player_mut(P1).hand.clear();
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P1, &["Island", "Dark Ritual", "Counterspell", "Lightning Bolt"]);
    g.player_mut(P1).impulse.push(hs[3]); // a card exiled with "you may play it", held in the hand
    let c = take(&mut g, P0, "Dark Deal");
    let resolve = g.registry.get(c).unwrap().resolve.unwrap();
    resolve(&mut g, P0, c, &Ctx::default()).unwrap();
    assert_eq!(g.player(P1).gy.len(), 3, "three real cards discarded");
    assert_eq!(values::hand_count(&g, P1), 2, "draws that many cards minus one");
}

#[test]
#[ignore = "A1 defect: Pyretic Charge counts hand.len() (exiled-and-playable cards too) for its +1/+0 per card discarded, but discards only the cards in hand"]
fn adv_pyretic_charge_pumps_for_the_cards_really_discarded() {
    let mut g = gix_table();
    let bear = perm(&mut g, P0, "Llanowar Elves");
    g.player_mut(P0).hand.clear();
    let hs = hand(&mut g, P0, &["Island", "Dark Ritual"]);
    g.player_mut(P0).impulse.push(hs[1]);
    let c = take(&mut g, P0, "Pyretic Charge");
    let resolve = g.registry.get(c).unwrap().resolve.unwrap();
    let before = g.perm(bear).eot_pt.0;
    resolve(&mut g, P0, c, &Ctx::default()).unwrap();
    assert_eq!(g.player(P0).gy.len(), 1);
    assert_eq!(g.perm(bear).eot_pt.0 - before, 1, "+1/+0 for the one card discarded");
}

// ======================================================== 9. the order of one discard event
#[test]
fn one_event_runs_per_card_hooks_then_cards_to_gy_then_the_batch_then_tergrid() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, TERGRID);
    g.player_mut(P1).hand.clear();
    let hs = hand(&mut g, P1, &["Mana Vault", "Dark Ritual"]);
    zones::discard_cards(&mut g, P1, &hs).unwrap();
    let l = logged();
    let pos = |p: &str| l.iter().position(|s| s.starts_with(p)).unwrap_or_else(|| panic!("{p}: {l:?}"));
    assert!(pos("discard Mana Vault") < pos("discard Dark Ritual"));
    assert!(pos("discard Dark Ritual") < pos("togy"));
    assert!(pos("togy") < pos("batch 2"), "{l:?}");
    // Tergrid's steal ran after the hold released? It runs inline (L9), so the hooks saw the stolen card already gone
    assert!(l[pos("discard Mana Vault")].contains("-> elsewhere"), "{l:?}");
    assert_eq!(count("togy"), 1, "CardsToGy fires once for the call: {l:?}");
}
