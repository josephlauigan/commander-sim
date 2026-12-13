//! Casting a spell from a graveyard by permission (--- gycast, P2a).
//!
//! A **way** says who permits the cast, what it adds to the cost, where the spell goes afterwards and its once-per-turn
//! source. The cast itself is the engine's: the way is priced by the 601.2f pipeline (`mana::cost_of_x`, so every tax and
//! reduction applies, Emet-Selch's {2} included), its extra costs are paid after the mana, `commit` writes what the spell
//! carries into its `Ctx`, and `cast::cast_card(.., "mgy", ctx)` puts it on the stack (the card leaves the graveyard
//! there, a countered spell still used its permission: `cast_card` stamps `DataKey::GyOnce`).
//!
//! Ways built in this PR (the permission lists; Emet-Selch's trigger, Vohar, Bösium Strip, Dralnu and the counterspell
//! casts are the later P2b/P2c PRs):
//!  - Lurrus of the Dream-Den: on its controller's turn, once for each Lurrus object, a permanent spell with mana value 2
//!    or less. The mana value is the spell's: with {X} in the cost it counts the X chosen (the cap `x_cap` keeps it at 2).
//!    The spell keeps its own timing and goes where any spell goes.
//!  - Noctis, Prince of Lucis: an artifact spell, paying 3 life in addition; the artifact enters with a finality counter.
//!  - Rona, Sheoldred's Faithful: Rona herself, discarding two cards in addition.
//!
//! The same module prices the flashback and escape casts (`flashback_price`): a graveyard cast pays the alternative cost
//! as the BASE of the pipeline (`cost_of_alt`), so Thalia's tax and Emet-Selch's reduction apply to it (CR 601.2f), where
//! it used to be paid raw.
//!
//! AI (PROVISIONAL, never tuned by a sim): `LURRUS_SAVE_PEN`, `NOCTIS_PEN`, `FINALITY_PEN`, `FINALITY_PEN_PLAIN` and
//! `RONA_PEN` come off the card's usual `card_utility`; Noctis's life is paid only above `PHYREXIAN_LIFE_FLOOR`.

use crate::cards::Types;
use crate::engine::cast::{cast_card, castable, parse_cost};
use crate::engine::life::lose_life;
use crate::engine::mana::{
    PHYREXIAN_LIFE_FLOOR, can_pay_life, can_pay_spell, cost_of, cost_of_alt, cost_of_x, pay_spell, phyrexian_life,
};
use crate::engine::values::{card_name, hand_proper};
use crate::engine::zones::discard_cards;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::tag::Tag;

pub use crate::impls::gy_casters::{LURRUS, NOCTIS, RONA}; // the card names live with the card code

/// the AI's price for spending Lurrus's once-a-turn permission on a card it could cast later from the hand (PROVISIONAL)
pub const LURRUS_SAVE_PEN: f64 = 0.3;
/// the AI's price for paying 3 life (PROVISIONAL)
pub const NOCTIS_PEN: f64 = 0.45;
/// the AI's price for a finality counter on a permanent that has a dies value (PROVISIONAL), and on one that has none
pub const FINALITY_PEN: f64 = 0.5;
pub const FINALITY_PEN_PLAIN: f64 = 0.1;
/// the AI's price for discarding two cards for Rona (PROVISIONAL)
pub const RONA_PEN: f64 = 1.0;

/// who permits the cast; the permanent is the source of a once-each-turn permission or a life payment
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Lurrus(PermId),
    Noctis(PermId),
    Rona,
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
    if !from_gy(g, p, c) || d.land || !d.perm || !g.player(p).alive {
        return vec![];
    }
    let mut out = vec![];
    // Lurrus: your turn, once each Lurrus, a permanent spell with mana value 2 or less (X counts as chosen)
    if g.active == Some(p) && d.cmc <= 2 {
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
    if d.types.has(Types::ARTIFACT) && can_pay_life(g, p, 3) {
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
    out
}

/// what the cast costs in mana with X = x (x counts once for each {X} in the cost): the engine's price, every tax and
/// reduction included. The pipeline sees a card in the graveyard, so Emet-Selch's reduction is in it
pub fn price(g: &Game, p: PlayerId, c: CardId, x: i32) -> (u32, String) {
    let per = g.db.get(c).xcount as i32;
    cost_of_x(g, p, c, per.saturating_mul(x.max(0)))
}

/// can p pay `gn` and `pips` for casting c (a mana source restricted to this spell counts)
pub fn affordable(g: &mut Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> bool {
    g.pay_for = Some(c);
    let ok = can_pay_spell(g, p, c, gn, pips, false);
    g.pay_for = None;
    ok
}

/// The X the AI casts c with under this way, None when it can't cast it at all: a card with its own choice of X
/// (`CardImpl::auto_x`: Hangarback Walker's one to four) keeps it up to the way's cap, any other X card takes what the mana
/// pays for up to the cap; an {X} permanent with X = 0 is never cast (it would enter with no counters, a 0/0 or a dead
/// Chalice). A card without {X} has X = 0.
pub fn ai_x(g: &Game, p: PlayerId, c: CardId, w: &GyWay) -> Option<i32> {
    let d = g.db.get(c);
    if d.xcount == 0 {
        return Some(0);
    }
    let cap = w.x_cap.unwrap_or(i32::MAX);
    let x = match crate::cardcode::auto_x(g, p, c) {
        Some(Some(x)) => x.min(cap),
        Some(None) => return None,
        None => crate::ai::brain::max_x_upto(g, p, c, d.xcount, false, cap),
    };
    (x > 0).then_some(x)
}

/// the cheapest affordable way for c now (the fewest mana, then the fewest cards, then the least life), for the AI; the
/// price is for the X `ai_x` chooses
pub fn best(g: &mut Game, p: PlayerId, c: CardId) -> Option<GyWay> {
    let mut best: Option<((u32, u32, i32), GyWay)> = None;
    for w in ways(g, p, c) {
        let Some(x) = ai_x(g, p, c, &w) else { continue };
        let (gn, pips) = price(g, p, c, x);
        if !castable(g, p, c, "mgy") || !affordable(g, p, c, gn, &pips) {
            continue;
        }
        let key = (gn + pips.chars().count() as u32, w.discard, w.life);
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
    // (a card with its own AI path, a reanimation spell: `cast_card` has none for it, so it would be an enchantment that does nothing)
    if crate::ai::brain::special(g, c) || !ways(g, p, c).contains(w) || !castable(g, p, c, "mgy") {
        return Ok(false);
    }
    let Some(x) = ai_x(g, p, c, w) else { return Ok(false) };
    let (gn, pips) = price(g, p, c, x);
    // Phyrexian symbols (and K'rrik's {B}) `price` left out of the mana are paid with 2 life each, with the way's own life
    let phy_life = phyrexian_life(g, p, c, &pips);
    if !affordable(g, p, c, gn, &pips) || !can_pay_life(g, p, w.life + phy_life) {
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
    if !pay_spell(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    let db = g.db.clone();
    let d = db.get(c);
    let name = d.name.clone();
    if w.life + phy_life > 0 {
        lose_life(g, p, w.life + phy_life, Some(p), "life", None)?;
    }
    discard_cards(g, p, &discards)?;
    let mut ctx = Ctx { x, ..Ctx::default() };
    if d.tag(Tag::Xtutor) {
        g.last_x = d.xcount.max(1) as i32 * x; // Walking Ballista reads the X mana paid
    }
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
    }
}

/// the card that lets a person cast c from the graveyard, as the page prints it after the name (the first way's)
pub fn permission_name(g: &Game, p: PlayerId, c: CardId) -> &'static str {
    match ways(g, p, c).first().map(|w| w.way) {
        Some(Way::Lurrus(_)) => LURRUS,
        Some(Way::Noctis(_)) => NOCTIS,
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
pub fn flashback_price(g: &Game, p: PlayerId, c: CardId) -> Option<(u32, String)> {
    let d = g.db.get(c);
    let printed = d.tags.str(Tag::Fb).filter(|s| !s.is_empty()).map(|s| {
        let (gn, pips) = parse_cost(s);
        cost_of_alt(g, p, c, gn, &pips)
    });
    // (the mark is `Player::fb_grant`, read for a person and for the AI alike)
    let granted = ((d.instant || d.sorcery) && crate::human::cards::granted_flashback(g, p, c))
        .then(|| cost_of(g, p, c));
    let total = |x: &(u32, String)| x.0 + x.1.chars().count() as u32;
    match (printed, granted) {
        (Some(a), Some(b)) => Some(if total(&b) < total(&a) { b } else { a }),
        (a, b) => a.or(b),
    }
}
