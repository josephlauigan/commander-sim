//! Adversarial tests for the Gix discard engine, batch A2 (an independent reviewer's tests, not the author's): the seven
//! discard payoffs, general cycling, the L8 fix (`Player::discard_pending`), the AI's discard choice with a payoff out,
//! Cryptcaller Chariot's crew and the person's options.
//!
//! A test that passes stays and is named for what it protects. A test that exposes a defect carries
//! `#[ignore = "A2 defect: ..."]`; run them with `-- --ignored`. Probe hooks sit on Sol Ring, Mana Vault and Arcane
//! Signet (cards with no discard rules of their own) and write to a thread-local log. A `CardId` is a card DEFINITION:
//! two Swamps are the same id.

mod play_common;
use play_common::*;
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::CardId;
use sim_core::impls::discard_engine as de;
use sim_core::state::{Ctx, LockEnd, LockKind};
use std::cell::RefCell;
use std::sync::Arc;

const ARCH: &str = de::ARCHFIEND;
const MISER: &str = de::BONE_MISER;
const CONSTRUCT: &str = de::CONSTRUCT;
const MOON: &str = de::MOONSTONE;
const FAITH: &str = de::FAITH;
const FEAST: &str = de::FEAST;
const CHARIOT: &str = de::CHARIOT;
const NECRO: &str = "Necropotence";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";
const PROBE: &str = "Sol Ring";
const VAULT: &str = "Mana Vault";
const SIGNET: &str = "Arcane Signet";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// the Signet's Discard hook discards one more card of the same player once when set
    static NEST: RefCell<bool> = const { RefCell::new(false) };
    /// the Signet's Discard hook exiles the discarded card from the graveyard (a person exiling it at instant speed)
    static EXILE_IT: RefCell<bool> = const { RefCell::new(false) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

/// logs how many lands of the discarder are untapped and what is in the pool as a Discard trigger resolves
fn probe_vault(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    let untapped = g.player(q).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    log(format!("vault {} untapped {} pool {}", g.db.get(c).name, untapped, g.player(q).mana.total()));
    Ok(())
}

/// the Signet's Discard hook: optionally discards another card, optionally exiles the discarded card
fn probe_signet(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    if NEST.with(|n| std::mem::take(&mut *n.borrow_mut())) {
        if let Some(&x) = values::hand_proper(g, q).first() {
            zones::discard_cards(g, q, &[x])?;
        }
    }
    if EXILE_IT.with(|n| std::mem::take(&mut *n.borrow_mut())) {
        let pl = g.player_mut(q);
        if let Some(i) = pl.gy.iter().position(|&x| x == c) {
            pl.gy.remove(i);
            pl.exile.push(c);
        }
    }
    Ok(())
}

/// logs whether each token that entered is tapped when this hook sees it
fn probe_tokens(g: &mut Game, _s: Src, _p: PlayerId, toks: &[sim_core::ids::PermId]) -> Res {
    for &t in toks {
        log(format!("token tapped {}", g.perm(t).tapped));
    }
    Ok(())
}

fn table4(keys: &[&str]) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    NEST.with(|n| *n.borrow_mut() = false);
    EXILE_IT.with(|n| *n.borrow_mut() = false);
    let mut g = table_with(keys, 7, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, VAULT).unwrap().discard = Some(probe_vault);
    r.card(&g.db, SIGNET).unwrap().discard = Some(probe_signet);
    r.card(&g.db, PROBE).unwrap().tokens_enter = Some(probe_tokens);
    g.registry = Arc::new(r);
    g
}

fn gix_table() -> Game {
    table4(&["gix", "sheoldred"])
}

fn zombies(g: &Game, p: PlayerId) -> Vec<sim_core::ids::PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token && g.perm(m).ttypes.contains(&"zombie")).collect()
}

fn clear_hand(g: &mut Game, p: PlayerId) {
    g.player_mut(p).hand.clear();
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
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    h
}

fn count_in(v: &[CardId], c: CardId) -> usize {
    v.iter().filter(|&&x| x == c).count()
}

// ======================================================== 1. cycling
#[test]
fn cycling_fires_one_discard_event_so_archfiend_and_faith_trigger_once() {
    let mut g = table4(&["gix", "sheoldred", "jin_gitaxias_retired", "trostani_retired"]);
    g.active = Some(P0);
    perm(&mut g, P0, ARCH);
    perm(&mut g, P0, FAITH);
    let big: Vec<_> = [P1, P2, PlayerId(3)].iter().map(|&q| perm(&mut g, q, "Armored Warhorse")).collect();
    lands(&mut g, P0, "Swamp", 3, false);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Polluted Mire"])[0];
    let life: Vec<i32> = (0..4).map(|i| g.player(PlayerId(i)).life).collect();
    assert!(de::cycle(&mut g, P0, c).unwrap());
    for (i, &m) in big.iter().enumerate() {
        assert_eq!(g.perm(m).plus, -1, "one -1/-1 counter for the one cycle (opponent {i})");
        assert_eq!(g.player(PlayerId(i as u8 + 1)).life, life[i + 1] - 2, "Faith drained once");
    }
    assert_eq!(g.player(P0).life, life[0] + 2, "and gained 2 once");
}

#[test]
fn cycling_cost_is_paid_before_the_discard_triggers_resolve() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, VAULT);
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Polluted Mire"])[0];
    assert!(de::cycle(&mut g, P0, c).unwrap());
    assert_eq!(logged(), vec!["vault Polluted Mire untapped 0 pool 0".to_string()]);
}

#[test]
fn abeyance_lock_stops_cycling_and_the_option() {
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 3, false);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Barren Moor"])[0];
    assert!(de::can_cycle(&g, P0, c));
    let st = g.turn_stamp();
    cast::add_cast_lock(&mut g, P0, LockKind::InstSorcAbilities, LockEnd::Turn(st));
    assert!(!de::can_cycle(&g, P0, c));
    assert!(!de::cycle(&mut g, P0, c).unwrap());
    assert!(g.player(P0).hand.contains(&c) && g.player(P0).gy.is_empty());
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "nothing was paid");
}

#[test]
fn a_person_is_offered_cycling_only_when_payable_and_not_needled() {
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Polluted Mire"])[0];
    let alts = |g: &mut Game| sim_core::human::alt::hand_alts(g, P0, c).unwrap();
    // seat a person so `is_human` is true
    let _h = seat(&mut g, P0, vec![]);
    assert!(alts(&mut g).is_empty(), "no mana: no option");
    pool(&mut g, P0, &[('C', 1)]);
    assert!(alts(&mut g).is_empty(), "one mana of two");
    pool(&mut g, P0, &[('C', 1)]);
    let a = alts(&mut g);
    assert_eq!(a.len(), 1, "{:?}", a.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
    assert!(a[0].0.to_lowercase().contains("cycling"));
    // Pithing Needle naming it
    let n = perm(&mut g, P1, "Pithing Needle");
    g.perm_mut(n).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
    let a = alts(&mut g);
    assert!(a.is_empty(), "a needled card has no cycling option: {a:?}");
}

#[test]
fn a_cycling_card_in_hand_is_not_cycled_by_a_mark_alone() {
    // two Barren Moors: one real, one exiled-and-playable. The real one cycles, then the exiled one cannot.
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 3, false);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Barren Moor", "Barren Moor"]);
    g.player_mut(P0).impulse.push(h[0]);
    assert!(de::can_cycle(&g, P0, h[0]), "a real copy remains");
    assert!(de::cycle(&mut g, P0, h[0]).unwrap());
    assert_eq!(g.player(P0).gy, vec![h[0]]);
    assert_eq!(g.player(P0).impulse, vec![h[0]], "the mark is still on the exiled copy");
    assert!(g.player(P0).hand.contains(&h[0]), "the exiled copy is still held");
    assert!(!de::can_cycle(&g, P0, h[0]), "the last copy is the exiled one: it cannot be cycled");
    assert!(!de::cycle(&mut g, P0, h[0]).unwrap());
}

#[test]
fn cycling_with_no_untapped_land_discards_nothing() {
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 2, true);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &[ARCH])[0];
    perm(&mut g, P0, MISER);
    assert!(!de::cycle(&mut g, P0, c).unwrap());
    assert_eq!(g.player(P0).hand, vec![c]);
    assert_eq!(g.player(P0).mana.total(), 0);
}

#[test]
fn the_ai_never_offers_cycling_when_it_cannot_pay() {
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Polluted Mire"])[0];
    lands(&mut g, P0, "Swamp", 5, true);
    for post in [None, Some(false), Some(true)] {
        let f = g.registry.get(c).and_then(|i| i.hand_options).unwrap();
        let o = f(&mut g, c, P0, post).unwrap();
        assert!(o.is_empty(), "{post:?}: {o:?}");
    }
}

// ======================================================== 2. Bone Miser
#[test]
fn bone_miser_mana_empties_at_the_end_of_the_step() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"]);
    zones::discard_cards(&mut g, P0, &s).unwrap();
    assert_eq!(g.player(P0).mana.get(Kind::B), 2);
    turn::end_step_pools(&mut g);
    assert_eq!(g.player(P0).mana.total(), 0, "{{B}}{{B}} is gone when the step ends");
}

#[test]
fn two_bone_misers_each_trigger() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp", "Llanowar Elves"]);
    zones::discard_cards(&mut g, P0, &s).unwrap();
    assert_eq!(g.player(P0).mana.get(Kind::B), 4, "two triggers for the land card");
    assert_eq!(zombies(&g, P0).len(), 2, "two for the creature card");
}

#[test]
fn bone_miser_ignores_an_opponents_discard() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P1);
    let s = hand(&mut g, P1, &["Swamp", "Llanowar Elves", "Dark Ritual"]);
    let lib = g.player(P0).library.len();
    zones::discard_cards(&mut g, P1, &s).unwrap();
    assert_eq!(g.player(P0).mana.total(), 0);
    assert!(zombies(&g, P0).is_empty() && zombies(&g, P1).is_empty());
    assert_eq!(g.player(P0).library.len(), lib);
}

#[test]
fn blightsteel_discarded_is_a_creature_card_for_miser_and_leaves_no_entry() {
    let mut g = gix_table();
    g.active = Some(P0);
    for n in [MISER, MOON, NECRO] {
        perm(&mut g, P0, n);
    }
    clear_hand(&mut g, P0);
    let b = hand(&mut g, P0, &["Blightsteel Colossus"])[0];
    zones::discard_cards(&mut g, P0, &[b]).unwrap();
    assert!(g.player(P0).library.contains(&b), "shuffled into the library, in no graveyard");
    assert_eq!(zombies(&g, P0).len(), 1, "it is a creature card that was discarded");
    assert!(g.player(P0).discard_pending.is_empty(), "no graveyard, no entry");
    assert!(g.player(P0).hand.is_empty() && g.player(P0).exile.is_empty() && g.player(P0).impulse_long.is_empty());
}

// ======================================================== 3. Moonstone and Containment Construct
#[test]
fn construct_two_swamps_two_marks_and_an_older_mark_stays() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp", "Swamp"]);
    zones::discard_cards(&mut g, P0, &s).unwrap();
    assert_eq!(g.player(P0).impulse, s, "one mark for each exiled object");
    assert_eq!(g.player(P0).hand, s);
    assert!(g.player(P0).gy.is_empty());
    assert_eq!(values::hand_count(&g, P0), 0);
}

#[test]
fn construct_on_an_opponents_turn_ends_with_that_turn() {
    let mut g = gix_table();
    g.active = Some(P1);
    perm(&mut g, P0, CONSTRUCT);
    lands(&mut g, P0, "Island", 2, false);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    zones::discard_cards(&mut g, P0, &[c]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![c], "an instant it can pay for: playable this turn");
    turn::end_step(&mut g, P1).unwrap();
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).exile, vec![c], "the permission ended with the opponent's turn");
}

#[test]
fn construct_does_not_take_a_land_on_an_opponents_turn() {
    let mut g = gix_table();
    g.active = Some(P1);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).gy, vec![s], "a land cannot be played on an opponent's turn: it is left alone");
    assert!(g.player(P0).impulse.is_empty());
}

#[test]
fn moonstone_on_an_opponents_turn_lasts_until_the_end_of_my_next_turn() {
    let mut g = gix_table();
    g.active = Some(P1);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).impulse_long.len(), 1);
    turn::end_step(&mut g, P1).unwrap(); // the opponent's end step does not end it
    assert_eq!(g.player(P0).hand, vec![s]);
    // my next turn begins (turns + 1), and its end step ends the permission
    g.player_mut(P0).turns += 1;
    g.active = Some(P0);
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).exile, vec![s]);
}

#[test]
fn two_moonstones_exile_one_discarded_card_once() {
    // one object: the second trigger finds nothing to exile
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MOON);
    perm(&mut g, P0, CONSTRUCT);
    perm(&mut g, P0, NECRO);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).impulse_long.len() + g.player(P0).impulse.len(), 1, "one mark in all");
    assert_eq!(count_in(&g.player(P0).hand, s), 1);
    assert!(g.player(P0).exile.is_empty() && g.player(P0).gy.is_empty());
}

#[test]
fn moonstone_marks_are_never_deduplicated_across_events() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    // a second Swamp (same id) is discarded in a later event while the first is still exiled
    g.player_mut(P0).hand.push(s);
    // push a real second copy: the exiled copy is the hidden one
    assert_eq!(values::hand_count(&g, P0), 1);
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).impulse_long.len(), 2, "two exiled objects, two marks");
    assert_eq!(count_in(&g.player(P0).hand, s), 2);
    assert_eq!(values::hand_count(&g, P0), 0);
}

#[test]
fn a_construct_land_is_played_as_the_land_drop_and_the_mark_is_used_up() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![s]);
    let before = g.player(P0).lands.len();
    turn::play_land(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).lands.len(), before + 1);
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).hand.is_empty());
}

#[test]
fn a_construct_spell_is_cast_and_its_mark_used_up() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    lands(&mut g, P0, "Swamp", 1, false);
    clear_hand(&mut g, P0);
    let d = hand(&mut g, P0, &["Dark Ritual"])[0];
    zones::discard_cards(&mut g, P0, &[d]).unwrap();
    assert_eq!(g.player(P0).impulse, vec![d]);
    let _ = cast::cast_card(&mut g, P0, d, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).hand.is_empty());
}

#[test]
fn construct_cleanup_discard_is_not_playable_next_turn() {
    // "you may play that card this turn": the cleanup step gives no priority, so the card is simply exiled. The end
    // step clears `impulse` BEFORE the cleanup discard (turn.rs ~1080 vs ~1120), so the mark outlives the turn.
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CONSTRUCT);
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Swamp"; 9]);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(values::hand_count(&g, P0), 7);
    assert!(g.player(P0).impulse.is_empty(), "a Construct mark must not survive the turn: {:?}", g.player(P0).impulse);
}

#[test]
fn a_flail_does_not_stop_a_person_from_cycling() {
    let mut g = gix_table();
    g.active = Some(P1);
    let flail = perm(&mut g, P1, "Conqueror's Flail");
    let host = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(flail).attached = Some(host);
    assert!(values::silenced(&g, P0), "the Flail stops P0 casting spells in P1's turn");
    let _h = seat(&mut g, P0, vec![]);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Barren Moor"])[0];
    pool(&mut g, P0, &[('B', 1)]);
    let a = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    assert_eq!(a.len(), 1, "cycling is not casting a spell");
}

// ======================================================== 4. L8: discard_pending
#[test]
fn three_older_swamps_stay_in_the_graveyard_when_two_new_ones_are_exiled() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    for _ in 0..3 {
        g.player_mut(P0).gy.push(h[0]);
    }
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(count_in(&g.player(P0).gy, h[0]), 3, "the three older Swamps are untouched");
    assert!(g.player(P0).exile.is_empty());
    assert_eq!(g.player(P0).impulse_long.len(), 2);
    assert!(g.player(P0).discard_pending.is_empty(), "both entries used up");
}

#[test]
fn a_nested_discard_during_the_flush_keeps_its_own_entry() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    perm(&mut g, P0, SIGNET);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    g.player_mut(P0).gy.push(h[0]); // an older Swamp
    NEST.with(|n| *n.borrow_mut() = true);
    zones::discard_cards(&mut g, P0, &h[..1]).unwrap();
    // two discards (the Swamp and the nested one): both exiled by Moonstone, the older Swamp stays
    assert_eq!(count_in(&g.player(P0).gy, h[0]), 1, "the older Swamp is still in the graveyard");
    assert!(g.player(P0).exile.is_empty(), "Necropotence found nothing of its events");
    assert_eq!(g.player(P0).impulse_long.len(), 2);
    assert!(g.player(P0).discard_pending.is_empty());
}

#[test]
fn a_stale_entry_lets_necropotence_exile_the_older_card() {
    // Swamp A is discarded while no exiler is out: its entry stays until cleanup. Moonstone and Necropotence then come
    // down and Swamp B is discarded. Moonstone exiles B (one entry used); Necropotence's trigger for B finds the other
    // entry and exiles Swamp A: it was not the card of this event (CR 400.7: B is a new object).
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    zones::discard_cards(&mut g, P0, &h[..1]).unwrap(); // no exiler out: stays in the graveyard
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, MOON);
    zones::discard_cards(&mut g, P0, &h[1..]).unwrap();
    assert_eq!(g.player(P0).impulse_long.len(), 1, "Moonstone took B");
    assert!(g.player(P0).exile.is_empty(), "Necropotence must not exile the older Swamp A: {:?}", g.player(P0).exile);
    assert_eq!(g.player(P0).gy, vec![h[0]]);
}

#[test]
#[ignore = "L8b (accepted by JD 2026-12-02): needs graveyard object identity"]
fn the_discarded_card_exiled_first_leaves_its_entry_for_an_older_card() {
    // the residual case of the builder's open question 2, with a probe that exiles the discarded card from the
    // graveyard before Moonstone's trigger resolves (a person's instant-speed exile, a gy-hate effect)
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, SIGNET); // placed first: its trigger goes first for the AI's order
    perm(&mut g, P0, MOON);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp"]);
    g.player_mut(P0).gy.push(h[0]); // an older Swamp
    EXILE_IT.with(|n| *n.borrow_mut() = true);
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(g.player(P0).exile, h, "the discarded Swamp was exiled by the probe");
    assert_eq!(g.player(P0).impulse_long.len(), 0, "Moonstone's card is gone: it must not take the older Swamp");
    assert_eq!(g.player(P0).gy, h, "the older Swamp is untouched");
}

#[test]
fn the_pending_list_is_cleared_at_cleanup() {
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Dark Ritual"]);
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(g.player(P0).discard_pending.len(), 2);
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).discard_pending.is_empty());
    assert!(g.player(P1).discard_pending.is_empty());
}

#[test]
fn a_same_id_card_discarded_again_in_the_same_turn_gets_its_own_trigger() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"])[0];
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).exile, vec![s]);
    g.player_mut(P0).hand.push(s);
    zones::discard_cards(&mut g, P0, &[s]).unwrap();
    assert_eq!(g.player(P0).exile, vec![s, s]);
    assert!(g.player(P0).gy.is_empty() && g.player(P0).discard_pending.is_empty());
}

#[test]
fn a_commander_discarded_with_a_card_leaves_one_entry_and_the_card_is_exiled() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    clear_hand(&mut g, P0);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    let d = hand(&mut g, P0, &["Dark Ritual"])[0];
    zones::discard_cards(&mut g, P0, &[cmd, d]).unwrap();
    assert!(g.player(P0).cmd_in_zone);
    assert_eq!(g.player(P0).exile, vec![d]);
    assert!(g.player(P0).discard_pending.is_empty());
}

#[test]
fn necropotence_still_exiles_every_discard_in_other_decks() {
    // drift: the tymna_esior deck and the pool decks that play Necropotence
    for keys in [
        ["tymna_esior", "gix"],
        ["yawgmoth-mono-black-aristocrats", "gix"],
        ["zur-esper-enchantment-control", "gix"],
        ["kraum-tymna-blue-breach-midrange", "gix"],
        ["rograkh-silas-turbo-breach", "gix"],
    ] {
        let mut g = table4(&keys);
        g.active = Some(P0);
        perm(&mut g, P0, NECRO);
        clear_hand(&mut g, P0);
        let h = hand(&mut g, P0, &["Swamp", "Swamp", "Dark Ritual"]);
        zones::discard_cards(&mut g, P0, &h).unwrap();
        assert_eq!(g.player(P0).exile.len(), 3, "{keys:?}");
        assert!(g.player(P0).gy.is_empty(), "{keys:?}");
        assert!(g.player(P0).discard_pending.is_empty(), "{keys:?}");
    }
}

#[test]
fn tergrid_still_steals_with_two_same_id_cards_in_one_batch() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P1, TERGRID);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Swamp"]);
    let before = g.player(P1).lands.len();
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(g.player(P1).lands.len(), before + 2, "both Swamps were put onto the battlefield");
    assert!(g.player(P0).gy.is_empty() && g.player(P0).discard_pending.is_empty());
}

#[test]
fn tergrid_takes_a_discard_even_when_an_entry_was_used_by_a_cleanup_loop() {
    // tergrid's steal is guarded by an entry: a permanent card discarded when other entries exist still steals
    let mut g = gix_table();
    g.active = Some(P0);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Swamp", "Mana Vault"]);
    zones::discard_cards(&mut g, P0, &h[..1]).unwrap(); // stale entry (no Tergrid yet)
    perm(&mut g, P1, TERGRID);
    let before = g.player(P1).perms.len();
    zones::discard_cards(&mut g, P0, &h[1..]).unwrap();
    assert_eq!(g.player(P1).perms.len(), before + 1, "the Vault was stolen");
}

// ======================================================== 5. Faith of the Devoted
#[test]
fn faith_drains_every_opponent_of_three() {
    let mut g = table4(&["gix", "sheoldred", "jin_gitaxias_retired", "trostani_retired"]);
    g.active = Some(P0);
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 2, false);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Dark Ritual"]);
    let life: Vec<i32> = (0..4).map(|i| g.player(PlayerId(i)).life).collect();
    zones::discard_cards(&mut g, P0, &h).unwrap();
    for i in 1..4u8 {
        assert_eq!(g.player(PlayerId(i)).life, life[i as usize] - 2);
    }
    assert_eq!(g.player(P0).life, life[0] + 2);
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 1, "exactly {{1}} paid");
}

#[test]
fn faith_with_bone_miser_and_no_lands_uses_the_miser_mana() {
    // the land card makes {B}{B}; Faith's {1} can be paid from it if Miser's trigger resolves first
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, FAITH);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"]);
    let life = g.player(P1).life;
    zones::discard_cards(&mut g, P0, &s).unwrap();
    assert_eq!(g.player(P1).life, life - 2, "Faith was paid from Bone Miser's mana");
    assert_eq!(g.player(P0).mana.total(), 1, "one of the two mana is left");
}

#[test]
fn faith_with_bone_miser_placed_the_other_way_round() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, FAITH);
    clear_hand(&mut g, P0);
    let s = hand(&mut g, P0, &["Swamp"]);
    let life = g.player(P1).life;
    zones::discard_cards(&mut g, P0, &s).unwrap();
    assert_eq!(g.player(P1).life, life - 2, "the AI orders Bone Miser first whichever came down first");
}

#[test]
fn faith_person_declines_pays_nothing() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 2, false);
    person(&mut g, P0, |p, _| p.contains("pay {1}").then_some(1)); // no
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Dark Ritual"]);
    let life = g.player(P1).life;
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(g.player(P1).life, life);
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

// ======================================================== 6. Feast of Sanity
#[test]
fn feast_ignores_an_opponents_discard() {
    let mut g = gix_table();
    perm(&mut g, P0, FEAST);
    clear_hand(&mut g, P1);
    let h = hand(&mut g, P1, &["Dark Ritual", "Counterspell"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P1, &h).unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (l0, l1));
}

#[test]
fn feast_pings_once_per_card_of_a_batch() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, FEAST);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Dark Ritual", "Counterspell", "Island"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert_eq!(g.player(P1).life, l1 - 3);
    assert_eq!(g.player(P0).life, l0 + 3);
}

#[test]
fn feast_goes_face_when_no_opponent_creature_has_toughness_one() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, FEAST);
    let own = perm(&mut g, P0, "Llanowar Elves");
    let theirs = perm(&mut g, P1, "Armored Warhorse");
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Dark Ritual"]);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    zones::discard_cards(&mut g, P0, &h).unwrap();
    assert!(g.perm(own).on_bf && g.perm(theirs).on_bf);
    assert_eq!(g.player(P0).life, l0 + 1, "its own life went up by 1, nothing hit it");
    assert_eq!(g.player(P1).life, l1 - 1, "the ping went to the opponent's face");
}

// ======================================================== 7. Cryptcaller Chariot
#[test]
fn chariot_counts_a_commander_in_the_batch() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CHARIOT);
    clear_hand(&mut g, P0);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    let d = hand(&mut g, P0, &["Dark Ritual"])[0];
    zones::discard_cards(&mut g, P0, &[cmd, d]).unwrap();
    assert_eq!(zombies(&g, P0).len(), 2, "that many Zombies as cards were discarded, the commander included");
}

#[test]
fn chariot_zombies_are_tapped_when_a_token_hook_sees_them() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, CHARIOT);
    perm(&mut g, P0, PROBE);
    clear_hand(&mut g, P0);
    let h = hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    LOG.with(|l| l.borrow_mut().clear());
    zones::discard_cards(&mut g, P0, &h).unwrap();
    let l: Vec<String> = logged().into_iter().filter(|s| s.starts_with("token")).collect();
    assert!(!l.is_empty());
    assert!(l.iter().all(|s| s == "token tapped true"), "{l:?}");
}

#[test]
fn chariot_makes_no_zombies_for_an_opponents_discard() {
    let mut g = gix_table();
    perm(&mut g, P0, CHARIOT);
    clear_hand(&mut g, P1);
    let h = hand(&mut g, P1, &["Dark Ritual"]);
    zones::discard_cards(&mut g, P1, &h).unwrap();
    assert!(zombies(&g, P0).is_empty());
}

fn crew(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Crew, Call::Player { p }).unwrap();
}

#[test]
fn chariot_crew_summoning_sick_can_crew_tapped_cannot_and_power_must_reach_two() {
    // a summoning-sick token crews
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    let spec = zones::Tokens::new(1, 2); // sick
    let t = zones::make_tokens(&mut g, P0, spec).unwrap()[0];
    assert!(g.perm(t).sick);
    crew(&mut g, P0);
    assert!(g.is_creature(ch) && g.perm(t).tapped, "a summoning-sick creature crews");
    // a tapped creature cannot
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    let t = token(&mut g, P0, 2);
    g.perm_mut(t).tapped = true;
    crew(&mut g, P0);
    assert!(!g.is_creature(ch));
    // two 1-power creatures reach 2
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    let a = token(&mut g, P0, 1);
    let b = token(&mut g, P0, 1);
    crew(&mut g, P0);
    assert!(g.is_creature(ch) && g.perm(a).tapped && g.perm(b).tapped);
}

#[test]
fn chariot_ai_taps_a_token_before_a_real_creature() {
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    let real = perm(&mut g, P0, "Armored Warhorse"); // 2/3? power 2
    let t = token(&mut g, P0, 2);
    crew(&mut g, P0);
    if g.is_creature(ch) {
        assert!(g.perm(t).tapped, "the token crews");
        assert!(!g.perm(real).tapped, "the real creature stays untapped");
    }
}

#[test]
fn a_crewed_chariot_is_not_a_creature_in_the_opponents_turn() {
    let mut g = gix_table();
    g.active = Some(P0);
    let ch = perm(&mut g, P0, CHARIOT);
    token(&mut g, P0, 2);
    crew(&mut g, P0);
    assert!(g.is_creature(ch));
    turn::end_step(&mut g, P0).unwrap();
    g.active = Some(P1);
    sim_core::cardcode::turn_start(&mut g, P1).unwrap();
    assert!(!g.is_creature(ch), "until end of turn: it is an artifact again in P1's turn");
}

// ======================================================== 8. discard_worst with a payoff out
#[test]
fn pick_discards_picks_exactly_n_and_never_an_exiled_card() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Swamp", "Counterspell", "Dark Ritual", "Island"]);
    g.player_mut(P0).impulse.push(hs[2]); // the Ritual is exiled and playable
    cast::discard_worst(&mut g, P0, 2).unwrap();
    assert_eq!(g.player(P0).gy.len(), 2);
    assert!(g.player(P0).hand.contains(&hs[2]), "the exiled Ritual is still held");
    assert!(!g.player(P0).gy.contains(&hs[2]));
    // more than the hand holds
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let two = hand(&mut g, P0, &["Swamp", "Counterspell"]);
    let sw_c = two[0];
    cast::discard_worst(&mut g, P0, 5).unwrap();
    assert_eq!(g.player(P0).gy.len(), 2);
    assert!(!g.player(P0).hand.contains(&sw_c), "both cards went");
}

#[test]
fn engine_on_keeps_the_commander_in_hand_over_a_land() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    lands(&mut g, P0, "Swamp", 4, false);
    clear_hand(&mut g, P0);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.push(cmd);
    let hs = hand(&mut g, P0, &["Swamp"]);
    cast::discard_worst(&mut g, P0, 1).unwrap();
    assert!(g.player(P0).gy.contains(&hs[0]) || g.player(P0).hand.contains(&cmd), "the commander in hand is kept");
    assert!(!g.player(P0).cmd_in_zone, "Gix was not sent back to the command zone while a Swamp could go");
}

#[test]
fn engine_on_keeps_the_only_land_when_lands_are_short() {
    // 0 lands out, a Swamp and a Counterspell in hand: the Swamp is the card the player needs most
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    let hs = hand(&mut g, P0, &["Swamp", "Counterspell"]);
    cast::discard_worst(&mut g, P0, 1).unwrap();
    assert!(g.player(P0).hand.contains(&hs[0]), "the only land stays: {:?}", g.player(P0).gy);
}

#[test]
fn engine_on_keeps_a_payoff_in_hand_over_a_loose_card() {
    for payoff in [MOON, FAITH, FEAST, CHARIOT] {
        let mut g = gix_table();
        g.active = Some(P0);
        perm(&mut g, P0, MISER);
        lands(&mut g, P0, "Swamp", 4, false);
        clear_hand(&mut g, P0);
        let hs = hand(&mut g, P0, &[payoff, "Dark Ritual"]);
        cast::discard_worst(&mut g, P0, 1).unwrap();
        assert!(g.player(P0).hand.contains(&hs[0]), "{payoff} is kept over a Dark Ritual: {:?}", g.player(P0).gy);
    }
}

#[test]
fn without_a_payoff_the_old_choice_is_unchanged() {
    // Necropotence alone is not a payoff: the old chooser runs
    for seed in 1..=5u64 {
        let mut a = table_with(&["gix", "sheoldred"], seed, 40);
        let mut b = table_with(&["gix", "sheoldred"], seed, 40);
        perm(&mut b, P0, NECRO);
        for g in [&mut a, &mut b] {
            clear_hand(g, P0);
            hand(
                g,
                P0,
                &["Island", "Swamp", "Sol Ring", "Mana Vault", "Llanowar Elves", "Dark Ritual", "Counterspell"],
            );
            lands(g, P0, "Swamp", 2, false);
        }
        assert!(!de::engine_on(&b, P0));
        cast::discard_worst(&mut a, P0, 2).unwrap();
        cast::discard_worst(&mut b, P0, 2).unwrap();
        let names =
            |g: &Game| -> Vec<String> { g.player(P0).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect() };
        assert_eq!(names(&a), names(&b), "seed {seed}");
    }
}

// ======================================================== 9. drift in the practice UI
#[test]
fn a_hand_menu_call_at_the_wrong_timing_changes_nothing() {
    // hand_alts now runs a card's hook at the wrong timing: no hook may change the game
    let mut g = table4(&["gix", "sheoldred"]);
    g.active = Some(P1);
    let _h = seat(&mut g, P0, vec![]);
    clear_hand(&mut g, P0);
    let names = [
        "Boseiju, Who Endures",
        "Otawara, Soaring City",
        "Sokenzan, Crucible of Defiance",
        "Eiganjo, Seat of the Empire",
        "Barren Moor",
        "Polluted Mire",
        ARCH,
    ];
    let cs = hand(&mut g, P0, &names);
    pool(&mut g, P0, &[('C', 6), ('G', 2), ('U', 2), ('R', 2), ('W', 2), ('B', 2)]);
    let snap = |g: &Game| {
        (
            g.player(P0).hand.clone(),
            g.player(P0).gy.clone(),
            g.player(P0).exile.clone(),
            g.player(P0).life,
            g.player(P1).life,
            g.player(P0).library.len(),
            g.player(P0).pool.total(),
        )
    };
    let before = snap(&g);
    for &c in &cs {
        let _ = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    }
    assert_eq!(before, snap(&g));
}

#[test]
fn boseiju_channel_is_offered_at_instant_speed_only_with_a_target() {
    let mut g = gix_table();
    g.active = Some(P1);
    let _h = seat(&mut g, P0, vec![]);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Boseiju, Who Endures"])[0];
    pool(&mut g, P0, &[('G', 2)]);
    assert!(sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "no target: no option");
    perm(&mut g, P1, NECRO);
    let a = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    assert!(
        a.iter().any(|x| x.0.to_lowercase().contains("channel")),
        "{:?}",
        a.iter().map(|x| x.0.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn hand_alts_keeps_only_cycling_and_channel_at_the_wrong_timing() {
    // a creature card with a hand option that is not an activated ability must not appear off-timing
    let mut g = gix_table();
    g.active = Some(P1);
    let _h = seat(&mut g, P0, vec![]);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Ragavan, Nimble Pilferer"])[0];
    pool(&mut g, P0, &[('R', 3)]);
    let a = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    assert!(a.is_empty(), "dash is sorcery timing: {:?}", a.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
}

#[test]
fn can_respond_does_not_stop_for_an_unpayable_cycling_colour() {
    let mut g = gix_table();
    g.active = Some(P1);
    clear_hand(&mut g, P0);
    let c = hand(&mut g, P0, &["Barren Moor"])[0]; // cycling {B}
    lands(&mut g, P0, "Island", 1, false); // one mana, but no {B}
    let _h = seat(&mut g, P0, vec![]);
    assert!(sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "the menu has no cycling option");
    assert!(!sim_core::human::human::can_respond(&g, P0), "so there is nothing to stop for");
}

#[test]
fn a_person_with_a_swamp_stops_for_cycling_on_an_opponents_turn() {
    let mut g = gix_table();
    g.active = Some(P1);
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Barren Moor"]);
    lands(&mut g, P0, "Swamp", 1, false);
    let _h = seat(&mut g, P0, vec![]);
    assert!(sim_core::human::human::can_respond(&g, P0));
}

// ======================================================== Gamble's own discard event
/// P0 casts Gamble with one other card in hand and one in the library; returns the two cards Gamble could discard
fn gamble_table(necro: bool) -> (Game, [CardId; 2]) {
    let mut g = gix_table();
    g.active = Some(P0);
    if necro {
        perm(&mut g, P0, NECRO);
    }
    lands(&mut g, P0, "Mountain", 1, false);
    clear_hand(&mut g, P0);
    let gamble = hand(&mut g, P0, &["Gamble", "Swamp"])[0];
    let other = card(&g, "Swamp");
    let found = card(&g, "Dark Ritual");
    g.player_mut(P0).library = vec![found];
    let _ = cast::cast_card(&mut g, P0, gamble, "hand", Ctx::default()).unwrap();
    (g, [other, found])
}

#[test]
fn gambles_random_discard_is_exiled_by_necropotence() {
    let (g, [a, b]) = gamble_table(true);
    let gone: Vec<CardId> = [a, b].into_iter().filter(|c| !g.player(P0).hand.contains(c)).collect();
    assert_eq!(gone.len(), 1, "Gamble discarded one card at random: hand {:?}", g.player(P0).hand);
    assert_eq!(g.player(P0).exile, gone, "Necropotence exiled the discarded card");
    assert!(!g.player(P0).gy.contains(&gone[0]), "and it is not in the graveyard");
    assert!(g.player(P0).discard_pending.is_empty(), "its entry was used up");
}

#[test]
fn gambles_random_discard_goes_to_the_graveyard_without_necropotence() {
    let (g, [a, b]) = gamble_table(false);
    let gone: Vec<CardId> = [a, b].into_iter().filter(|c| !g.player(P0).hand.contains(c)).collect();
    assert_eq!(gone.len(), 1, "Gamble discarded one card at random: hand {:?}", g.player(P0).hand);
    assert!(g.player(P0).gy.contains(&gone[0]) && g.player(P0).exile.is_empty());
}
