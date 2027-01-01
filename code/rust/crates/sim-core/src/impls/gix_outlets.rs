//! The Gix deck's discard outlets: the cards that discard (or tap) as a cost or an effect, as the cause of a discard
//! event. The payoffs they feed are `discard_engine.rs`.
//!
//! - **Cryptbreaker**: both its abilities are hand-written here. `{1}{B}, {T}, discard a card: a 2/2 Zombie`, and "Tap
//!   three untapped Zombies you control: draw a card and lose 1 life" (no {T} symbol: a summoning-sick Zombie may be tapped,
//!   a changeling is a Zombie). The AI draws at the end of the turn before its own (the Zombies untap), or in its second
//!   main phase, with 3 or more untapped Zombies, life over 10 and a library over 5, tapping tokens and summoning-sick
//!   Zombies first (a person: `human/gix.rs`).
//! - **Zombie Infestation** (`discard two cards: a 2/2 Zombie`) is hand-written for the same reason: the compiled ability
//!   is valued by its token alone, so the AI used it on a hand of good spells. Here the AI discards only cards it is glad
//!   to lose (`outlet_discards`: `is_spare`).
//! - **Smuggler's Copter**: crew 1 (`discard_engine::crew_vehicle`, a 3/3 flier until end of turn), and "whenever this
//!   Vehicle attacks or blocks, you may draw a card, then discard a card": one draw, then ONE `discard_worst` call (one
//!   discard event). A Vehicle never crews to block (limitation L1), so the "blocks" half never happens.
//! - **Bog Witch**: `{B}, {T}, discard a card: add {B}{B}{B}` is a mana ability (no stack): pay {B}, tap, discard (one
//!   event: Bone Miser's {B}{B} lands first), then {B}{B}{B}. It is not a mana source for the planner (no `dork` tag): the
//!   AI uses it as a play in a main phase, when the {B}{B}{B} makes a card or Gix's ability affordable that is not now, and
//!   the card it discards is worth less than what that gets.
//! - **Gix's discard X** (`partials.rs`): `gix_discards` is the cards he discards, after his {4}{B}{B}{B} is paid.
//! - **Bitter Triumph** (`triumph_discard`, "discard a card or pay 3 life"): the AI discards when a discard payoff is out,
//!   or when its life is under 10 (a person chooses in `human.rs`); Bone Shards' choice is `prefer_discard` (`cast.rs`).
//!
//! Every chooser reads `values::hand_proper`, and every discard is one `zones::discard_cards` call.

use super::discard_engine::{crew_vehicle, discard_bonus, discard_bonus_after, engine_on, pick_discards};
use super::t3::{ability, tokens};
use crate::cardcode;
use crate::cards::CardDb;
use crate::engine::cast::discard_worst;
use crate::engine::life::lose_life;
use crate::engine::mana::{can_pay, cost_of, total_mana};
use crate::engine::pool::Kind;
use crate::engine::stack::{ability_run_w, may_window_ask};
use crate::engine::tutors::card_worth;
use crate::engine::values::{hand_proper, has_type, pval};
use crate::engine::zones::{discard_cards, draw};
use crate::flow::Res;
use crate::hooks::{Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};

pub const CRYPTBREAKER: &str = "Cryptbreaker";
pub const COPTER: &str = "Smuggler's Copter";
pub const BOG_WITCH: &str = "Bog Witch";
pub const BITTER_TRIUMPH: &str = "Bitter Triumph";
pub const INFESTATION: &str = "Zombie Infestation";
const GIX: &str = "Gix, Yawgmoth Praetor";
/// the mana Gix's discard ability costs: {4}{B}{B}{B}
pub const GIX_COST: u32 = 7;

// ------------------------------------------------------------------ shared
/// a card worth less than this is cheap enough to discard for nothing (provisional, unmeasured)
pub const CHEAP_WORTH: f64 = 35.0;
/// lands (on the battlefield plus in hand) the AI wants before a land card is spare: `engine/tutors.rs::card_worth` values
/// a land at 25 below this and at 5 from it
const LANDS_WANTED: usize = 7;

/// a land card the AI still needs: it has fewer than `LANDS_WANTED` lands, counted as `card_worth` counts them
fn needed_land(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    g.db.get(c).land && pl.lands.len() + pl.hand.iter().filter(|&&x| g.db.get(x).land).count() < LANDS_WANTED
}

/// the AI may discard `c` (for a Zombie, for Gix's X, in Bog Witch's plan, to Bone Shards): it is not a land it needs,
/// and it is cheap or a discard payoff pays at least what it is worth
pub fn is_spare(g: &Game, p: PlayerId, c: CardId) -> bool {
    is_spare_after(g, p, c, 0)
}

/// `is_spare` when `held` more mana is spent first: a madness card the rest of the mana pays for is not lost (it is
/// cast for its madness cost), so it is spare whatever it is worth
fn is_spare_after(g: &Game, p: PlayerId, c: CardId, held: u32) -> bool {
    let worth = card_worth(g, p, c, false);
    !needed_land(g, p, c)
        && (worth < CHEAP_WORTH
            || discard_bonus_after(g, p, c, held) >= worth
            || super::madness::would_cast(g, p, c, held))
}

/// the mana Cryptbreaker's {1}{B} takes before its discard: a madness card must still be payable after it
const CRYPTBREAKER_COST: u32 = 2;

/// the cards the small outlets discard (Cryptbreaker, Zombie Infestation, Bog Witch): the spare cards of the hand,
/// after `held` more mana is spent on the outlet's own cost
fn outlet_discards(g: &Game, p: PlayerId, held: u32) -> Vec<CardId> {
    hand_proper(g, p).into_iter().filter(|&c| is_spare_after(g, p, c, held)).collect()
}

/// the card the AI would discard to Bog Witch's {B} while it pays for `keep`
pub(crate) fn spare_discard(g: &Game, p: PlayerId, keep: Option<CardId>) -> Option<CardId> {
    let ok: Vec<CardId> = outlet_discards(g, p, 1).into_iter().filter(|&c| Some(c) != keep).collect();
    (!ok.is_empty()).then(|| pick_discards(g, p, &ok, 1)[0])
}

/// the cards Gix's ability discards: the spare cards of the hand, after the {4}{B}{B}{B} is paid, so a madness card is
/// spare only when the mana left pays for it
pub fn gix_discards(g: &Game, p: PlayerId) -> Vec<CardId> {
    hand_proper(g, p).into_iter().filter(|&c| is_spare_after(g, p, c, GIX_COST)).collect()
}

/// a discard payoff is out and some card other than `except` (the spell being cast) is spare: Bone Shards discards
/// instead of sacrificing
pub fn prefer_discard_but(g: &Game, p: PlayerId, except: Option<CardId>) -> bool {
    engine_on(g, p) && hand_proper(g, p).into_iter().any(|c| Some(c) != except && is_spare(g, p, c))
}

/// `prefer_discard_but` with no card set aside
pub fn prefer_discard(g: &Game, p: PlayerId) -> bool {
    prefer_discard_but(g, p, None)
}

/// p's untapped Zombies (a changeling is one; a summoning-sick one counts: tapping them has no {T} symbol)
pub fn zombies(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.tapped && g.is_creature(m) && has_type(g, m, "zombie")
        })
        .collect()
}

// ------------------------------------------------------------------ Cryptbreaker
/// the AI's Cryptbreaker plays: the draw at the end of the turn before its own (utility 2) or in its second main phase
/// (0.8), with 3 untapped Zombies, life over 10 and a library over 5; and a Zombie for {1}{B} and a card it is glad to lose
fn cryptbreaker_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = vec![];
    if g.perm(src).owner != p {
        return Ok(o);
    }
    let pl = g.player(p);
    if post != Some(false)
        && zombies(g, p).len() >= 3
        && pl.life > 10
        && crate::ai::guards::may_draw_keeping(g, p, 1, 6)
    {
        let utility = if post.is_none() { 2.0 } else { 0.8 };
        o.push(ability(utility, "Cryptbreaker (tap three Zombies: draw a card)".into(), src, cryptbreaker_go, 0));
    }
    let x = g.perm(src);
    if !x.tapped
        && x.on_bf
        && !crate::engine::combat::tap_sick(g, src)
        && crate::engine::mana::can_pay_tapping(g, p, &[src], 1, "B")
    {
        if let Some(cs) = spare_cards(g, p, 1, CRYPTBREAKER_COST) {
            let bonus = discard_bonus_after(g, p, cs[0], CRYPTBREAKER_COST);
            let utility = 0.9 + if post.is_none() { 0.3 } else { 0.0 } + (bonus / 100.0).clamp(0.0, 1.0);
            o.push(ability(
                utility,
                "Cryptbreaker ({1}{B}, {T}, discard: a Zombie)".into(),
                src,
                cryptbreaker_token_go,
                0,
            ));
        }
    }
    Ok(o)
}

/// the n cards the AI discards to an outlet's own cost: ones it is glad to lose (`outlet_discards`), the cheapest to lose
/// first; None when there are fewer than n. `held`: the mana the outlet's own cost takes first
fn spare_cards(g: &Game, p: PlayerId, n: usize, held: u32) -> Option<Vec<CardId>> {
    let ok = outlet_discards(g, p, held);
    (ok.len() >= n).then(|| pick_discards(g, p, &ok, n))
}

/// a 2/2 black Zombie, on the stack as an activated ability whose cost (the discard) is paid
fn zombie_ability(g: &mut Game, src: PermId, p: PlayerId, cards: &[CardId]) -> Res<bool> {
    discard_cards(g, p, cards)?; // the cost: one discard event
    ability_run_w(g, p, Some(src), None, "create a 2/2 black Zombie", None, None, 0.0, |g, _| {
        tokens(g, p, 1, 2, 2, "B", &["zombie"]).map(|_| ())
    })?;
    Ok(true)
}

/// `{1}{B}, {T}, discard a card: a 2/2 Zombie` for the AI
fn cryptbreaker_token_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let x = g.perm(src);
    if x.owner != p
        || x.tapped
        || !x.on_bf
        || crate::engine::combat::tap_sick(g, src)
        || cardcode::ability_locked(g, src, p)
        || !can_pay(g, p, 1, "B", false)
    {
        return Ok(false);
    }
    let Some(cs) = spare_cards(g, p, 1, CRYPTBREAKER_COST) else { return Ok(false) };
    if !crate::engine::reserve::pay_tapping(g, p, &[src], 1, "B")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    super::t0_captain::became_tapped(g, src);
    zombie_ability(g, src, p, &cs)
}

/// Cryptbreaker's token ability with the card chosen (a person's): pay {1}{B} before this, then the tap and the discard
pub fn cryptbreaker_token(g: &mut Game, src: PermId, p: PlayerId, card: CardId) -> Res<bool> {
    g.perm_mut(src).tapped = true;
    super::t0_captain::became_tapped(g, src);
    zombie_ability(g, src, p, &[card])
}

// ------------------------------------------------------------------ Zombie Infestation
/// discard two cards: the AI does it for two cards it is glad to lose
fn infestation_options(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p {
        return Ok(vec![]);
    }
    let Some(cs) = spare_cards(g, p, 2, 0) else { return Ok(vec![]) };
    let bonus: f64 = cs.iter().map(|&c| discard_bonus(g, p, c)).sum();
    Ok(vec![ability(
        1.0 + (bonus / 100.0).clamp(0.0, 1.0),
        "Zombie Infestation (discard two cards: a Zombie)".into(),
        src,
        infestation_go,
        0,
    )])
}

fn infestation_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).owner != p || !g.perm(src).on_bf || cardcode::ability_locked(g, src, p) {
        return Ok(false);
    }
    let Some(cs) = spare_cards(g, p, 2, 0) else { return Ok(false) };
    zombie_ability(g, src, p, &cs)
}

/// Zombie Infestation's ability with the two cards chosen (a person's)
pub fn infestation(g: &mut Game, src: PermId, p: PlayerId, cards: &[CardId]) -> Res<bool> {
    zombie_ability(g, src, p, cards)
}

/// the AI's activation: the three Zombies to tap are tokens and summoning-sick ones first, then the least valuable
fn cryptbreaker_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).owner != p || !g.perm(src).on_bf || cardcode::ability_locked(g, src, p) {
        return Ok(false);
    }
    let mut z = zombies(g, p);
    z.sort_by(|&a, &b| {
        let free = |m: PermId| g.perm(m).token || g.perm(m).sick;
        (!free(a), pval(g, a)).partial_cmp(&(!free(b), pval(g, b))).unwrap_or(std::cmp::Ordering::Equal)
    });
    z.truncate(3);
    cryptbreaker_draw(g, src, p, z)
}

/// Cryptbreaker's "tap three untapped Zombies: draw a card, lose 1 life" with the Zombies chosen (the AI's or a person's):
/// they tap as the cost, then the ability goes on the stack. False (nothing tapped) when they are not three untapped Zombies
/// of p's.
pub fn cryptbreaker_draw(g: &mut Game, src: PermId, p: PlayerId, picks: Vec<PermId>) -> Res<bool> {
    let ok = zombies(g, p);
    // three different untapped Zombies of p's
    if picks.len() != 3 || picks.iter().any(|m| !ok.contains(m)) || (1..3).any(|i| picks[..i].contains(&picks[i])) {
        return Ok(false);
    }
    for &m in &picks {
        g.perm_mut(m).tapped = true;
        super::t0_captain::became_tapped(g, m);
    }
    g.bf_ver += 1;
    crate::glog!(g, "  {} taps three Zombies (Cryptbreaker)", g.player(p).name);
    ability_run_w(g, p, Some(src), None, "draw a card, lose 1 life", None, None, 0.0, |g, _| {
        draw(g, p, 1, false)?;
        lose_life(g, p, 1, Some(p), "other", None)
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Smuggler's Copter
/// crew 1: it becomes a 3/3 flying artifact creature until end of turn
fn copter_crew(g: &mut Game, src: Src, p: PlayerId) -> Res {
    crew_vehicle(g, src, p, 1, (3, 3)).map(|_| ())
}

/// whenever it attacks: you may draw a card; if you do, discard a card (one discard event). The AI loots unless its
/// library is down to 5 cards.
fn copter_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if !atk.contains(&src) || g.perm(src).owner != p {
        return Ok(vec![]);
    }
    if !crate::ai::guards::may_draw_keeping(g, p, 1, 6) {
        return Ok(vec![]);
    }
    let prompt = "Smuggler's Copter: draw a card, then discard a card?";
    if may_window_ask(g, p, Some(src), "draw a card, then discard a card", None, prompt)? {
        // "you may draw a card. If you do, discard a card": an empty library, or a draw that was replaced, draws nothing
        let (st, before) = (g.turn_stamp(), g.player(p).draw_n);
        let before = if g.player(p).draw_st == Some(st) { before } else { 0 };
        draw(g, p, 1, false)?;
        let pl = g.player(p);
        if pl.draw_st == Some(st) && pl.draw_n > before {
            discard_worst(g, p, 1)?; // a person picks; one call, one event
        }
    }
    Ok(vec![])
}

// ------------------------------------------------------------------ Bog Witch
/// the cards `e` of the hand a {B}{B}{B} makes affordable (or whose worth the discard is weighed against), with the
/// worth of getting to cast them: the AI's reason to activate the Witch. Colour: the non-black pips need their own sources.
fn witch_plan(g: &Game, p: PlayerId) -> Option<(CardId, f64)> {
    let hand = hand_proper(g, p);
    let now = total_mana(g, p, false);
    let mut best: Option<(CardId, f64)> = None;
    let mut consider = |e: Option<CardId>, worth: f64, enabled: bool| {
        if !enabled {
            return;
        }
        let rest: Vec<CardId> = hand.iter().copied().filter(|&x| Some(x) != e).collect();
        if rest.is_empty() {
            return;
        }
        let v = pick_victim(g, p, &rest);
        let net = worth + discard_bonus(g, p, v) - card_worth(g, p, v, false);
        if net > 25.0 && best.is_none_or(|b| net > b.1) {
            best = Some((v, net));
        }
    };
    for &e in &hand {
        let d = g.db.get(e);
        if d.land {
            continue;
        }
        let cost = cost_of(g, p, e);
        let others: String = cost.pips().chars().filter(|&c| c != 'B').collect();
        let enabled = !can_pay(g, p, cost.generic(), cost.pips(), false)
            && now + 2 >= cost.total()
            && can_pay(g, p, 0, &others, false);
        consider(Some(e), card_worth(g, p, e, false), enabled);
    }
    // Gix's ability, not affordable now, is with the {B}{B}{B}: the cards that stay are what it discards
    let gix = g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && x.owner == p && x.cd.is_some_and(|c| &*g.db.get(c).name == GIX)
    });
    if gix && !can_pay(g, p, 4, "BBB", false) && now + 2 >= 7 {
        let junk = gix_discards(g, p);
        consider(None, 12.0 * junk.len().saturating_sub(1) as f64, junk.len() >= 3);
    }
    best
}

/// the card of `from` the AI discards for the Witch: the one that pays or costs least (`pick_discards`, which weighs the
/// payoffs when one is out)
fn pick_victim(g: &Game, p: PlayerId, from: &[CardId]) -> CardId {
    if engine_on(g, p) {
        return pick_discards(g, p, from, 1)[0];
    }
    from.iter()
        .copied()
        .min_by(|&a, &b| card_worth(g, p, a, false).total_cmp(&card_worth(g, p, b, false)))
        .unwrap_or(from[0])
}

fn witch_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p
        || post.is_none()
        || x.tapped
        || !x.on_bf
        || crate::engine::combat::tap_sick(g, src)
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], 0, "B")
    {
        return Ok(vec![]);
    }
    let Some((victim, net)) = witch_plan(g, p) else { return Ok(vec![]) };
    Ok(vec![ability(1.0 + net / 60.0, "Bog Witch (discard a card: {B}{B}{B})".into(), src, witch_go, victim.0 as i64)])
}

/// `{B}, {T}, discard a card: add {B}{B}{B}`: pay, tap, discard `arg` (or the AI's pick when it left the hand), then the
/// mana. A mana ability: it does not use the stack, so the {B}{B}{B} comes once the discard's own triggers have resolved
/// (Bone Miser's {B}{B} first: the same pool, so nothing is lost by the order).
pub fn witch_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let x = g.perm(src);
    if x.owner != p
        || x.tapped
        || !x.on_bf
        || crate::engine::combat::tap_sick(g, src)
        || cardcode::ability_locked(g, src, p)
    {
        return Ok(false);
    }
    let hand = hand_proper(g, p);
    if hand.is_empty() || !can_pay(g, p, 0, "B", false) {
        return Ok(false);
    }
    let want = CardId(arg as u16);
    let victim = if hand.contains(&want) { want } else { pick_victim(g, p, &hand) };
    let taps = crate::engine::reserve::Held { perms: vec![src], ..Default::default() }; // {T}: the Witch pays none of it
    if !crate::engine::reserve::holding(g, p, taps, |g| {
        crate::engine::reserve::pay_keeping_cards(g, p, 0, "B", &[victim])
    })? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    super::t0_captain::became_tapped(g, src);
    crate::glog!(g, "  {} activates Bog Witch: discards {}", g.player(p).name, g.db.get(victim).name);
    discard_cards(g, p, &[victim])?;
    witch_mana(g, p);
    Ok(true)
}

/// the {B}{B}{B} of Bog Witch, into the mana pool
pub fn witch_mana(g: &mut Game, p: PlayerId) {
    g.player_mut(p).mana.add(Kind::B, 3);
    crate::glog!(g, "    {} adds {{B}}{{B}}{{B}}", g.player(p).name);
}

// ------------------------------------------------------------------ Bitter Triumph
/// "As an additional cost to cast this spell, discard a card or pay 3 life" for the AI, once its mana is paid: it discards
/// when a discard payoff is out or its life is under 10, and a card other
/// than the spell is in the hand; otherwise it pays the life. Both choices are paid by the shared cost path.
pub fn triumph_discard(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    crate::engine::cast::additional_cost_ctx(g, p, c, false, ctx)?;
    Ok(())
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, CRYPTBREAKER)?.options = Some(cryptbreaker_options);
    r.card(db, INFESTATION)?.options = Some(infestation_options);
    let c = r.card(db, COPTER)?;
    c.crew = Some(copter_crew);
    super::partials::at_once(c, Event::Crew, true);
    c.attack = Some(copter_attack);
    r.card(db, BOG_WITCH)?.options = Some(witch_options);
    Ok(())
}
