//! The Emiel the Blessed deck's engine cards (2026-12-07): Village Bell-Ringer, Eyeless Watcher and Kozilek's Predator,
//! modelled before a deck lists them.
//!
//! What is compiled (`data/cards.json`, verified by `tests/cards_emiel_cards.rs`):
//! - **Village Bell-Ringer**: "When this creature enters, untap all creatures you control": a stack trigger (an opposing
//!   Elesh Norn or Hushbringer blanks it, Panharmonicon doubles it), over the creatures its controller has as it resolves,
//!   phased-out ones left alone. Untapping does not end summoning sickness (`combat::tap_sick` stays the check).
//! - **Eyeless Watcher** and **Kozilek's Predator**: "When this creature enters, create two ... Eldrazi Scion / Spawn
//!   creature tokens": the `token` effect (colourless, summoning sick, doublers apply, one creature entering per token), and
//!   `engine/mana.rs` makes a Scion or Spawn sacrifice for {C}.
//! - Devoid (Watcher) is `cards.rs`: a devoid card's `CardDef.colors` is empty in every zone.
//!
//! What is card code here: the AI's timing for the Bell-Ringer's flash (`ringer_options`).

use crate::ai::brain::{Situation, card_utility};
use crate::cards::CardDb;
use crate::engine::mana::{can_pay_price, cost_of, total_mana};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

pub const RINGER: &str = "Village Bell-Ringer";

/// p's creatures that are tapped, on the battlefield and phased in: what the Ringer's trigger would untap
fn tapped_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && x.tapped && !x.phased && g.is_creature(m)
        })
        .collect()
}

/// the mana p's tapped mana creatures would make again if they untapped now (summoning-sick ones still make none)
fn refund(g: &mut Game, p: PlayerId, tapped: &[PermId]) -> u32 {
    let now = total_mana(g, p, false);
    for &m in tapped {
        g.perm_mut(m).tapped = false;
    }
    let after = total_mana(g, p, false);
    for &m in tapped {
        g.perm_mut(m).tapped = true;
    }
    after.saturating_sub(now)
}

/// The AI's flash timing for Village Bell-Ringer in its own main phases. Otherwise the generic path holds a flash creature
/// for the end-of-turn window before its next turn (`brain::end_of_turn_window`).
/// - Before or after combat, when its tapped mana creatures would make {3} or more again: the Ringer pays for itself.
/// - After combat, when two or more of its creatures are tapped: it untaps the attackers as blockers.
fn ringer_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some(after_combat) = post else { return Ok(vec![]) };
    if g.active != Some(p) || !g.player(p).hand.contains(&c) || !crate::engine::cast::castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    let (cg, cp) = cost_of(g, p, c).parts();
    if !can_pay_price(g, p, c, cg, &cp, false) {
        return Ok(vec![]);
    }
    // Elesh Norn (an opponent's) or Hushbringer stops the Ringer's enters trigger: no refund, so no untap option
    // (casting it for its body stays the generic path's choice)
    if crate::engine::hooks::enter_silenced(g, p, None) || crate::engine::repl::hushed(g) {
        return Ok(vec![]);
    }
    let tapped = tapped_creatures(g, p);
    if tapped.is_empty() {
        return Ok(vec![]);
    }
    let back = refund(g, p, &tapped);
    let bonus = if back >= 3 {
        2.0 + 0.5 * (back - 3).min(4) as f64
    } else if after_combat && tapped.len() >= 2 {
        1.0 + 0.25 * tapped.len().min(4) as f64
    } else {
        return Ok(vec![]);
    };
    let s = Situation::new(g, p);
    let Some(base) = card_utility(g, p, &s, c) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: base + 1.5 + bonus, // 1.5: the generic path's flash malus, undone
        label: format!("{RINGER} (untap)"),
        act: Some(Action::Cast { card: c, zone: None }),
    }])
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, RINGER)?.hand_options = Some(ringer_options);
    Ok(())
}
