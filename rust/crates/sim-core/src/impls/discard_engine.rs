//! The Gix deck's discard engine: the cards whose rules are a response to a discard. This batch (A1) holds only
//! Necropotence; the payoffs, cycling and the rest are added to this module later.
//!
//! **Necropotence** ({B}{B}{B} enchantment): "Whenever you discard a card, exile that card from your graveyard." It is a
//! real triggered ability on `Event::Discard`, marked late, so it resolves after the controller's other triggers from
//! the same discard (the AI always puts it last, the order that is never worse for its controller: Containment Construct
//! and Moonstone, Harsh Mistress take the card first, or Necropotence exiles it anyway). A person orders it with the
//! trigger-order prompt. The discard code (`zones::discard_cards`) no longer exiles the card itself, so Moonstone and
//! the other payoffs see it in the graveyard, and Tergrid's inline steal runs before the trigger (L9). A commander
//! discarded to the command zone and a card that left the graveyard first are not in the graveyard: nothing to exile.
//! Its other rules (the skipped draw step, paying life, the delivery at the end step) stay in `cardcode` and `turn`.

use crate::cards::CardDb;
use crate::engine::stack::trigger_window;
use crate::flow::Res;
use crate::hooks::{Event, Registry, Src};
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

pub const NECROPOTENCE: &str = "Necropotence";

/// Necropotence's trigger: its controller discarded `c`; exile it from the graveyard
fn necro_discard(g: &mut Game, src: Src, q: PlayerId, c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q != o || !g.player(q).gy.contains(&c) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "exile the discarded card from your graveyard", None)? {
        return Ok(()); // countered
    }
    let pl = g.player_mut(q);
    if let Some(i) = pl.gy.iter().position(|&x| x == c) {
        pl.gy.remove(i); // (still there after the window)
        pl.exile.push(c);
    }
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, NECROPOTENCE)?;
    c.discard = Some(necro_discard);
    *c = c.late(Event::Discard); // after the controller's other triggers from the same discard
    Ok(())
}
