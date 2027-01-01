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
use crate::engine::cost::{Cost, Paid};
use crate::engine::mana::{
    self, Source, alternative_payment, can_pay_spell, can_pay_spell_with_life, cost_of_alt, pay_alternative, pay_spell,
};
use crate::engine::reserve::{self, Held};
use crate::flow::Res;
use crate::hooks::AltCost;
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

/// the card's alternative-cost slot, if it has one
pub fn slot(g: &Game, c: CardId) -> Option<AltCost> {
    g.registry.get(c).and_then(|i| i.alt_cost)
}

/// The mana a spell cast without paying its mana cost still costs (CR 601.2f, 118.9d): every cost increase (Defense
/// Grid's {3} off the caster's turn, Thalia, Disruptor Flute, Trinisphere's floor of three), less any reductions, never
/// below 0. The one price a free cast has (`mana::cost_of_free`).
pub fn tax(g: &Game, p: PlayerId, c: CardId) -> u32 {
    let cost = crate::engine::mana::cost_of_free(g, p, c);
    cost.total()
}

/// The whole mana of casting c for its alternative cost: every increase and reduction and Trinisphere's floor of three
/// apply to the alternative cost as a whole (CR 601.2f, 118.9d), so under Trinisphere Baleful Mastery's {1}{B} takes one
/// mana more, not three, and a Jet Medallion takes its {1}. For a cost with no mana it is the tax alone
pub fn total(g: &Game, p: PlayerId, c: CardId) -> Cost {
    match slot(g, c).and_then(|a| a.mana) {
        Some((generic, pips)) => cost_of_alt(g, p, c, generic, pips),
        None => crate::engine::mana::cost_of_free(g, p, c),
    }
}

/// the hand cards the alternative cost itself takes (Fury's red card), which the mana added to it must leave: a
/// Spirit Guide among them is not exiled for mana first
fn pitched(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>, a: &AltCost) -> Held {
    if crate::human::is_human(g, p)
        || !mana::units_for(g, p, Some(c), false).iter().any(|w| matches!(w.src, Source::HandCard(_)))
    {
        return Held::default();
    }
    let mut after = g.clone();
    after.log = None;
    if !(a.pay)(&mut after, p, c, spell).is_ok_and(Paid::ok) {
        return Held::default();
    }
    let left = &after.player(p).hand;
    let cards = g.player(p).hand.iter().copied().filter(|&x| x != c && !left.contains(&x)).collect();
    Held { cards, ..Held::default() }
}

/// can p pay the tax of casting c for free (always true when nothing taxes it)
pub fn tax_payable(g: &Game, p: PlayerId, c: CardId) -> bool {
    let t = crate::engine::mana::cost_of_free(g, p, c);
    t.total() == 0 || can_pay_spell(g, p, c, &t, false)
}

/// can p pay the alternative cost's mana now (as `mana::alternative_payment` would pay it, with every increase)
fn price_payable(g: &Game, p: PlayerId, c: CardId) -> bool {
    let Some((generic, pips)) = slot(g, c).and_then(|a| a.mana) else { return tax_payable(g, p, c) };
    let w = alternative_payment(g, p, c, generic, pips);
    (w.cost.total() == 0 && w.life == 0) || can_pay_spell_with_life(g, p, c, &w.cost, false, w.life)
}

/// pay the tax of a free cast; false (nothing paid) if p can't. The tax is all the mana spent on the spell, so an
/// earlier payment's record goes, also when nothing taxes it
pub fn pay_tax(g: &mut Game, p: PlayerId, c: CardId) -> Res<Paid> {
    crate::engine::cast::clear_mana_record(g);
    let t = crate::engine::mana::cost_of_free(g, p, c);
    if t.total() == 0 {
        return Ok(Paid(true));
    }
    pay_spell(g, p, c, &t, false)
}

/// can p cast `c` from hand for its alternative cost now (the cost itself, the card's locks, and the whole mana of it)?
/// `spell` is the spell it answers, if any (Disrupting Shoal needs its mana value).
pub fn available(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> bool {
    if !open(g, p, c, spell) {
        return false;
    }
    let Some(a) = slot(g, c) else { return false };
    let held = pitched(g, p, c, spell, &a);
    if held == Held::default() {
        return price_payable(g, p, c);
    }
    let mut probe = g.clone();
    crate::engine::reserve::set_held(&mut probe, p, Some(held));
    price_payable(&probe, p, c)
}

/// `available` without the mana: the rest of the alternative cost and the card's locks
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
    let wasted =
        || !crate::human::is_human(g, p) && crate::engine::cast::free_cast_countered(g, p, c, total(g, p, c).total());
    (a.ok)(g, p, c, spell) && (!g.cast_checks() || castable(g, p, c, zone)) && !wasted()
}

/// cards' worth of value the alternative cost gives up (0 without a slot)
pub fn lost(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> f64 {
    slot(g, c).map_or(0.0, |a| (a.lost)(g, p, c, spell))
}

/// should the AI pay `c`'s alternative cost, given that its mana cost is `(generic, pips)`? Yes when it can and the mana
/// cost can't be paid, or the alternative costs nothing of value.
pub fn use_alt(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>, cost: &Cost) -> bool {
    available(g, p, c, spell) && (!can_pay_spell(g, p, c, cost, false) || lost(g, p, c, spell) <= 0.0)
}

/// pay `c`'s alternative cost: its mana in one payment, the rest of it. False, nothing paid, if it can't be paid.
pub fn pay_alt(g: &mut Game, p: PlayerId, c: CardId, spell: Option<CardId>) -> Res<Paid> {
    if !available(g, p, c, spell) {
        return Ok(Paid(false));
    }
    let a = slot(g, c).unwrap();
    // the mana the tax and the alternative cost spend adds up as the mana spent on the spell
    crate::engine::cast::clear_mana_record(g);
    g.spent_keep = true;
    let held = pitched(g, p, c, spell, &a);
    let r = (|| -> Res<bool> {
        // the alternative cost's mana and what is added to it are one payment, the one `available` checked
        let paid = reserve::holding(g, p, held, |g| -> Res<bool> {
            match a.mana {
                Some((generic, pips)) => pay_alternative(g, p, c, generic, pips, 0).map(Paid::ok),
                None => pay_tax(g, p, c).map(Paid::ok),
            }
        })?;
        if !paid {
            return Ok(false);
        }
        Ok((a.pay)(g, p, c, spell)?.ok())
    })();
    g.spent_keep = false;
    Ok(Paid(r?))
}
