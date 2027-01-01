//! Near-Death Experience ({2}{W}{W}{W}: "At the beginning of your upkeep, if you have exactly 1 life, you win the game."),
//! Necropotence's ability paid for real ("Pay 1 life: Exile the top card of your library face down. Put that card into your
//! hand at the beginning of your next end step.") and the AI's line with Teferi's Protection (`impls/near_death.rs`).
//! The expected results come from the Oracle text of the cards and from the engine design (/tmp/handoff/opus-engine-design.md,
//! unit U2), not from what the engine did before. The person's side is in `practice_near_death.rs`.

mod play_common;
use play_common::*;
use sim_core::engine::life::lose_life;
use sim_core::engine::{stack, turn, zones};
use sim_core::hooks::Registry;
use sim_core::impls::near_death;
use sim_core::state::{DataKey, Step, Val};
use std::sync::{Arc, Mutex};

const NDE: &str = "Near-Death Experience";
const NECRO: &str = "Necropotence";
const TP: &str = "Teferi's Protection";
const CRYPT: &str = "Mana Crypt";
const RING: &str = "The One Ring";

/// P0 plays the tymna_thrasios_retired deck (the retired list, with the four new cards) in its first main phase, hand empty; P1 plays
/// another deck. The trace log is on.
fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.log = Some(vec![]);
    g
}

fn won(g: &Game) -> bool {
    g.over && g.winner == Some(P0)
}

fn log_has(g: &Game, text: &str) -> bool {
    g.log.as_ref().is_some_and(|l| l.iter().any(|x| x.contains(text)))
}

/// the first log line with this text (its index)
fn log_at(g: &Game, text: &str) -> Option<usize> {
    g.log.as_ref().and_then(|l| l.iter().position(|x| x.contains(text)))
}

/// p's upkeep, with its triggers resolved (the engine flushes the queue as the step ends)
fn upkeep(g: &mut Game, p: PlayerId) {
    turn::upkeep(g, p).unwrap();
    stack::flush_triggers(g).unwrap();
}

/// the line's position: Near-Death Experience and Necropotence out, Teferi's Protection in hand, {2}{W} open, `life` life, P1
/// holding nothing
fn line_table(life: i32) -> Game {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[TP]);
    lands(&mut g, P0, "Plains", 3, false);
    g.player_mut(P0).life = life;
    g.player_mut(P1).hand.clear();
    g.step = Step::End;
    g
}

/// P1 is a person holding `removal` with `mana` in the pool: they cast it on the first choice containing `target` the first time
/// they get priority with a prompt containing `when`
fn p1_removal_when(
    g: &mut Game,
    removal: &'static str,
    mana: &[(char, u32)],
    when: &'static str,
    target: &'static str,
) -> Arc<ScriptHuman> {
    g.player_mut(P1).hand.clear();
    hand(g, P1, &[removal]);
    for &(k, n) in mana {
        g.player_mut(P1).pool.add(k, n);
    }
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains(when) {
                *d = true;
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains(target)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    h.set_autopass("all");
    g.humans.add(P1, h.clone());
    h
}

// ------------------------------------------------------------------ the upkeep win
#[test]
fn nde_wins_at_upkeep_with_exactly_one_life() {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    g.player_mut(P0).life = 1;
    upkeep(&mut g, P0);
    assert!(won(&g), "{:?}", g.log);
    assert_eq!(g.wintype, Some("Near-Death Experience"));
}

#[test]
fn nde_no_win_at_two() {
    for life in [2, 3, 40] {
        let mut g = tbl();
        perm(&mut g, P0, NDE);
        g.player_mut(P0).life = life;
        upkeep(&mut g, P0);
        assert!(!g.over && g.player(P0).alive, "life {life}: exactly 1 life wins, no other total does");
    }
}

#[test]
fn nde_does_not_win_on_another_players_upkeep() {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    g.player_mut(P0).life = 1;
    upkeep(&mut g, P1);
    assert!(!g.over, "At the beginning of YOUR upkeep");
}

/// the intervening "if" (CR 603.4) is read again as the trigger resolves: a person at P1 gains P0 life in response
#[test]
fn nde_rechecks_on_resolution() {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    token(&mut g, P0, 2);
    g.player_mut(P0).life = 1;
    let h = p1_removal_when(&mut g, "Swords to Plowshares", &[('W', 1)], NDE, "oken");
    upkeep(&mut g, P0);
    assert!(h.asked().iter().any(|r| r.prompt.contains(NDE)), "the table had its window on the trigger");
    assert_eq!(g.player(P0).life, 3, "Swords to Plowshares gave P0 the token's power as life");
    assert!(!g.over && g.player(P0).alive, "no win at 3 life: {:?}", g.log);
}

/// the trigger exists apart from its source: the enchantment removed with the trigger on the stack still wins
#[test]
fn nde_trigger_resolves_without_its_source() {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    g.player_mut(P0).life = 1;
    p1_removal_when(&mut g, "Swords to Plowshares", &[('W', 1)], NDE, NDE);
    upkeep(&mut g, P0);
    assert!(won(&g), "the exiled enchantment does not stop its trigger: {:?}", g.log);
}

/// NDE's trigger resolves before Mana Crypt's damage and The One Ring's burden (`CardImpl::first`): Ring at burden 3 would kill a
/// player at 1 life. Both orders of the engine's batch: with an opponent who could answer an ability (the stack path), and
/// with none (the `late_last` path).
#[test]
fn nde_resolves_before_crypt_and_ring() {
    for answerer in [true, false] {
        let mut g = tbl();
        perm(&mut g, P0, CRYPT);
        let ring = perm(&mut g, P0, RING);
        g.perm_mut(ring).data.set(DataKey::Burden, Val::Int(3));
        perm(&mut g, P0, NDE);
        g.player_mut(P0).life = 1;
        g.player_mut(P1).hand.clear();
        if answerer {
            hand(&mut g, P1, &["Azorius Guildmage"]); // an ability counter in hand: abilities_answered
        }
        assert_eq!(stack::abilities_answered(&g, None), answerer);
        upkeep(&mut g, P0);
        assert!(won(&g), "answerer {answerer}: {:?}", g.log);
        assert_eq!(g.wintype, Some("Near-Death Experience"));
    }
}

// ------------------------------------------------------------------ Necropotence paid on the stack
/// activated in a main phase of the player's own turn: the cards are put into the hand at this turn's end step
#[test]
fn necro_activate_in_main_delivers_this_end_step() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).life = 15;
    let len = g.player(P0).library.len();
    assert!(near_death::necro_activate(&mut g, P0, 5, true).unwrap());
    assert_eq!(g.player(P0).life, 10, "5 life paid");
    assert_eq!(g.player(P0).library.len(), len - 5);
    assert_eq!(g.player(P0).necro_wait.len(), 5);
    assert!(g.player(P0).necro_wait.iter().all(|&(_, ready)| ready == g.player(P0).turns), "due this turn");
    assert!(g.player(P0).hand.is_empty(), "face down in exile until the end step");
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 5, "delivered at the beginning of this end step: {:?}", g.log);
    assert!(g.player(P0).necro_wait.is_empty());
}

/// activated in the end step (or on another player's turn): at the NEXT end step
#[test]
fn necro_activate_in_end_step_delivers_next_end_step() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).life = 15;
    g.step = Step::End;
    assert!(near_death::necro_activate(&mut g, P0, 5, false).unwrap());
    let turns = g.player(P0).turns;
    assert!(g.player(P0).necro_wait.iter().all(|&(_, ready)| ready == turns + 1));
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty(), "not this end step: it began before the ability was activated");
    assert_eq!(g.player(P0).necro_wait.len(), 5);
    g.player_mut(P0).turns += 1;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 5, "the next end step");
}

/// a player whose life total can't change can't pay life: nothing is paid and no card moves. The AI's own end-step payment
/// (`ai::decks::necro_pay`) moves no card under the lock either.
#[test]
fn necro_refused_under_life_lock() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).life = 30;
    g.player_mut(P0).life_locked = true;
    let len = g.player(P0).library.len();
    assert!(!near_death::necro_activate(&mut g, P0, 5, true).unwrap());
    assert_eq!(g.player(P0).life, 30);
    assert_eq!(g.player(P0).library.len(), len);
    assert!(g.player(P0).necro_wait.is_empty());
    sim_core::ai::decks::necro_pay(&mut g, P0, None).unwrap();
    assert_eq!(g.player(P0).life, 30, "the end-step abstraction pays nothing under the lock");
    assert_eq!(g.player(P0).library.len(), len);
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn necro_refused_over_life_or_under_one() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).life = 5;
    assert!(!near_death::necro_activate(&mut g, P0, 6, true).unwrap(), "more than the life total");
    assert!(!near_death::necro_activate(&mut g, P0, 0, true).unwrap());
    assert_eq!(g.player(P0).life, 5);
}

/// paying life with an empty library is legal: the cost is only life and the exile takes what is there
#[test]
fn necro_with_empty_library_pays_life_only() {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    g.player_mut(P0).life = 15;
    g.player_mut(P0).library.clear();
    assert!(near_death::necro_activate(&mut g, P0, 14, false).unwrap());
    assert_eq!(g.player(P0).life, 1);
    assert!(g.player(P0).necro_wait.is_empty());
    assert!(g.player(P0).alive && !g.over, "an empty library is no loss until a draw");
}

/// phased out, or named by a Disruptor Flute: not usable
#[test]
fn necro_not_usable_phased_or_named_by_a_flute() {
    let mut g = tbl();
    let n = perm(&mut g, P0, NECRO);
    assert_eq!(near_death::necro_usable(&g, P0), Some(n));
    g.perm_mut(n).phased = true;
    assert_eq!(near_death::necro_usable(&g, P0), None);
    assert!(!near_death::necro_activate(&mut g, P0, 3, true).unwrap());
    g.perm_mut(n).phased = false;
    let flute = perm(&mut g, P1, "Disruptor Flute");
    g.flutes.push((flute, card(&g, NECRO)));
    assert_eq!(near_death::necro_usable(&g, P0), None, "the Flute names Necropotence");
    assert!(!near_death::necro_activate(&mut g, P0, 3, true).unwrap());
}

// ------------------------------------------------------------------ Teferi's Protection and the lock
/// the AI's line: life 15, so 14 paid down to 1; the position after the end step
fn run_line(g: &mut Game) {
    turn::end_step(g, P0).unwrap();
}

#[test]
fn ai_end_step_line_pays_down_to_one_and_wins_next_upkeep() {
    let mut g = line_table(15);
    let nde = g.player(P0).perms.iter().copied().find(|&m| &*g.perm(m).name == NDE).unwrap();
    let tp = card(&g, TP);
    let len = g.player(P0).library.len();
    run_line(&mut g);
    assert_eq!(g.player(P0).life, 1, "{:?}", g.log);
    assert!(g.player(P0).life_locked);
    assert!(g.perm(nde).phased, "everything phases out");
    assert_eq!(g.player(P0).exile, [tp], "Teferi's Protection is exiled");
    assert_eq!(g.player(P0).library.len(), len - 14, "14 cards exiled face down");
    assert_eq!(g.player(P0).necro_wait.len(), 14);
    assert!(g.player(P0).hand.is_empty(), "no card in hand: the end-step abstraction paid nothing more");
    // the next turn: untap (phase in), upkeep (lock and protection end), then Near-Death Experience's trigger
    turn::step_start(&mut g, P0).unwrap();
    assert!(won(&g), "{:?}", g.log);
    assert_eq!(g.wintype, Some("Near-Death Experience"));
}

/// the lock covers every life change of the opponents' turns: loss, damage, combat damage
#[test]
fn tp_lock_holds_life_at_one_through_opponents_turns() {
    let mut g = line_table(15);
    run_line(&mut g);
    assert_eq!(g.player(P0).life, 1);
    lose_life(&mut g, P0, 3, Some(P1), "other", None).unwrap();
    assert_eq!(g.player(P0).life, 1, "life loss");
    lose_life(&mut g, P0, 5, Some(P1), "combat", Some(true)).unwrap();
    assert_eq!(g.player(P0).life, 1, "a combat hit");
    zones::last_chance(&mut g, P0).unwrap();
    assert!(g.player(P0).alive);
}

/// the lock and the protection end at the upkeep, before Near-Death Experience's trigger is checked: a person at P1 who gains
/// P0 life in response to the trigger stops the win (the lock is off), and the lock is off when the win is checked
#[test]
fn tp_ends_before_nde_checks() {
    let mut g = line_table(15);
    run_line(&mut g);
    token(&mut g, P0, 2); // enters phased in the engine's model? it is P0's own: it phases back in at the untap
    let h = p1_removal_when(&mut g, "Swords to Plowshares", &[('W', 1)], NDE, "oken");
    turn::step_start(&mut g, P0).unwrap();
    assert!(!g.player(P0).life_locked, "the lock ended at the upkeep");
    assert!(!g.player(P0).ring_prot, "and the protection");
    assert!(h.asked().iter().any(|r| r.prompt.contains(NDE)), "the table answered the trigger");
    assert!(!g.over, "the life gain in response stops the win: {:?}", g.log);
    assert_eq!(g.player(P0).life, 3);
}

/// TP's approximation (the protection ends at the upkeep, not as the turn begins) matters only if something in
/// `cardcode::turn_start` changes P0's life: a delayed draw (a Bauble) with an opponent's Sheoldred, the Apocalypse would. This
/// documents that the deck holds no delayed draw: the draw happens while the lock is still on, so P0 does not lose the 2.
#[test]
fn turn_start_runs_under_the_lock_then_clears() {
    let mut g = tbl();
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    g.player_mut(P0).life = 1;
    g.player_mut(P0).life_locked = true;
    g.player_mut(P0).ring_prot = true;
    g.player_mut(P0).delayed_draws = 1;
    let hand0 = g.player(P0).hand.len();
    upkeep(&mut g, P0);
    assert_eq!(g.player(P0).hand.len(), hand0 + 1, "the delayed draw happened");
    assert_eq!(
        g.player(P0).life,
        1,
        "TP's approximation: turn_start runs before the lock ends, so Sheoldred's 2 was not lost"
    );
    assert!(g.player(P0).alive && !g.player(P0).life_locked);
}

/// the cleanup that follows a Teferi's Protection cast in the end step discards to the graveyard: Necropotence is phased
/// out, so its "exile the discarded card" does not trigger (`hooked` skips phased permanents)
#[test]
fn cleanup_after_tp_discards_to_graveyard() {
    let mut g = line_table(15);
    hand(&mut g, P0, &["Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island"]);
    assert_eq!(g.player(P0).hand.len(), 10);
    let (gy, ex) = (g.player(P0).gy.len(), g.player(P0).exile.len());
    run_line(&mut g);
    assert!(g.player(P0).life_locked, "{:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), 7, "discarded down to seven");
    assert_eq!(g.player(P0).gy.len(), gy + 2, "two cards (hand 9 after the cast): in the graveyard");
    assert_eq!(g.player(P0).exile.len(), ex + 1, "only Teferi's Protection is exiled");
}

#[test]
fn ai_casts_silence_first_against_a_stopper() {
    let mut found = false;
    let mut last_log = None;
    for seed in 1..=8u64 {
        let mut g = table_with(&["tymna_thrasios_retired", "karn_gilded"], seed, 40); // a deck with counterspells: a stopper
        g.active = Some(P0);
        g.step = Step::End;
        g.log = Some(vec![]);
        g.player_mut(P0).hand.clear();
        perm(&mut g, P0, NDE);
        perm(&mut g, P0, NECRO);
        hand(&mut g, P0, &[TP, "Silence"]);
        lands(&mut g, P0, "Plains", 4, false);
        g.player_mut(P0).life = 15;
        g.player_mut(P1).hand.clear();
        hand(
            &mut g,
            P1,
            &["Counterspell", "Force of Will", "Mana Drain", "Island", "Island", "Island", "Island", "Island"],
        );
        lands(&mut g, P1, "Island", 3, false);
        turn::end_step(&mut g, P0).unwrap();
        last_log = g.log.clone();
        if g.player(P0).life_locked {
            let (s, t) = (log_at(&g, "Silence"), log_at(&g, "casts Teferi's Protection"));
            assert!(s.is_some() && t.is_some(), "{:?}", g.log);
            assert!(s < t, "Silence is cast before Teferi's Protection: {:?}", g.log);
            assert_eq!(g.player(P0).life, 1);
            found = true;
            break;
        }
    }
    assert!(found, "at some seed the line goes with Silence first: {:?}", last_log);
}

/// no {2}{W} open, or no Near-Death Experience: the line is not played and nothing is paid
#[test]
fn ai_skips_without_tp_mana_or_with_nde_gone() {
    // two lands only
    let mut g = line_table(15);
    let l = g.player(P0).lands[0];
    g.perm_mut(l).tapped = true;
    run_line(&mut g);
    assert!(!g.player(P0).life_locked && !log_has(&g, "holds priority"), "no mana for the spell: {:?}", g.log);
    assert!(g.player(P0).hand.contains(&card(&g, TP)));
    // no Near-Death Experience
    let mut g = line_table(15);
    let nde = g.player(P0).perms.iter().copied().find(|&m| &*g.perm(m).name == NDE).unwrap();
    zones::leave(&mut g, nde).unwrap();
    run_line(&mut g);
    assert!(!g.player(P0).life_locked && !log_has(&g, "holds priority"), "Near-Death Experience is gone");
    // 1 life: nothing to pay down
    let mut g = line_table(1);
    assert!(!near_death::nde_line_possible(&g, P0, false), "at 1 life already: Necropotence has nothing to pay");
    run_line(&mut g);
    assert!(!g.player(P0).life_locked);
}

/// an opponent's upkeep trigger that would kill P0 at 1 life: the dry run on a copy sees it and the line is not played. The
/// catalogue holds no card whose upkeep trigger damages another player, so a synthetic hook stands in (a card of P1's with
/// an upkeep hook: "each player's upkeep: that player loses 2 life").
#[test]
fn ai_skips_when_an_opponent_upkeep_trigger_would_kill_at_one() {
    let mut g = tbl();
    let mut registry = Registry::new(&g.db);
    for d in g.db.iter() {
        let c = card(&g, &d.name);
        if let Some(i) = g.registry.get(c) {
            registry.on(&g.db, &d.name, *i).unwrap();
        }
    }
    registry.card(&g.db, "Rhystic Study").unwrap().upkeep =
        Some(|g, _src, p| lose_life(g, p, 2, None, sim_core::sym::intern("other"), Some(false)));
    g.registry = Arc::new(registry);
    perm(&mut g, P0, NDE);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[TP]);
    lands(&mut g, P0, "Plains", 3, false);
    g.player_mut(P0).life = 15;
    g.player_mut(P1).hand.clear();
    g.step = Step::End;
    assert!(near_death::nde_line_possible(&g, P0, false), "without the opponent's trigger the line is on");
    perm(&mut g, P1, "Rhystic Study");
    assert!(!near_death::nde_line_possible(&g, P0, false), "the opponent's upkeep trigger would kill P0 at 1 life");
    run_line(&mut g);
    assert!(!g.player(P0).life_locked && !log_has(&g, "holds priority"), "not played: {:?}", g.log);
    assert!(g.player(P0).hand.contains(&card(&g, TP)), "Teferi's Protection is still in hand");
}

/// the spell is countered by a person at P1 after the life was paid: P0 stays at 1 life with no lock and no phasing, alive
#[test]
fn tp_countered_leaves_p_at_one_unlocked() {
    let mut g = line_table(15);
    let nde = g.player(P0).perms.iter().copied().find(|&m| &*g.perm(m).name == NDE).unwrap();
    let h = p1_removal_when(&mut g, "Counterspell", &[('U', 2)], TP, "");
    run_line(&mut g);
    assert!(h.asked().iter().any(|r| r.prompt.contains(TP)), "the table had its window on the spell");
    assert_eq!(g.player(P0).life, 1, "the life was paid with the spell on the stack");
    assert!(!g.player(P0).life_locked, "countered: no lock");
    assert!(!g.perm(nde).phased);
    assert!(g.player(P0).alive && !g.over);
    assert!(g.player(P0).gy.contains(&card(&g, TP)) || g.player(P0).exile.contains(&card(&g, TP)));
}

/// the reservation: with the line open, a main phase does not spend the mana Teferi's Protection needs (`near_death::filter_opts`,
/// which prices the reservation with `library_out::keep_payable`)
#[test]
fn main_phase_keeps_tp_mana() {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[TP, "Sol Ring", "Mind Stone"]);
    lands(&mut g, P0, "Plains", 3, false);
    g.player_mut(P0).life = 15;
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let casts: Vec<&str> = opts.iter().map(|o| o.label.as_str()).collect();
    assert!(
        !casts.iter().any(|l| l.contains("Mind Stone")),
        "a {{2}} artifact would strand Teferi's Protection: {casts:?}"
    );
}

/// every other deck's Teferi's Protection is the old function: life locked, protection, everything phased, the stats
#[test]
fn other_tp_decks_unchanged() {
    let mut g = table(&["karn_gilded", "sheoldred"]);
    g.active = Some(P0);
    g.log = Some(vec![]);
    g.player_mut(P0).hand.clear();
    let m = perm(&mut g, P0, "Sol Ring");
    hand(&mut g, P0, &[TP]);
    let ls = lands(&mut g, P0, "Plains", 3, false);
    g.player_mut(P1).hand.clear();
    let life = g.player(P0).life;
    assert!(zones::cast_teferis_protection(&mut g, P0, 9.0).unwrap());
    assert_eq!(g.player(P0).life, life, "no life paid");
    assert!(g.player(P0).life_locked && g.player(P0).ring_prot);
    assert!(g.perm(m).phased, "its permanents phase out");
    assert!(ls.iter().all(|&l| g.perm(l).tapped), "its lands are tapped (the approximation)");
    assert_eq!(g.player(P0).exile, [card(&g, TP)]);
    assert_eq!(g.player(P0).stats.get("protection_used").copied(), Some(1));
    assert_eq!(g.player(P0).stats.get("spells_cast").copied(), Some(1));
    // with a `pre` that pays life: it runs after the cast and before the table can answer
    let mut g = table(&["karn_gilded", "sheoldred"]);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[TP]);
    lands(&mut g, P0, "Plains", 3, false);
    let mut ran = false;
    assert!(
        zones::cast_teferis_protection_then(&mut g, P0, 9.0, &mut |g| {
            ran = true;
            // on the stack: it exiles itself as it resolves, not before (a countered one goes to the graveyard)
            assert!(!g.player(P0).life_locked && g.player(P0).exile.is_empty(), "cast, not yet resolved");
            Ok(())
        })
        .unwrap()
    );
    assert!(ran && g.player(P0).life_locked);
    assert_eq!(g.player(P0).exile, [card(&g, TP)]);
}
