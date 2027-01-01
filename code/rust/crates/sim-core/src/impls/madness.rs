//! Madness, the general path (Kitchen Imp, Asylum Visitor, Dark Withering, Ichor Slick, Markov Baron), and the cards
//! of the Gix deck that go with it.
//!
//! **Madness** ("If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it
//! into your graveyard"). `zones::discard_cards` exiles a card found in `MADNESS` instead of putting it in a graveyard
//! (`exile_discarded`; it still fires `Event::Discard`, so the payoffs see it, but not `Event::CardsToGy`, and it
//! leaves no `discard_pending` entry, so Necropotence, Moonstone, Construct and Tergrid never see it), and queues one
//! sourceless trigger for it (`TrigAct::Madness`, `queue`) after the cards' own Discard triggers. The trigger is marked
//! late (`stack::is_late`), so the controller's other triggers of the discard resolve first and Bone Miser's {B}{B}
//! can pay the madness cost; it resolves ahead of the controller's other late triggers (Faith of the Devoted), so
//! the madness cast pays first and Faith pays from what is left (`stack::late_order`). It waits in the queue while a
//! spell or ability resolves (a discard inside a resolution), like any trigger.
//!
//! **`resolve`**: the card must still be in its owner's exile and in `Player::madness_wait` (a copy of the trigger that
//! already resolved finds neither and does nothing). A countered trigger leaves the card in exile. Otherwise the
//! owner casts it for the madness cost, with every cost increase and reduction applied (`mana::cost_of_alt`: Jet
//! Medallion makes {1}{B} {B}), on top of whatever cost caused the discard, or the card goes to the graveyard as a new
//! object (no discard event: Tergrid and Necropotence do not see it; `Event::CardsToGy` does). The AI casts a
//! creature whenever it can pay, Ichor Slick at a creature it kills (`kefka::slick_target`) and Dark Withering at an
//! opposing nonblack creature worth 1.5 or more (`ai_wants`); a person is asked (`human/gix.rs::madness_cast`).
//!
//! **Asylum Visitor**: at the beginning of each player's upkeep, if that player has no cards in hand (the cards really
//! in the hand: an exiled card held there does not count), its controller draws a card and loses 1 life. The "if" is
//! checked as the trigger goes on the stack and again as it resolves.
//!
//! **Dark Withering**: destroy target nonblack creature. The tag `nonblack` makes the hard cast and the AI's choice
//! skip black creatures (`removal::legal_targets`), and `withering_resolve` checks the target again as it resolves.

use super::kefka::slick_target;
use super::tymna_cards::hexproof_from;
use crate::cards::CardDb;
use crate::engine::cast::cast_allowed;
use crate::engine::cost::Cost;
use crate::engine::hooks::fire_trigger;
use crate::engine::life::lose_life;
use crate::engine::mana::{can_pay_spell, cost_of_alt, total_mana};
use crate::engine::removal::{apply_removal, legal_targets};
use crate::engine::stack::{queue_triggers, trigger_window, trigger_window_card};
use crate::engine::values::{colors_of, hand_count, protected_from, pval};
use crate::engine::zones::{draw, max_by, put_in_gy};
use crate::flow::Res;
use crate::hooks::{Call, Event, Registry, Src, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};

pub const KITCHEN_IMP: &str = "Kitchen Imp";
pub const ASYLUM_VISITOR: &str = "Asylum Visitor";
pub const DARK_WITHERING: &str = "Dark Withering";
const ICHOR_SLICK: &str = "Ichor Slick";
const MARKOV_BARON: &str = "Markov Baron";

/// **Madness**: the cards that may be cast for this cost (generic, coloured pips) when they are discarded
pub const MADNESS: &[(&str, u32, &str)] = &[
    (ICHOR_SLICK, 3, "B"),
    (MARKOV_BARON, 2, "B"),
    (KITCHEN_IMP, 0, "B"),
    (ASYLUM_VISITOR, 1, "B"),
    (DARK_WITHERING, 0, "B"),
];

/// c's madness cost: (generic, coloured pips)
pub fn madness_cost(g: &Game, c: CardId) -> Option<(u32, &'static str)> {
    let n = &*g.db.get(c).name;
    MADNESS.iter().find(|r| r.0 == n).map(|r| (r.1, r.2))
}

/// what p pays to cast c for its madness cost now: the madness cost with every increase and reduction applied
pub fn priced(g: &Game, p: PlayerId, c: CardId) -> Option<Cost> {
    let (generic, pips) = madness_cost(g, c)?;
    Some(cost_of_alt(g, p, c, generic, pips))
}

// ------------------------------------------------------------------ discarding into exile
/// `zones::discard_held`: q discarded madness card c: it goes to exile (not a graveyard) and waits for its trigger
pub fn exile_discarded(g: &mut Game, q: PlayerId, c: CardId) {
    let pl = g.player_mut(q);
    pl.exile.push(c);
    pl.madness_wait.push(c);
    crate::glog!(g, "    {} is discarded into exile (madness)", g.db.get(c).name);
}

/// `zones::discard_held`, after the Discard triggers of the cards were queued: the madness trigger of each card
/// exiled by this discard
pub fn queue(g: &mut Game, q: PlayerId, cards: &[CardId]) -> Res {
    let ts: Vec<Trigger> = cards.iter().map(|&c| Trigger::new(q, None, TrigAct::Madness { p: q, c })).collect();
    queue_triggers(g, ts)
}

/// the madness card c leaves p's exile and its wait for the trigger ends (cast or declined)
fn leave_exile(g: &mut Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player_mut(p);
    if let Some(i) = pl.madness_wait.iter().position(|&x| x == c) {
        pl.madness_wait.remove(i);
    }
    pl.exile.take(c)
}

/// the madness card c is not cast: from exile to the graveyard, a new object (CR 400.7). It was not discarded to get
/// there, so no discard payoff, Necropotence or Tergrid sees it; the graveyard arrival is heard (`Event::CardsToGy`)
fn decline(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if !leave_exile(g, p, c) {
        return Ok(());
    }
    crate::glog!(g, "    {} puts {} into the graveyard (madness declined)", g.player(p).name, g.db.get(c).name);
    put_in_gy(g, p, c);
    crate::impls::t12_brago_meren::note_gy(g, c); // --- Tiers 1/2 (brago-meren)
    if !g.hooks.is_empty() && g.player(p).gy.contains(&c) {
        fire_trigger(g, Event::CardsToGy, Call::Cards { p, cards: vec![c] })?;
    }
    Ok(())
}

// ------------------------------------------------------------------ the trigger
/// `TrigAct::Madness`: p discarded c into exile; cast it for its madness cost or put it into the graveyard
pub fn resolve(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let waiting = |g: &Game| g.player(p).madness_wait.contains(&c) && g.player(p).exile.contains(&c);
    if !waiting(g) {
        // already dealt with (a copy of this trigger resolved first), or the card left exile: nothing to do
        if !g.trig_probe && !g.player(p).exile.contains(&c) {
            g.player_mut(p).madness_wait.retain(|&x| x != c);
        }
        return Ok(());
    }
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    let name = g.db.get(c).name.clone();
    if !trigger_window_card(g, p, c, "madness: cast it for its madness cost")? {
        // countered: it stays in exile (CR 702.35a); the wait ends
        g.player_mut(p).madness_wait.retain(|&x| x != c);
        return Ok(());
    }
    if !waiting(g) {
        return Ok(());
    }
    // the cast is made while the trigger resolves: not past an opponent's Teferi, Time Raveler
    let now = crate::impls::line_check::instant_speed_ok(g, p);
    let Some(cost) = priced(g, p, c).filter(|_| now) else { return decline(g, p, c) };
    let cast = if crate::human::is_human(g, p) {
        crate::human::gix::madness_cast(g, p, c, cost.generic(), cost.pips())?
    } else if let Some(target) = ai_wants(g, p, c) {
        let ctx = Ctx { target, ..Ctx::default() };
        // not cast (it would kill p): nothing is paid, and it goes to the graveyard as when declined
        crate::engine::cast::cast_held(g, p, c, intern("madness"), "exile", ctx, |h| {
            let (base_gn, base_pips) = madness_cost(h, c).expect("priced madness cost");
            let paid = crate::engine::mana::pay_alternative(h, p, c, base_gn, base_pips, 0)?;
            if paid {
                crate::glog!(h, "    {} casts {name} for its madness cost", h.player(p).name);
                leave_exile(h, p, c);
            }
            Ok(paid)
        })?
        .was_cast()
    } else {
        false
    };
    if !cast {
        decline(g, p, c)?;
    }
    Ok(())
}

/// the person (or the AI) cast c: it is out of exile and no longer waits. `human/gix.rs::madness_cast` calls this
/// just before `cast_card`
pub fn cast_from_exile(g: &mut Game, p: PlayerId, c: CardId) {
    leave_exile(g, p, c);
}

// ------------------------------------------------------------------ the AI's choice
/// the AI's target for c's madness cast: Some(None) a creature (no target), Some(Some(t)) a spell with its target,
/// None no use for it. Payability is not looked at.
fn aim(g: &Game, p: PlayerId, c: CardId) -> Option<Option<PermId>> {
    if !cast_allowed(g, p, c, "madness") {
        return None;
    }
    match &*g.db.get(c).name {
        ICHOR_SLICK => slick_target(g, p, c).map(Some),
        DARK_WITHERING => withering_target(g, p, c).map(Some),
        _ if g.db.get(c).creature => Some(None),
        _ => None,
    }
}

/// the opposing nonblack creature Dark Withering kills that is worth 1.5 or more, the most valuable
fn withering_target(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    let tg = legal_targets(g, p, "destroy", "c", false, Some(c));
    let worth: Vec<PermId> = tg.into_iter().filter(|&m| pval(g, m) >= 1.5).collect();
    max_by(&worth, |m| pval(g, m))
}

/// the AI casts the madness card c when it can pay the priced cost and has a use for it: the target of the spell
/// (`Some(None)`: a creature has none)
fn ai_wants(g: &Game, p: PlayerId, c: CardId) -> Option<Option<PermId>> {
    let cost = priced(g, p, c)?;
    if !can_pay_spell(g, p, c, &cost, false) {
        return None;
    }
    aim(g, p, c)
}

/// would p, an AI, cast the card c in its hand if it were discarded now, after `held` more mana was spent (Gix's
/// ability)? For the discard choosers (`discard_engine::discard_bonus`, `gix_outlets::is_spare`). With `held` the
/// colours are not checked, only the total.
pub fn would_cast(g: &Game, p: PlayerId, c: CardId, held: u32) -> bool {
    let Some(cost) = priced(g, p, c) else { return false };
    let affordable =
        if held == 0 { can_pay_spell(g, p, c, &cost, false) } else { total_mana(g, p, false) >= held + cost.total() };
    affordable && aim(g, p, c).is_some()
}

// ------------------------------------------------------------------ Dark Withering
/// destroy target nonblack creature: the target is checked again as the spell resolves (still nonblack, no protection
/// from the spell's colours, no hexproof from them), or the spell does nothing (CR 608.2b)
fn withering_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let cols = g.db.get(c).colors;
    if let Some(t) = ctx.target
        && g.perm(t).on_bf
        && g.is_creature(t)
        && !colors_of(g, t).has('B')
        && !protected_from(g, t, cols)
        && !(g.perm(t).owner != p && hexproof_from(g, t, cols))
    {
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
    }
    Ok("gy")
}

// ------------------------------------------------------------------ Asylum Visitor
/// at the beginning of each player's upkeep, if that player has no cards in hand: its controller draws a card and
/// loses 1 life
fn visitor_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if hand_count(g, p) != 0 || !g.player(p).alive {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "draw a card and lose 1 life", None)? {
        return Ok(());
    }
    if hand_count(g, p) != 0 {
        return Ok(()); // the "if" is true again as it resolves, or the trigger does nothing
    }
    draw(g, o, 1, false)?;
    lose_life(g, o, 1, Some(o), "other", None)?;
    crate::engine::life::check_state(g)
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, DARK_WITHERING)?;
    c.resolve = Some(withering_resolve);
    r.card(db, ASYLUM_VISITOR)?.upkeep = Some(visitor_upkeep);
    Ok(())
}
