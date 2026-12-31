//! Alternative costs for spells cast from hand (Daze, Force of Will-style pitch, "exile a red card"), and the cost
//! increases that still apply to them (Defense Grid, Trinisphere, Thalia).
//!
//! A card with an alternative cost has an `alt_cost` slot (hooks.rs `AltCost`): `ok` says whether it can be paid now,
//! `pay` pays it, `lost` says how many cards' worth of value it gives up (the AI's price). The engine asks through
//! this module, so a card needs no special case in the casting code.
//!
//! The AI's rule, as for Force of Will: pay the alternative cost when the mana cost can't be paid, or when it costs
//! nothing of value (`lost == 0`, Mindbreak Trap's free mode). Each card lost raises the bar for casting: counters
//! raise the counter threshold by 1.5 per card (`stack::ai_respond`), removal and wipes lower their utility by 1.5.

use crate::engine::cast::castable;
use crate::engine::mana::{
    alternative_payment, can_pay_spell, can_pay_spell_with_life, cost_of_alt, pay_alternative, pay_spell,
};
use crate::flow::Res;
use crate::hooks::AltCost;
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

/// the card's alternative-cost slot, if it has one
pub fn slot(g: &Game, c: CardId) -> Option<AltCost> {
    g.registry.get(c).and_then(|i| i.alt_cost)
}

/// The mana a spell cast without paying its mana cost still costs: cost increases (Defense Grid's {3} off the caster's
/// turn, Thalia, Trinisphere's floor of three), less any reductions, never below 0.
pub fn tax(g: &Game, p: PlayerId, c: CardId) -> u32 {
    let mut t = crate::dsl::cost_delta(g, p, c) + crate::impls::t0_stella::kaza_delta(g, p, c);
    let mut floor = 0;
    if !g.hooks.is_empty() {
        t += crate::engine::hooks::total_cost(g, p, c);
        floor = crate::engine::hooks::max_min_cost(g, p, c);
    }
    t.max(floor).max(0) as u32
}

/// can p pay the tax of casting c for free (always true when nothing taxes it)
pub fn tax_payable(g: &Game, p: PlayerId, c: CardId) -> bool {
    let t = tax(g, p, c);
    t == 0 || can_pay_spell(g, p, c, t, "", false)
}

/// The one price in mana of casting c for its alternative cost (601.2f): the alternative cost's own mana with every
/// increase and reduction, the Trinisphere minimum applied to the total. Without mana of its own it is the tax. The
/// affordability checks (menu, stop, AI) and the payment all ask this.
pub fn price(g: &Game, p: PlayerId, c: CardId) -> (u32, String) {
    match slot(g, c).and_then(|a| a.mana) {
        Some((generic, pips)) => cost_of_alt(g, p, c, generic, pips),
        None => (tax(g, p, c), String::new()),
    }
}

/// can p pay `price` now (an alternative cost's own mana as `mana::alternative_payment` would pay it)
fn price_payable(g: &Game, p: PlayerId, c: CardId) -> bool {
    let Some((generic, pips)) = slot(g, c).and_then(|a| a.mana) else { return tax_payable(g, p, c) };
    let w = alternative_payment(g, p, c, generic, pips);
    (w.generic == 0 && w.pips.is_empty() && w.life == 0)
        || can_pay_spell_with_life(g, p, c, w.generic, &w.pips, false, w.life)
}

/// pay the tax of a free cast; false (nothing paid) if p can't
pub fn pay_tax(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let t = tax(g, p, c);
    if t == 0 {
        return Ok(true);
    }
    pay_spell(g, p, c, t, "", false)
}

/// can p cast `c` from hand for its alternative cost now (the cost itself, the card's locks, and the whole `price`)?
/// `spell` is the spell it answers, if any (Disrupting Shoal needs its mana value).
pub fn available(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> bool {
    open(g, p, c, spell) && price_payable(g, p, c)
}

/// `available` without the mana (`price`): the rest of the alternative cost and the card's locks
pub fn open(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> bool {
    let Some(a) = slot(g, c) else { return false };
    // --- gycast P2c: a counterspell the graveyard lets p cast keeps its alternative cost, except under a flashback mark (which
    // is itself the alternative cost)
    let zone = if g.player(p).hand.contains(&c) {
        "hand"
    } else {
        use crate::engine::gycast::{counter_permission, gyp};
        // a counter's graveyard permission, else any other (Yawgmoth's Will lets an alternative cost be paid; escape
        // and flashback are alternative costs themselves, CR 118.9a)
        match counter_permission(g, p, c).or_else(|| gyp(g, p, c)) {
            Some(gp) if !crate::engine::gycast::counter_mana_only(&gp) => crate::engine::gycast::gyp_zone(&gp),
            _ => return false,
        }
    };
    (a.ok)(g, p, c, spell) && (!g.cast_checks() || castable(g, p, c, zone))
}

/// cards' worth of value the alternative cost gives up (0 without a slot)
pub fn lost(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> f64 {
    slot(g, c).map_or(0.0, |a| (a.lost)(g, p, c, spell))
}

/// should the AI pay `c`'s alternative cost, given that its mana cost is `(generic, pips)`? Yes when it can and the mana
/// cost can't be paid, or the alternative costs nothing of value.
pub fn use_alt(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>, generic: u32, pips: &str) -> bool {
    available(g, p, c, spell) && (!can_pay_spell(g, p, c, generic, pips, false) || lost(g, p, c, spell) <= 0.0)
}

/// pay `c`'s alternative cost: its `price` in one payment, then the rest of it. False, nothing paid, if it can't be paid.
pub fn pay_alt(g: &mut Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> Res<bool> {
    if !available(g, p, c, spell) {
        return Ok(false);
    }
    let a = slot(g, c).unwrap();
    g.mana_spent = 0;
    g.mana_colored = false;
    g.spent_keep = true;
    let r = (|| -> Res<bool> {
        let paid = match a.mana {
            Some((generic, pips)) => pay_alternative(g, p, c, generic, pips, 0)?,
            None => pay_tax(g, p, c)?,
        };
        if !paid {
            return Ok(false);
        }
        (a.pay)(g, p, c, spell)
    })();
    g.spent_keep = false;
    r
}
