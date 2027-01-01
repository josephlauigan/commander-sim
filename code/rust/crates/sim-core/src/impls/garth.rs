//! Garth One-Eye (JD's `scion` deck). Oracle: "{T}: Choose a card name that hasn't been chosen from among
//! Disenchant, Braingeyser, Terror, Shivan Dragon, Regrowth, and Black Lotus. Create a copy of the card with the chosen
//! name. You may cast the copy. (You still pay its costs.)"
//!
//! - The names chosen are kept on the Garth permanent (`DataKey::Garth`, a bit for each name), so a Garth that left
//!   the battlefield and came back (a new permanent) can choose all six again.
//! - The copy is not free: its mana cost is paid through `cost_of` (The Ur-Dragon's eminence takes {1} off Shivan
//!   Dragon) and it is cast with `cast_card` from the zone "copy": a real cast (cast triggers, counterspells, the
//!   stack), no card moves, and a permanent copy enters as a token. A copy that is countered or never cast ceases to
//!   exist. The sorcery-speed names (Braingeyser, Shivan Dragon, Regrowth, Black Lotus) are only offered in a main
//!   phase; Disenchant and Terror also at the end of the turn before Garth's controller's (the instant-speed window).
//! - Black Lotus is only ever a copy: a token artifact that taps for three mana of one colour and is sacrificed
//!   (`rules::petal_sac`).
//! - AI (`options`): Garth is tapped only for a copy that can be cast and used now. Terror / Disenchant: an opposing
//!   target worth removing; Shivan Dragon: the mana is there; Regrowth: a graveyard card worth having; Braingeyser:
//!   X of at least 3 with the spare mana; Black Lotus: when its three mana make a spell castable this turn (else the
//!   last resort). The AI's Braingeyser targets its caster, or an opponent it can deck (more cards than their library
//!   holds).

use crate::cards::CardDb;
use crate::engine::cast::{cast_card, castable};
use crate::engine::mana::{can_pay_price, cost_of, cost_of_x, total_mana};
use crate::engine::removal::legal_targets;
use crate::engine::stack::ability_window;
use crate::engine::values::card_name;
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::tag::Tag;

pub const GARTH: &str = "Garth One-Eye";
pub const LOTUS: &str = "Black Lotus";

/// the six names, in the bit order of `DataKey::Garth`
pub const NAMES: [&str; 6] = ["Disenchant", "Braingeyser", "Terror", "Shivan Dragon", "Regrowth", LOTUS];
const DISENCHANT: usize = 0;
const BRAINGEYSER: usize = 1;
const TERROR: usize = 2;
const SHIVAN: usize = 3;
const REGROWTH: usize = 4;
const BLACK_LOTUS: usize = 5;

/// Braingeyser draws at most this many (and never leaves fewer than eight cards in the library)
const MAX_X: u32 = 8;

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

/// has this Garth chosen name `i` already
pub fn chosen(g: &Game, garth: PermId, i: usize) -> bool {
    g.perm(garth).data.int(DataKey::Garth) & (1 << i) != 0
}

/// the names this Garth may still choose
pub fn unchosen(g: &Game, garth: PermId) -> Vec<usize> {
    (0..NAMES.len()).filter(|&i| !chosen(g, garth, i)).collect()
}

/// can Garth's {T} be paid now (untapped, no summoning sickness unless it has haste)
fn can_tap(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    live(g, m) && !x.tapped && (!x.sick || crate::dsl::has_kw(g, m, "haste"))
}

fn card_of(g: &Game, i: usize) -> Option<CardId> {
    g.db.id(NAMES[i])
}

/// the mana p needs for card c as cost_of reads it, plus `x` more generic
fn affordable(g: &Game, p: PlayerId, c: CardId, x: u32) -> bool {
    let (gn, pips) = cost_of_x(g, p, c, x as i32).parts(); // the X is part of the generic cost: a reducer applies to it
    can_pay_price(g, p, c, gn, &pips, false)
}

// ================================================================== the ability
/// A plan for one name: the copy's card, the target or X it is cast with. `arg` packs the name (low 8 bits) and the
/// target (a permanent id) or X above them.
fn pack(i: usize, extra: u32) -> i64 {
    i as i64 | (extra as i64) << 8
}

fn unpack(arg: i64) -> (usize, u32) {
    ((arg & 0xff) as usize, (arg >> 8) as u32)
}

/// Garth's ability with name `i`: validates the plan again (the state may differ from when the option was made) and
/// returns what the copy is cast with: (card, target, X).
fn plan_for(g: &Game, p: PlayerId, i: usize, extra: u32) -> Option<(CardId, Option<PermId>, u32)> {
    let c = card_of(g, i)?;

    match i {
        TERROR | DISENCHANT => {
            let t = PermId(extra);
            let d = g.db.get(c);
            let kind = d.tags.str(Tag::Rem)?;
            let legal = legal_targets(g, p, kind, d.tags.str(Tag::Tgt)?, false, Some(c));
            (legal.contains(&t) && affordable(g, p, c, 0)).then_some((c, Some(t), 0))
        }
        // (the low half of `extra` is X, the high half the seat after the opponent it draws for, 0: its caster)
        BRAINGEYSER => {
            let x = extra & 0xffff;
            (x >= 1 && affordable(g, p, c, x)).then_some((c, None, x))
        }
        REGROWTH => (!g.player(p).gy.is_empty() && affordable(g, p, c, 0)).then_some((c, None, 0)),
        _ => affordable(g, p, c, 0).then_some((c, None, 0)),
    }
}

/// may the copy `c` still be cast at `t`
fn still_takes(g: &Game, p: PlayerId, c: CardId, t: PermId) -> bool {
    let d = g.db.get(c);
    let (Some(kind), Some(tgt)) = (d.tags.str(Tag::Rem), d.tags.str(Tag::Tgt)) else { return false };
    legal_targets(g, p, kind, tgt, false, Some(c)).contains(&t)
}

/// {T}: choose a name, create the copy, cast it (paying its costs). False if it can't be done now (Garth stays untapped).
fn garth_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (i, extra) = unpack(arg);
    if i >= NAMES.len() || !can_tap(g, src) || g.perm(src).owner != p || chosen(g, src, i) {
        return Ok(false);
    }
    let Some((c, target, x)) = plan_for(g, p, i, extra) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    let mask = g.perm(src).data.int(DataKey::Garth) | (1 << i);
    g.perm_mut(src).data.set(DataKey::Garth, Val::Int(mask));
    crate::glog!(g, "  {} chooses {}: a copy of it", g.perm(src).name, NAMES[i]);
    // (the ability targets nothing: the target is the copy's, taken as the copy is cast)
    if !ability_window(g, p, Some(src), &format!("create a copy of {}", NAMES[i]), None, None)? {
        return Ok(true); // countered: no copy
    }
    // (a target lost while the ability waited: the copy, made now, takes one that is legal now)
    let target = match target {
        Some(t) if !still_takes(g, p, c, t) => match best_target(g, p, c) {
            Some((now, _)) => Some(now),
            None => return Ok(true), // nothing it may target: the copy is not cast
        },
        t => t,
    };
    let face = (i == BRAINGEYSER && extra >> 16 > 0).then(|| PlayerId((extra >> 16) as u8 - 1));
    cast_copy_at(g, p, c, target, face, x)?;
    Ok(true)
}

/// "You may cast the copy": pay its costs (and X) and cast it. If it can't be cast, or its target is gone, it
/// ceases to exist. Whatever happens to the copy, no card moves.
pub fn cast_copy(g: &mut Game, p: PlayerId, c: CardId, target: Option<PermId>, x: u32) -> Res<bool> {
    cast_copy_at(g, p, c, target, None, x)
}

/// `cast_copy` with a player target too (a person's Braingeyser: "target player draws X cards")
pub fn cast_copy_at(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    target: Option<PermId>,
    face: Option<PlayerId>,
    x: u32,
) -> Res<bool> {
    // (the copy is cast as the ability resolves: not past an opponent's Teferi, Time Raveler)
    if g.over || !g.player(p).alive || !crate::impls::line_check::instant_speed_ok(g, p) || !castable(g, p, c, "copy") {
        return Ok(false);
    }
    if target.is_some_and(|t| !g.perm(t).on_bf) {
        return Ok(false);
    }
    if !crate::ai::brain::pay_x(g, p, c, x as i32, 1, false)? {
        return Ok(false);
    }
    let ctx = Ctx { target, face, x: x as i32, ..Ctx::default() };
    cast_card(g, p, c, "copy", ctx)
}

// ================================================================== the AI
/// the opposing permanent worth the most to remove with `c` (Terror, Disenchant), and its value
fn best_target(g: &Game, p: PlayerId, c: CardId) -> Option<(PermId, f64)> {
    let d = g.db.get(c);
    let legal = legal_targets(g, p, d.tags.str(Tag::Rem)?, d.tags.str(Tag::Tgt)?, false, Some(c));
    let best = crate::engine::zones::max_by(&legal, |m| crate::ai::values::pval_for(g, p, m))?;
    Some((best, crate::ai::values::pval_for(g, p, best)))
}

/// the most X Braingeyser can be cast for with the mana p has (UU paid too), at most MAX_X and what the library lets
fn braingeyser_x(g: &Game, p: PlayerId, c: CardId) -> u32 {
    let room = (g.player(p).library.len() as u32).saturating_sub(8).min(MAX_X);
    (crate::ai::brain::max_x(g, p, c, 1, false) as u32).min(room) // `cost_of_x`: a reducer applies to the generic part with X
}

/// an opponent Braingeyser would deck (a draw from an empty library, CR 704.5b), and the X it takes: the smallest such
/// library p can pay for
fn braingeyser_kill(g: &Game, p: PlayerId, c: CardId) -> Option<(PlayerId, u32)> {
    let most = crate::ai::brain::max_x(g, p, c, 1, false) as u32;
    let cols = g.db.get(c).colors;
    g.opps(p)
        .filter(|&q| !g.player(q).ring_prot && !crate::engine::values::player_hexproof_from(g, q, cols))
        // (Narset, Spirit of the Labyrinth, Notion Thief: the X cards are not drawn)
        .filter(|&q| crate::impls::combos::draws_freely(g, q))
        .map(|q| (q, g.player(q).library.len() as u32 + 1))
        .filter(|x| x.1 <= most)
        .min_by_key(|x| x.1)
}

/// would Black Lotus's three mana make a spell castable that is not castable now (a card in hand or the commander)
fn lotus_enables(g: &Game, p: PlayerId) -> bool {
    let have = total_mana(g, p, false);
    let pl = g.player(p);
    let cands = pl.hand.iter().copied().filter(|&c| !g.db.get(c).land).chain(pl.cmds_in_zone());
    cands.into_iter().any(|c| {
        let cost = cost_of(g, p, c);
        let need = cost.total();
        need > have && need <= have + 3 && castable(g, p, c, "hand")
    })
}

/// The AI's use of Garth. `post` None is the end-of-turn window (instants only); a main phase also gets the sorcery-
/// speed names. Only a copy that can be cast now and is worth casting is offered, so Garth is never tapped for nothing.
fn options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !can_tap(g, src) || crate::human::is_human(g, p) || !crate::impls::line_check::instant_speed_ok(g, p) {
        return Ok(vec![]);
    }
    let sorcery_ok = post.is_some() && g.stack.is_empty();
    let mut out = vec![];
    let s = crate::ai::brain::Situation::new(g, p);
    for i in unchosen(g, src) {
        let Some(c) = card_of(g, i) else { continue };
        let timing_ok = sorcery_ok || matches!(i, TERROR | DISENCHANT);
        if !timing_ok || !castable(g, p, c, "copy") {
            continue;
        }
        let opt = |utility: f64, what: String, extra: u32| Opt {
            utility,
            label: format!("Garth One-Eye: {what}"),
            act: Some(Action::Ability { src, f: garth_go, arg: pack(i, extra) }),
        };
        match i {
            TERROR | DISENCHANT => {
                let Some((t, v)) = best_target(g, p, c) else { continue };
                let worth = if i == TERROR { 2.5 } else { 2.0 };
                if v < worth || !affordable(g, p, c, 0) {
                    continue;
                }
                // a free removal spell: worth the target, a little more than a card from the hand
                out.push(opt(v - 1.5, format!("{} ({})", NAMES[i], g.perm(t).name), t.0));
            }
            BRAINGEYSER => {
                if let Some((q, x)) = braingeyser_kill(g, p, c) {
                    let extra = x | (u32::from(q.0) + 1) << 16;
                    out.push(opt(20.0, format!("Braingeyser for {x} at {}", g.player(q).name), extra));
                    continue;
                }
                let x = braingeyser_x(g, p, c);
                if x >= 3 {
                    out.push(opt(2.0 + 0.4 * x as f64, format!("Braingeyser for {x}"), x));
                }
            }
            SHIVAN => {
                if !affordable(g, p, c, 0) {
                    continue;
                }
                let u = crate::ai::brain::card_utility(g, p, &s, c).unwrap_or(3.0);
                out.push(opt(u.max(3.0) + 1.0, "Shivan Dragon".into(), 0));
            }
            REGROWTH => {
                if !affordable(g, p, c, 0) {
                    continue;
                }
                // the card the compiled "regrow" returns: the best by (bomb, mana value)
                let pick = g.player(p).gy.iter().copied().max_by_key(|&x| (g.db.get(x).bomb, g.db.get(x).cmc));
                if let Some(x) = pick.filter(|&x| {
                    let d = g.db.get(x);
                    !d.land && (d.bomb >= 3 || d.cmc >= 3)
                }) {
                    let d = g.db.get(x);
                    out.push(opt(2.0 + 0.4 * d.cmc.min(6) as f64, format!("Regrowth ({})", d.name), 0));
                }
            }
            BLACK_LOTUS => {
                // Black Lotus: a token that taps for three mana of one colour (and goes). Costs nothing to make; it
                // is worth the most when it lets a spell be cast this turn
                out.push(opt(if lotus_enables(g, p) { 6.0 } else { 0.5 }, "Black Lotus".into(), 0));
            }
            _ => {}
        }
    }
    // (as `garth_go` asks: the copy is paid for, taxes included)
    out.retain(|o| match o.act {
        Some(Action::Ability { arg, .. }) => {
            let (i, extra) = unpack(arg);
            plan_for(g, p, i, extra).is_some()
        }
        _ => true,
    });
    Ok(out)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, GARTH)?.options = Some(options);
    r.card(db, LOTUS)?.on_tap_perm = Some(super::rules::petal_sac);
    Ok(())
}

/// the Garth permanents p controls
pub fn garths(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && card_name(g, m) == Some(GARTH)).collect()
}

/// Garth's ability with name `NAMES[i]` (a target's permanent id, or Braingeyser's X, as `extra`), as the AI's option
/// runs it; false if it can't be done now and Garth stays untapped. For tests and card code that activates it.
pub fn activate(g: &mut Game, garth: PermId, p: PlayerId, i: usize, extra: u32) -> Res<bool> {
    garth_go(g, garth, p, pack(i, extra))
}
