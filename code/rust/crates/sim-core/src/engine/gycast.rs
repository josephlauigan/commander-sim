//! Casting a spell from a graveyard by permission (--- gycast, P2a).
//!
//! A **way** says who permits the cast, what it adds to the cost, where the spell goes afterwards and its once-per-turn
//! source. The cast itself is the engine's: the way is priced by the 601.2f pipeline (`mana::cost_of_x`, so every tax and
//! reduction applies, Emet-Selch's {2} included), its extra costs are paid after the mana, `commit` writes what the spell
//! carries into its `Ctx`, and `cast::cast_card(.., "mgy", ctx)` puts it on the stack (the card leaves the graveyard
//! there, a countered spell still used its permission: `cast_card` stamps `DataKey::GyOnce`).
//!
//! Ways built in P2a (the permission lists):
//!  - Lurrus of the Dream-Den: on its controller's turn, once for each Lurrus object, a permanent spell with mana value 2
//!    or less. The mana value is the spell's: with {X} in the cost it counts the X chosen (the cap `x_cap` keeps it at 2).
//!    The spell keeps its own timing and goes where any spell goes.
//!  - Noctis, Prince of Lucis: an artifact spell, paying 3 life in addition; the artifact enters with a finality counter.
//!  - Rona, Sheoldred's Faithful: Rona herself, discarding two cards in addition.
//!
//! P2b adds the ways that cast an instant or sorcery card (the counterspell casts are P2c), each paying the card's mana cost
//! and exiling the spell where it would reach a graveyard (`GyWay::gy_exile`):
//!  - Emet-Selch of the Third Seat: while its trigger resolves (`Game::gy_now` with the source), once each turn for each Emet
//!    (`Way::Emet`; the stamp is written as the spell is cast, so a countered spell used it). The cast ignores type timing.
//!  - Vohar, Vodalian Desecrator: the card his {2}, sacrifice ability named, this turn (`Player::gy_grant`, `Way::Grant`).
//!  - Bösium Strip: the instant or sorcery that is the top card of the graveyard, the turn the Strip was activated
//!    (`Player::strip_turn`, `Way::StripTop`); it chains to the next top, and outlives the Strip.
//!  - `gyp`: the permission the AI's removal, wipe, generic and X-drain casts use (`brain::spell_sources`): the ways above, a
//!    Snapcaster Mage / Dralnu mark (`Player::fb_grant`) or Yawgmoth's Will. Lurrus, Noctis and Rona keep their hook options.
//!  - `order_batch`: the owner of a Strip chooses which of the cards that reach the graveyard together goes on top.
//!
//! P2c adds the counterspells: a counterspell in the graveyard that one of those permissions (or Yawgmoth's Will, or a flashback
//! mark) lets its controller cast is a counter the seat may cast in response (`counter_permission`, `gy_counters`; read by
//! `stack::pick_counter_only`, cast by `stack::cast_counter_spell_with`). The card never leaves the graveyard before it is paid
//! for, so Emet-Selch's {2}, and every other tax and reduction (`stack::counter_cost` prices a graveyard counterspell through the cost pipeline), apply as they do to every other graveyard cast.
//!
//! The same module prices the flashback and escape casts (`flashback_price`): a graveyard cast pays the alternative cost
//! as the BASE of the pipeline (`cost_of_alt`), so Thalia's tax and Emet-Selch's reduction apply to it (CR 601.2f), where
//! it used to be paid raw.
//!
//! AI (PROVISIONAL, never tuned by a sim): `LURRUS_SAVE_PEN`, `NOCTIS_PEN`, `FINALITY_PEN`, `FINALITY_PEN_PLAIN` and
//! `RONA_PEN` come off the card's usual `card_utility`; Noctis's life is paid only above `PHYREXIAN_LIFE_FLOOR`.

use crate::cards::Types;
use crate::engine::cast::{cast_card, castable, parse_cost};
use crate::engine::cost::Cost;
use crate::engine::life::lose_life;
use crate::engine::mana::{
    PHYREXIAN_LIFE_FLOOR, can_pay_life, can_pay_price, cost_of_x, pay_price, phyrexian_life
};
use crate::engine::reserve::{self, Held};
use crate::engine::values::{card_name, hand_proper};
use crate::engine::zones::discard_cards;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::tag::Tag;

pub use crate::impls::gy_casters::{EMET, LURRUS, NOCTIS, RONA}; // the card names live with the card code

/// the AI's price for spending Lurrus's once-a-turn permission on a card it could cast later from the hand (PROVISIONAL)
pub const LURRUS_SAVE_PEN: f64 = 0.3;
/// the AI's price for paying 3 life (PROVISIONAL)
pub const NOCTIS_PEN: f64 = 0.45;
/// the AI's price for a finality counter on a permanent that has a dies value (PROVISIONAL), and on one that has none
pub const FINALITY_PEN: f64 = 0.5;
pub const FINALITY_PEN_PLAIN: f64 = 0.1;
/// the AI's price for discarding two cards for Rona (PROVISIONAL)
pub const RONA_PEN: f64 = 1.0;
/// the AI's price for a recast that is exiled afterwards, as a printed flashback is scored (`card_utility - 0.5`)
pub const EXILED_PEN: f64 = 0.5;
/// the AI casts the card Emet-Selch's trigger lets it cast only when the play is worth more than this (PROVISIONAL)
pub const EMET_CAST_MIN: f64 = 0.0;
/// the AI's price for activating Bösium Strip ({3} and the tap, at instant speed), Vohar's {2} and sacrifice (a creature
/// and a draw engine gone), and Dralnu's {T}, taken off the best play they open (PROVISIONAL)
pub const STRIP_ACT_PEN: f64 = 1.0;
pub const VOHAR_ACT_PEN: f64 = 1.5;
pub const DRALNU_ACT_PEN: f64 = 0.3;

/// who permits the cast; the permanent is the source of a once-each-turn permission or a life payment
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Lurrus(PermId),
    Noctis(PermId),
    Rona,
    /// --- P2b: the card Vohar's ability named, this turn
    Grant,
    /// --- P2b: the top card of the graveyard under Bösium Strip's activation of this turn
    StripTop,
    /// --- P2b: Emet-Selch's trigger resolving (the source is its Emet-Selch, whose once-each-turn stamp the cast writes)
    Emet(PermId),
}

/// one permission to cast one card from its owner's graveyard, with what the cast adds and does
#[derive(Debug, Clone, PartialEq)]
pub struct GyWay {
    pub way: Way,
    /// life paid in addition (Noctis)
    pub life: i32,
    /// cards discarded in addition (Rona)
    pub discard: u32,
    /// the spell is exiled where it would reach the graveyard (`Ctx::gy_exile`; none of this PR's ways)
    pub gy_exile: bool,
    /// the permanent enters with a finality counter (`Ctx::finality`)
    pub finality: bool,
    /// the largest X the spell may be cast with (its mana value with X counted must stay within the permission)
    pub x_cap: Option<i32>,
    /// the permission spent by the cast, once each turn (Lurrus)
    pub once: Option<PermId>,
}

/// `c` is in p's graveyard and nothing else is holding it: not in the hand, the command zone, taken from an opponent
/// (`stolen`, Opposition Agent's `agent_ids`)
pub fn from_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    pl.gy.contains(&c)
        && !pl.hand.contains(&c)
        && !pl.cmd_zone_of(c)
        && !pl.stolen.contains_key(&c)
        && !pl.agent_ids.contains(&c)
}

/// p's live permanents with this card name and their abilities on
pub(crate) fn sources(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.neutered && x.owner == p && card_name(g, m) == Some(name)
        })
        .collect()
}

/// m is one of p's Noctis, Prince of Lucis with its abilities on (the person's Tergrid's Lantern cast, `impls::gy_casters`)
pub fn noctis_live(g: &Game, p: PlayerId, m: PermId) -> bool {
    sources(g, p, NOCTIS).contains(&m)
}

/// m's graveyard permission is a static ability (Lurrus, Noctis): casting a spell is not activating an ability of m, so
/// Cursed Totem, Pithing Needle, Arrest ... do not stop it (`brain::hook_options` skips `ability_locked` for these)
pub fn static_source(g: &Game, m: PermId) -> bool {
    matches!(card_name(g, m), Some(LURRUS | NOCTIS))
}

/// has this permission been used this turn (Lurrus's once-each-turn stamp)
pub fn used_this_turn(g: &Game, m: PermId) -> bool {
    g.perm(m).data.get(DataKey::GyOnce) == Some(&Val::Stamp(g.turn_stamp()))
}

/// every permission p has now to cast c from the graveyard: the permission is there and its extra cost can be paid. Not
/// asked here: the mana (`price`, `affordable`) and the spell's own timing (the caller's: the AI casts in its main phases,
/// a person's cast is checked by `human::legal::check_cast_gy`)
pub fn ways(g: &Game, p: PlayerId, c: CardId) -> Vec<GyWay> {
    let d = g.db.get(c);
    if !from_gy(g, p, c) || d.land || !g.player(p).alive {
        return vec![];
    }
    let mut out = vec![];
    // Lurrus: your turn, once each Lurrus, a permanent spell with mana value 2 or less (X counts as chosen)
    if d.perm && g.active == Some(p) && d.cmc <= 2 {
        let x_cap = (d.xcount > 0).then(|| ((2 - d.cmc) / d.xcount) as i32);
        for m in sources(g, p, LURRUS) {
            if !used_this_turn(g, m) {
                out.push(GyWay {
                    way: Way::Lurrus(m),
                    life: 0,
                    discard: 0,
                    gy_exile: false,
                    finality: false,
                    x_cap,
                    once: Some(m),
                });
            }
        }
    }
    // Noctis: an artifact spell, 3 life in addition, a finality counter
    if d.perm && d.types.has(Types::ARTIFACT) && can_pay_life(g, p, 3) {
        for m in sources(g, p, NOCTIS) {
            out.push(GyWay {
                way: Way::Noctis(m),
                life: 3,
                discard: 0,
                gy_exile: false,
                finality: true,
                x_cap: None,
                once: None,
            });
        }
    }
    // Rona: this card, discarding two cards (from the hand proper: an exiled card held there is not discarded)
    if &*d.name == RONA && hand_proper(g, p).len() >= 2 {
        out.push(GyWay {
            way: Way::Rona,
            life: 0,
            discard: 2,
            gy_exile: false,
            finality: false,
            x_cap: None,
            once: None,
        });
    }
    // --- P2b: an instant or sorcery card, for its mana cost, exiled instead of reaching a graveyard
    if d.instant || d.sorcery {
        let pl = g.player(p);
        let plain = |way, once| GyWay { way, life: 0, discard: 0, gy_exile: true, finality: false, x_cap: None, once };
        if matches!(&pl.gy_grant, Some((st, cs)) if *st == g.turn_stamp() && cs.contains(&c)) {
            out.push(plain(Way::Grant, None));
        }
        if pl.strip_turn == Some(g.turn_stamp()) && pl.gy.last() == Some(&c) {
            out.push(plain(Way::StripTop, None));
        }
        if let Some((q, cc, src)) = g.gy_now
            && q == p
            && cc == c
        {
            match src {
                Some(m) if !used_this_turn(g, m) => out.push(plain(Way::Emet(m), Some(m))),
                Some(_) => {}
                None => out.push(plain(Way::Grant, None)), // weighed as if granted (`with_now`)
            }
        }
    }
    out
}

/// what the cast costs in mana with X = x (x counts once for each {X} in the cost): the engine's price, every tax and
/// reduction included. The pipeline sees a card in the graveyard, so Emet-Selch's reduction is in it
pub fn price(g: &Game, p: PlayerId, c: CardId, x: i32) -> Cost {
    let per = g.db.get(c).xcount as i32;
    cost_of_x(g, p, c, per.saturating_mul(x.max(0)))
}

/// can p pay `cost` for casting c (a mana source restricted to this spell counts)
pub fn affordable(g: &Game, p: PlayerId, c: CardId, cost: &Cost) -> bool {
    can_pay_price(g, p, c, cost.generic(), cost.pips(), false) // (the spell being paid for is peeked at by `can_pay_spell`)
}

/// The X the AI casts c with under this way, None when it can't cast it at all: a card with its own choice of X
/// (`CardImpl::auto_x`: Hangarback Walker's one to four) keeps it up to the way's cap, any other X card takes what the mana
/// pays for up to the cap; an {X} permanent with X = 0 is never cast (it would enter with no counters, a 0/0 or a dead
/// Chalice). A card without {X} has X = 0.
pub fn ai_x(g: &Game, p: PlayerId, c: CardId, w: &GyWay) -> Option<i32> {
    ai_x_capped(g, p, c, w.x_cap)
}

/// `ai_x` for a cap alone (a permission that is no `GyWay`: a flashback mark, Yawgmoth's Will)
fn ai_x_capped(g: &Game, p: PlayerId, c: CardId, cap: Option<i32>) -> Option<i32> {
    let d = g.db.get(c);
    if d.xcount == 0 {
        return Some(0);
    }
    let cap = cap.unwrap_or(i32::MAX);
    let x = match crate::cardcode::auto_x(g, p, c) {
        Some(Some(x)) => x.min(cap),
        Some(None) => return None,
        None => crate::ai::brain::max_x_upto(g, p, c, d.xcount, false, cap),
    };
    (x > 0).then_some(x)
}

/// the cheapest affordable way for c now (the fewest mana, then the fewest cards, then the least life), for the AI; the
/// price is for the X `ai_x` chooses
pub fn best(g: &Game, p: PlayerId, c: CardId) -> Option<GyWay> {
    let mut best: Option<((u32, u32, i32), GyWay)> = None;
    for w in ways(g, p, c) {
        let Some(x) = ai_x(g, p, c, &w) else { continue };
        let cost = price(g, p, c, x);
        if !castable(g, p, c, "mgy") || !affordable(g, p, c, &cost) {
            continue;
        }
        let key = (cost.total(), w.discard, w.life);
        if best.as_ref().is_none_or(|b| key < b.0) {
            best = Some((key, w));
        }
    }
    best.map(|b| b.1)
}

/// write what the way adds to the spell into its `Ctx`: the once-per-turn source (stamped when the spell is cast), the
/// finality counter, the exile-instead
pub fn commit(w: &GyWay, ctx: &mut Ctx) {
    ctx.gy_once = w.once;
    ctx.finality |= w.finality;
    ctx.gy_exile |= w.gy_exile;
}

/// the cast of a spell under a once-each-turn permission uses it (the stamp is written when the spell is cast: a countered
/// spell still used it). `cast::cast_card` and a person's reanimation cast (`human::cast_rean`, which does not go through
/// `cast_card`) both call it
pub fn spend(g: &mut Game, ctx: &Ctx) {
    if let Some(src) = ctx.gy_once {
        let st = g.turn_stamp();
        g.perm_mut(src).data.set(DataKey::GyOnce, Val::Stamp(st));
    }
}

/// the cards the AI discards for the way (Rona): the ones it would discard to Demonic Embrace, and never a card worth keeping
/// (the same worth test), or None when it has none to spare. Nothing is paid here
fn ai_discards(g: &Game, p: PlayerId, n: u32) -> Option<Vec<CardId>> {
    let mut hand = hand_proper(g, p);
    let (mut pile, mut out) = (0u8, vec![]);
    for _ in 0..n {
        let d = crate::impls::kefka::discard_choice(g, p, &hand, pile)?;
        if crate::engine::tutors::card_worth(g, p, d, false) > 40.0 && !crate::impls::kefka::wants_gy(g, d) {
            return None;
        }
        pile |= crate::impls::kefka::card_types(g, d);
        hand.retain(|&x| x != d);
        out.push(d);
    }
    Some(out)
}

/// The AI casts c from its graveyard under way `w`: the X, the mana, the life and the discards (all of them or none are
/// paid), then the cast. False, nothing paid, when it can't now
pub fn ai_cast(g: &mut Game, p: PlayerId, c: CardId, w: &GyWay) -> Res<bool> {
    // (a card with its own AI path, a reanimation spell: `cast_card` has none for it, so it would be an enchantment that does nothing.
    // An X drain is the exception: its effect is the card's own and its plan's graveyard twin casts it through here)
    if (crate::ai::brain::special(g, c) && !g.db.get(c).tag(Tag::Xdrain))
        || !ways(g, p, c).contains(w)
        || !castable(g, p, c, "mgy")
    {
        return Ok(false);
    }
    let Some(x) = ai_x(g, p, c, w) else { return Ok(false) };
    let cost = price(g, p, c, x);
    // Phyrexian symbols (and K'rrik's {B}) `price` left out of the mana are paid with 2 life each, with the way's own life
    let phy_life = phyrexian_life(g, p, c, cost.pips());
    if !affordable(g, p, c, &cost) || !can_pay_life(g, p, w.life + phy_life) {
        return Ok(false);
    }
    let discards = if w.discard > 0 {
        match ai_discards(g, p, w.discard) {
            Some(v) => v,
            None => return Ok(false),
        }
    } else {
        vec![]
    };
    // a card to be discarded is not exiled for mana first; the life is the way's own and each Phyrexian symbol's
    let held = Held { cards: discards.clone(), ..Held::default() };
    let life = w.life.saturating_add(phy_life);
    let paid = reserve::holding(g, p, held, |g| -> Res<bool> {
        Ok(affordable(g, p, c, &cost)
            && crate::engine::mana::pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), false, life)?)
    })?;
    if !paid {
        return Ok(false);
    }
    let db = g.db.clone();
    let d = db.get(c);
    let name = d.name.clone();
    let spent = crate::engine::cast::take_mana_record(g, p);
    if w.life + phy_life > 0 {
        lose_life(g, p, w.life + phy_life, Some(p), "life", None)?;
    }
    discard_cards(g, p, &discards)?;
    crate::engine::cast::put_mana_record(g, spent);
    let mut ctx = Ctx { x, ..Ctx::default() };
    commit(w, &mut ctx);
    crate::glog!(g, "  {} casts {} from the graveyard ({})", g.player(p).name, name, label(g, w));
    cast_card(g, p, c, "mgy", ctx)?;
    Ok(true)
}

/// the way's name in a log or a menu
pub fn label(g: &Game, w: &GyWay) -> String {
    match w.way {
        Way::Lurrus(m) => format!("{}, once each turn", card_name(g, m).unwrap_or(LURRUS)),
        Way::Noctis(m) => format!("{}: {} life, finality counter", card_name(g, m).unwrap_or(NOCTIS), w.life),
        Way::Rona => format!("discarding {} cards", w.discard),
        Way::Grant => "Vohar, Vodalian Desecrator: exiled afterwards".into(),
        Way::StripTop => "Bösium Strip: the top card, exiled afterwards".into(),
        Way::Emet(m) => format!("{}: exiled afterwards", card_name(g, m).unwrap_or("Emet-Selch of the Third Seat")),
    }
}

/// the card that lets a person cast c from the graveyard, as the page prints it after the name (the first way's)
pub fn permission_name(g: &Game, p: PlayerId, c: CardId) -> &'static str {
    match ways(g, p, c).first().map(|w| w.way) {
        Some(Way::Lurrus(_)) => LURRUS,
        Some(Way::Noctis(_)) => NOCTIS,
        Some(Way::Grant) => "Vohar, Vodalian Desecrator",
        Some(Way::StripTop) => "Bösium Strip",
        Some(Way::Emet(_)) => "Emet-Selch of the Third Seat",
        _ => "discarding two cards",
    }
}

/// why a graveyard card has no way now, for a person who tried (None: not a card any way would let them cast)
pub fn hint(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let d = g.db.get(c);
    if !from_gy(g, p, c) || d.land || !d.perm {
        return None;
    }
    let name = d.name.to_string();
    if &*d.name == RONA && hand_proper(g, p).len() < 2 {
        return Some(format!("{name} needs two other cards in your hand to discard."));
    }
    let lurrus = sources(g, p, LURRUS);
    if !lurrus.is_empty() && d.cmc <= 2 {
        if g.active != Some(p) {
            return Some("Lurrus of the Dream-Den lets you cast from your graveyard only during your turn.".into());
        }
        if lurrus.iter().all(|&m| used_this_turn(g, m)) {
            return Some("Each Lurrus of the Dream-Den has already been used this turn.".into());
        }
    }
    if d.types.has(Types::ARTIFACT) && !sources(g, p, NOCTIS).is_empty() && !can_pay_life(g, p, 3) {
        return Some(format!("{name}: you can't pay 3 life for Noctis, Prince of Lucis."));
    }
    None
}

/// A person pays the way's extra costs after the mana: the life, then the cards they choose to discard. False if they
/// can no longer (nothing is paid in that case)
pub fn pay_extra_person(g: &mut Game, p: PlayerId, c: CardId, w: &GyWay) -> Res<bool> {
    if w.life > 0 && !can_pay_life(g, p, w.life) {
        return Ok(false);
    }
    let mut chosen = vec![];
    if w.discard > 0 {
        let hand = hand_proper(g, p);
        if hand.len() < w.discard as usize {
            return Ok(false);
        }
        let prompt = format!("{}: discard a card", g.db.get(c).name);
        chosen = crate::human::choices::pick_cards(g, p, &hand, w.discard as usize, &prompt, "choose")?;
    }
    if w.life > 0 {
        lose_life(g, p, w.life, Some(p), "life", None)?;
    }
    discard_cards(g, p, &chosen)?;
    Ok(true)
}

/// does the card have a dies value: card code or a tag that makes something when it dies (the AI's finality price)
pub fn dies_value(g: &Game, c: CardId) -> bool {
    g.registry.get(c).is_some_and(|i| i.self_dies.is_some()) || g.db.get(c).tag(Tag::Wurmcoil)
}

/// the AI's price for this way, taken off the card's usual `card_utility` (PROVISIONAL constants above)
pub fn ai_penalty(g: &Game, c: CardId, w: &GyWay) -> f64 {
    match w.way {
        Way::Lurrus(_) => LURRUS_SAVE_PEN,
        Way::Noctis(_) => NOCTIS_PEN + if dies_value(g, c) { FINALITY_PEN } else { FINALITY_PEN_PLAIN },
        Way::Rona => RONA_PEN,
        Way::Grant | Way::StripTop | Way::Emet(_) => EXILED_PEN, // (P2b: the recast is exiled, so it is the card's last use)
    }
}

/// the AI's life rule for Noctis's payment: only above the floor it keeps for Phyrexian mana
pub fn ai_life_ok(g: &Game, p: PlayerId, w: &GyWay) -> bool {
    w.life == 0 || g.player(p).life > PHYREXIAN_LIFE_FLOOR
}

// ------------------------------------------------------------------ flashback and escape prices
/// the price of a card's flashback from the graveyard: the printed flashback cost, or the card's mana cost when it was
/// granted flashback (Snapcaster Mage, Flashback), whichever is cheaper; each with every tax and reduction (the base of the
/// pipeline, CR 601.2f). None: no flashback now
pub fn flashback_price(g: &Game, p: PlayerId, c: CardId) -> Option<crate::engine::cost::Cost> {
    flashback_price_with(g, p, c, 0, "")
}

/// `flashback_price` with `more` generic mana and `syms` symbols of additional cost in the total (CR 601.2f)
pub fn flashback_price_with(
    g: &Game,
    p: PlayerId,
    c: CardId,
    more: u32,
    syms: &str,
) -> Option<crate::engine::cost::Cost> {
    flashback_payment_with(g, p, c, more, syms).map(|w| crate::engine::cost::Cost::new(w.generic, w.pips))
}

/// `flashback_payment_with` as a total the spell payers take, and the life its symbols leave unpaid
pub(crate) fn flashback_cost(g: &Game, p: PlayerId, c: CardId, more: u32) -> Option<(crate::engine::cost::Cost, i32)> {
    flashback_payment_with(g, p, c, more, "").map(|w| (crate::engine::cost::Cost::new(w.generic, w.pips), w.life))
}

pub fn flashback_payment_with(
    g: &Game,
    p: PlayerId,
    c: CardId,
    more: u32,
    syms: &str,
) -> Option<crate::engine::mana::SymbolPayment> {
    let d = g.db.get(c);
    let quote = |gn, base: String| crate::engine::mana::alternative_payment(g, p, c, gn, &base);
    let printed = d.tags.str(Tag::Fb).filter(|s| !s.is_empty()).map(|s| {
        let (gn, base) = parse_cost(s);
        quote(gn + more, format!("{base}{syms}"))
    });
    let granted = ((d.instant || d.sorcery) && crate::human::cards::granted_flashback(g, p, c))
        .then(|| quote(d.generic + more, format!("{}{syms}", d.pips)));
    let total = |w: &crate::engine::mana::SymbolPayment| w.generic + w.pips.chars().count() as u32;
    match (printed, granted) {
        (Some(a), Some(b)) => Some(if total(&b) < total(&a) { b } else { a }),
        (a, b) => a.or(b),
    }
}

// ------------------------------------------------------------------ P2b: the permissions that cast an instant or sorcery
/// run `f` with p's card `c` weighed as if p had permission to cast it from the graveyard now: Emet-Selch's trigger resolving
/// (`src` Some: the once-each-turn way of that Emet-Selch) or the AI choosing a target for Vohar, Bösium Strip or Dralnu
/// (`src` None: `Way::Grant`)
pub fn with_now<R>(g: &mut Game, p: PlayerId, c: CardId, src: Option<PermId>, f: impl FnOnce(&mut Game) -> R) -> R {
    let prev = g.gy_now.replace((p, c, src));
    let r = f(g);
    g.gy_now = prev;
    r
}

/// Emet-Selch's trigger is resolving for p and lets it cast c now (a spell cast this way ignores type timing)
pub fn emet_now(g: &Game, p: PlayerId, c: CardId) -> bool {
    matches!(g.gy_now, Some((q, cc, Some(_))) if q == p && cc == c)
}

/// the permission the AI casts a removal, wipe, generic or X-drain spell from the graveyard under
/// (`brain::spell_sources`, `source_zone`): a way of this file (Emet-Selch's trigger, Vohar, Bösium Strip), a mark that gave the
/// card flashback (Snapcaster Mage, Dralnu, Flashback: its mana cost, exiled afterwards) or Yawgmoth's Will. Lurrus, Noctis
/// and Rona are the AI's hook options (`impls::gy_casters`); a printed flashback is `brain::extra_options`
#[derive(Debug, Clone, PartialEq)]
pub enum Gyp {
    Way(GyWay),
    Mark,
    Yawg,
}

pub fn gyp(g: &Game, p: PlayerId, c: CardId) -> Option<Gyp> {
    let pl = g.player(p);
    let marked = matches!(&pl.fb_grant, Some((st, cs)) if *st == g.turn_stamp() && cs.contains(&c));
    // (the cheap test first: most turns no permission of this kind exists)
    if g.gy_now.is_none() && pl.gy_grant.is_none() && pl.strip_turn.is_none() && !marked && !pl.yawg {
        return None;
    }
    let d = g.db.get(c);
    if d.land || !from_gy(g, p, c) {
        return None;
    }
    // while Emet-Selch's trigger resolves for this card, its own permission is the one the cast uses, so the cast spends its
    // once-each-turn use even when a Strip or Vohar permission covers the card too
    let all = ways(g, p, c);
    let way = if emet_now(g, p, c) { all.iter().find(|w| matches!(w.way, Way::Emet(_))).cloned() } else { None }
        .or_else(|| all.into_iter().find(|w| matches!(w.way, Way::Grant | Way::StripTop | Way::Emet(_))));
    if let Some(w) = way {
        return Some(Gyp::Way(w));
    }
    if marked && (d.instant || d.sorcery) {
        return Some(Gyp::Mark);
    }
    (pl.yawg && pl.yawg_gy.contains(&c)).then_some(Gyp::Yawg)
}

/// the zone the cast of a `gyp` spell names: "mgy" for a way (the spell carries what the way says), "gy" for a mark or
/// Yawgmoth's Will (exiled after, as every flashback cast)
pub fn gyp_zone(gp: &Gyp) -> &'static str {
    if matches!(gp, Gyp::Way(_)) { "mgy" } else { "gy" }
}

/// can the AI pay what the way adds to the cost (its life above the floor it keeps, its discards)? The cards it would
/// discard, nothing paid; None when it can't. The mana is the caller's
pub fn extra_ok(g: &Game, p: PlayerId, w: &GyWay) -> Option<Vec<CardId>> {
    if w.life > 0 && (!can_pay_life(g, p, w.life) || !ai_life_ok(g, p, w)) {
        return None;
    }
    if w.discard == 0 {
        return Some(vec![]);
    }
    ai_discards(g, p, w.discard)
}

/// the AI pays the way's extra cost, after the mana (`extra_ok` chose the discards)
pub fn pay_extra(g: &mut Game, p: PlayerId, w: &GyWay, discards: &[CardId]) -> Res {
    if w.life > 0 {
        lose_life(g, p, w.life, Some(p), "life", None)?;
    }
    discard_cards(g, p, discards)
}

/// The AI casts c from its graveyard under whatever `gyp` finds, with the X its mana pays for: a way through `ai_cast`; a mark
/// or Yawgmoth's Will for the card's mana cost, exiled after. False, nothing paid, when it can't now
pub fn ai_cast_gyp(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let Some(gp) = gyp(g, p, c) else { return Ok(false) };
    if let Gyp::Way(w) = &gp {
        return ai_cast(g, p, c, w);
    }
    let Some(x) = ai_x_capped(g, p, c, None) else { return Ok(false) };
    let cost = price(g, p, c, x);
    if !castable(g, p, c, "gy")
        || !affordable(g, p, c, &cost)
        || !pay_price(g, p, c, cost.generic(), cost.pips(), false)?
    {
        return Ok(false);
    }
    crate::glog!(g, "  {} casts {} from the graveyard", g.player(p).name, g.db.get(c).name);
    cast_card(g, p, c, "gy", Ctx { x, ..Ctx::default() })?;
    Ok(true)
}

/// the instants and sorceries in p's graveyard
pub fn spell_cards(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).instant || g.db.get(c).sorcery).collect()
}

/// p controls a Bösium Strip, or activated one this turn: where a card in the graveyard goes in the pile matters to them
fn strip_relevant(g: &Game, p: PlayerId) -> bool {
    g.player(p).strip_turn == Some(g.turn_stamp()) || !sources(g, p, crate::impls::gy_casters::STRIP).is_empty()
}

/// `batch` just reached p's graveyard together (milled, surveilled, discarded, a pile of Fact or Fiction or Intuition): its
/// owner puts the instant or sorcery they want to cast on top, where Bösium Strip reads it (the cards that arrive at once
/// are in an order their owner chooses). The AI takes the one whose play is worth most (`brain::gy_card_options`, weighed as
/// granted); a person is asked when two or more qualify. Only a Strip owner is affected: for everyone else the order is the
/// engine's (GYC-L2: other `gy.push` sites keep it too)
pub fn order_batch(g: &mut Game, p: PlayerId, batch: &[CardId]) -> Res {
    if batch.len() < 2 || !strip_relevant(g, p) {
        return Ok(());
    }
    // the batch is what is on top of the graveyard now (cards a trigger took out of it are not ordered)
    let mut rest = batch.to_vec();
    let mut k = 0;
    for &c in g.player(p).gy.iter().rev() {
        let Some(i) = rest.iter().position(|&x| x == c) else { break };
        rest.remove(i);
        k += 1;
    }
    let len = g.player(p).gy.len();
    let tail: Vec<CardId> = g.player(p).gy[len - k..].to_vec();
    let mut cands: Vec<CardId> = vec![];
    for &c in &tail {
        if (g.db.get(c).instant || g.db.get(c).sorcery) && !cands.contains(&c) {
            cands.push(c);
        }
    }
    if k < 2 || cands.is_empty() {
        return Ok(());
    }
    // the whole batch is arranged, top card first: a person chooses each card in turn (the last is what is left), the AI puts
    // the spells in the order of what their plays are worth and the other cards below them
    let mut top_first: Vec<CardId> = vec![];
    if crate::human::is_human(g, p) {
        let mut rest: Vec<CardId> = tail.iter().rev().copied().collect();
        while rest.len() > 1 {
            let labels: Vec<String> = rest.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt =
                format!("Bösium Strip: which card goes on top of your graveyard ({} left to place)?", rest.len());
            let j = crate::human::choices::choose_one(g, p, "choose", &prompt, &labels)?;
            top_first.push(rest.remove(j));
        }
        top_first.extend(rest);
    } else {
        let (mut scored, mut others): (Vec<(f64, CardId)>, Vec<CardId>) = (vec![], vec![]);
        for &c in tail.iter().rev() {
            let worth = if cands.contains(&c) { crate::ai::brain::gy_value(g, p, c)? } else { None };
            match worth {
                Some(u) => scored.push((u, c)),
                None => others.push(c),
            }
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0)); // stable: equal worth keeps the engine's order
        top_first.extend(scored.into_iter().map(|x| x.1));
        top_first.extend(others);
    }
    top_first.reverse(); // the top of the graveyard is the end
    let gy = &mut g.player_mut(p).gy;
    gy.truncate(len - k);
    gy.extend(top_first);
    Ok(())
}

// ------------------------------------------------------------------ P2c: counterspells cast from a graveyard
/// the permission under which p may cast counterspell c from the graveyard now: a way (Vohar, the Bösium Strip's top card,
/// Emet-Selch's trigger resolving), a flashback mark (Snapcaster Mage, Dralnu, Flashback) or Yawgmoth's Will. Only an instant
/// or a sorcery card (a creature with a counter ability, Mystic Snake, is not cast by any of them). None: no
pub fn counter_permission(g: &Game, p: PlayerId, c: CardId) -> Option<Gyp> {
    let d = g.db.get(c);
    if !d.tag(Tag::Ctr) || !(d.instant || d.sorcery) {
        return None;
    }
    // (GYC-L11: Mystic Confluence's three modes are chosen and run by the hand-cast code only; from a graveyard it is not cast
    // as a counter by anyone, rather than running one of its modes)
    if &*d.name == crate::human::confluence::NAME {
        return None;
    }
    gyp(g, p, c)
}

/// a flashback mark pays the card's mana cost and nothing else (flashback is an alternative cost, CR 118.9a): no pitch, no
/// Fierce Guardianship, no Daze. A permission to cast the card (a way, Yawgmoth's Will) leaves its own alternative costs open
pub fn counter_mana_only(gp: &Gyp) -> bool {
    matches!(gp, Gyp::Mark)
}

/// the counterspells p may cast from the graveyard now, each with its permission
pub fn gy_counters(g: &Game, p: PlayerId) -> Vec<(CardId, Gyp)> {
    let pl = g.player(p);
    // (the cheap test first: `gyp` returns None for everything when no permission of any kind exists)
    if g.gy_now.is_none() && pl.gy_grant.is_none() && pl.strip_turn.is_none() && pl.fb_grant.is_none() && !pl.yawg {
        return vec![];
    }
    pl.gy.iter().filter_map(|&c| counter_permission(g, p, c).map(|gp| (c, gp))).collect()
}

/// is some player's Emet-Selch on the battlefield with its abilities on: a table where a life payment inside a cast starts a
/// trigger (`stack::paying`)
pub fn emet_at_table(g: &Game) -> bool {
    g.players.iter().any(|pl| !sources(g, pl.id, EMET).is_empty())
}
