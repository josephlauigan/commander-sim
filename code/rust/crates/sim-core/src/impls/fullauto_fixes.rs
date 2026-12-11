//! T3a (2026-12-11): the AI side of the Full-auto source defects T2 found (`tests/cards_fullauto_verify.rs`).
//!
//! - Stroke of Genius ({X}{2}{U}, "Target player draws X cards"): the AI casts it for itself and pays X (a person names the
//!   target and X as for any compiled target-player spell, `human::specs`).

use crate::cards::CardDb;
use crate::hooks::Registry;
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

/// PROVISIONAL (untuned by any sim): the AI's Stroke of Genius draws for itself with all its spare mana, keeping this many
/// cards in its library
const STROKE_AI_LIBRARY_KEEP: u32 = 5;

/// the X the AI pays for Stroke of Genius: what it has to spare, capped so five cards are left in its library
fn stroke_x(g: &Game, p: PlayerId, _c: CardId, spare: u32) -> u32 {
    spare.min((g.player(p).library.len() as u32).saturating_sub(STROKE_AI_LIBRARY_KEEP))
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Stroke of Genius")?.cast_x = Some(stroke_x);
    Ok(())
}
