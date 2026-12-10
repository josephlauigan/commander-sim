//! Tier 6 table support: who is a Tier 6 player, and the plan slots the deck agents fill.
//!
//! SLOT CONTRACT. Each Tier 6 deck answers five slots. Since Phase 4 PR 2 they come from its plan file
//! (`data/plans/<key>.toml`, read by `ai::plan_data::t6`); the deck still in `HAND` (the unseated `godo`; Dack
//! Fayden's was deleted on 2026-11-01) keeps a hand file `impls/t6_plan_<name>.rs`, called through the dispatch
//! below (the only `match` on the deck key), and `AI_PLAN_DATA` picks between the two. Each returns `None` for "no
//! opinion", and then the shared Tier 6 table rules (`ai/t6_table.rs`) and the generic AI decide, exactly as before.
//!
//! - `prio(g, p, c) -> Option<f64>`: cast priority of card `c` on `deck_prio`'s 0-100 scale; `Some(0.0)` or less
//!   keeps the card in hand. Replaces the deck's generic priority in `card_utility`.
//! - `wish(g, p) -> Option<Vec<CardId>>`: tutor targets, best first, replacing the closest combo's missing pieces.
//! - `keep(g, p) -> Option<bool>`: keep (true) or mulligan the 7 cards in `p`'s hand now (it is called per draw; after
//!   two mulligans the shared bottom-cards rule still applies and the hand is kept regardless on the last draw).
//! - `hold_up(g, p) -> Option<f64>`: extra utility for "stop (hold mana)" in the main phase (positive: pass with the
//!   mana up; negative: develop). Added to the shared hold value, so it works on top of the archenemy logic.
//! - `go_now(g, p, combo_name) -> Option<bool>`: whether to go for the named combo (`combos::all()` name) right now;
//!   `Some(false)` blocks it this decision, `Some(true)` forces it past the shared "can it be stopped" check,
//!   `None` leaves the check to `ai/t6_table.rs`.
//!
//! Every slot is only ever called for a Tier 6 player (`is_t6_key`), so Tier 0-5 games cannot reach a plan.

use crate::ids::{CardId, PlayerId};
use crate::state::Game;

use super::t6_plan_godo as godo;

/// the nine Tier 6 deck keys: the six pool decks of `decklists/pool/t6-cedh/`, Godo (retired 2026-10-25, a test seat)
/// and JD's Tymna/Thrasios Doomsday deck (Scion, retired 2026-10-30, is a test seat)
pub const T6_KEYS: [&str; 9] = [
    "dack-fayden-white-stax",
    "kinnan-bonder-mana-combo",
    "kraum-tymna-blue-breach-midrange",
    "rograkh-silas-turbo-breach",
    "rograkh-thrasios-creature-combo",
    "sisay-legends-toolbox",
    "godo",
    "thrasios", // --- thrasios: JD's Tymna/Thrasios Doomsday deck (cEDH; took the Thanos turbo list's t6 seat, 2026-11-05)
    "scion_retired", // --- scion: JD's Scion of the Ur-Dragon deck (retired 2026-10-30, a test seat of its card code)
];

/// the one gate: is this deck key a Tier 6 deck?
pub fn is_t6_key(key: &str) -> bool {
    T6_KEYS.contains(&key)
}

/// the one gate for every Tier 6 AI rule: is player `p` playing a Tier 6 deck?
pub fn is_t6(g: &Game, p: PlayerId) -> bool {
    is_t6_key(g.player(p).key)
}

/// Do the hold-up-or-go gates and the win-attempt flag (`t6_going`) apply to player `p`'s catalogued lines? A Tier 6
/// seat always; every seat when the table's profile says so (`TableAi::go_rules`, Cali). Under the Commander profile
/// this is `is_t6`. Only these gates move: the protection step (`combos::attempt`), the deck-identity rules and the
/// counter rules stay on `is_t6`.
///
/// What `go_rules = all` changes for a generic seat, beyond `go_ok` gating its lines: it sets `t6_going` while its line
/// runs, which (a) lifts the Ad Nauseam hand cap (`tutors.rs`: right for a seat mid-line) and (b) makes a Tier 6
/// counterer answer EVERY step of that line with every counter, free ones too (`t6_table::counter_verdict`). Both are
/// real Cali changes, and semantically right, so the `go_rules` A/B arm (`TABLE_AI=go_rules`) switches them as well as
/// the gates. A generic seat's `go_ok` counts Silence / Orim's Chant as cover only when it will cast it
/// (`t6_table::go_gate_risk`).
pub fn go_rules(g: &Game, p: PlayerId) -> bool {
    is_t6(g, p) || g.settings.table.go_rules == crate::format::GoRules::All
}

macro_rules! dispatch {
    ($g:expr, $p:expr, $f:ident($($a:expr),*)) => {
        match crate::ai::hand_key($g, $p) { // --- phase4-hand-off
            "godo" => godo::$f($g, $p $(, $a)*),
            _ => None,
        }
    };
}
/// --- phase4-cedh: the Tier 6 decks that still have a hand plan file here (`AI_PLAN_DATA` picks between it and the
/// deck's `data/plans/<key>.toml`); a deck whose hand file is deleted always plays from its plan file. Deleted after a
/// level paired test: kinnan, kraum, rograkh-silas, rograkh-thrasios, scion, and sisay's five slots (its `fetch` stays
/// in `t6_plan_sisay.rs`); Dack's `t6_plan_dack.rs` on 2026-11-01 (`documents/audit/phase4/hand-off-design.md`, "Deleted").
pub const HAND: [&str; 1] = ["godo"];

pub fn has_hand(key: &str) -> bool {
    HAND.contains(&key)
}

/// --- phase4-cedh: the plan file a Tier 6 player plays from (`ai::plan_data`), when it does. Only Tier 6 decks: a
/// pool deck's plan file is read by the generic policy (`plans::config`), never through these slots.
fn plan(g: &Game, p: PlayerId) -> Option<&'static crate::ai::plan_data::Loaded> {
    if !is_t6(g, p) {
        return None;
    }
    crate::ai::plan_data::active(g, p)
}

pub fn prio(g: &Game, p: PlayerId, c: CardId) -> Option<f64> {
    if let Some(l) = plan(g, p) {
        return crate::ai::plan_data::t6::prio(l, g, p, c);
    }
    dispatch!(g, p, prio(c))
}
pub fn wish(g: &Game, p: PlayerId) -> Option<Vec<CardId>> {
    if let Some(l) = plan(g, p) {
        return crate::ai::plan_data::t6::wish(l, g, p);
    }
    dispatch!(g, p, wish())
}
pub fn keep(g: &Game, p: PlayerId) -> Option<bool> {
    if let Some(l) = plan(g, p) {
        return crate::ai::plan_data::t6::keep(l, g, p);
    }
    dispatch!(g, p, keep())
}
pub fn hold_up(g: &Game, p: PlayerId) -> Option<f64> {
    if let Some(l) = plan(g, p) {
        return crate::ai::plan_data::t6::hold_up(l, g, p);
    }
    dispatch!(g, p, hold_up())
}
pub fn go_now(g: &Game, p: PlayerId, combo: &str) -> Option<bool> {
    if let Some(l) = plan(g, p) {
        return crate::ai::plan_data::t6::go_now(l, g, p, combo);
    }
    dispatch!(g, p, go_now(combo))
}
