//! The sheoldred deck (decklists/JD/sheoldred_drain.md): mono-black drain around Sheoldred, the Apocalypse. Its
//! card code (its AI, deleted on 2026-11-01, is the generic policy and `data/plans/sheoldred.toml`); the brief is
//! rust/agents/archive/sheoldred-cards.md, the verdicts are in data/card_overrides.toml and the tests are
//! tests/cards_sheoldred.rs.
//!
//! Several cards here came with the retired candidate decks (glissa, gix, yawgmoth), whose card code was deleted while
//! their `Full` verdicts stayed in the overrides; they are modeled here again, keyed by card name.

use crate::ai::plan_data::plays;
use crate::cards::Colors;
use crate::cards::{CardDb, Types};
use crate::engine::cast::{cast_card, castable, discard_worst};
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::{gain, lose_life};
use crate::engine::mana::{
    can_pay, can_pay_price, can_pay_spell, cost_of, cost_of_x, pay, pay_spell, phyrexian_life, total_mana_spell,
};
use crate::engine::pool::Kind;
use crate::engine::removal::{apply_removal, legal_targets};
use crate::engine::repl;
use crate::engine::stack::{ability_run, may_window, may_window_ask, target_window, trigger_window};
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::values::{epow, etgh, may_target_player, pval, untargetable};
use crate::engine::zones::{
    Enter, Zone, discard_cards, draw, enter, exile_perm, land_to_hand, leave, make_artifact_tokens, max_by, min_by,
    returns_left, to_zone_card,
};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Sacrificed, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Perm, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

use super::bites::crime;
pub use super::bites::gained_life;
use super::lands::{can_pay_without, pay_without};

// ------------------------------------------------------------------ helpers
fn name_of(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn human(g: &Game, p: PlayerId) -> bool {
    crate::human::is_human(g, p)
}

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn on_bf(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn live_creature(g: &Game, m: PermId) -> bool {
    on_bf(g, m) && g.is_creature(m)
}

fn is_walker(g: &Game, m: PermId) -> bool {
    g.perm(m).loyalty.is_some()
}

fn affordable(g: &Game, p: PlayerId, c: CardId) -> bool {
    let (cg, cp) = cost_of(g, p, c);
    can_pay_price(g, p, c, cg, &cp, false) && castable(g, p, c, "hand")
}

fn zero_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

fn plus_counter(g: &mut Game, m: PermId, n: i32) {
    repl::put_plus(g, m, n);
}

fn flipped(g: &Game, m: PermId) -> bool {
    g.perm(m).data.truthy(DataKey::Flipped)
}

fn my_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect()
}

fn opp_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased)
        .collect()
}

fn gy_creatures(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect()
}

pub(crate) fn selfpt_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.selfpt = true;
    }
    Ok(())
}

pub(crate) fn selfpt_as(g: &mut Game, _p: PlayerId, _m: PermId) -> Res {
    g.selfpt = true;
    Ok(())
}

/// p's Sheoldred, the Apocalypse is out
pub fn sheoldred_out(g: &Game, p: PlayerId) -> bool {
    crate::engine::values::has(g, p, Tag::SheoA)
}

// ------------------------------------------------------------------ Melancholic Poet (repartee)
/// the spell being cast is an instant or sorcery of p's that targets a creature
fn repartee(g: &Game, src: Src, caster: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if caster != owner(g, src) || !on_bf(g, src) || !(d.instant || d.sorcery) {
        return false;
    }
    let Some((cc, ctx, _)) = &g.cur_cast else { return false };
    *cc == c && [ctx.target, ctx.host].into_iter().flatten().any(|t| live_creature(g, t))
}

/// Melancholic Poet: repartee, each opponent loses 1 life and you gain 1
fn poet_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if repartee(g, src, caster, c) && trigger_window(g, caster, Some(src), "repartee: drain 1", None)? {
        for o in g.opps(caster).collect::<Vec<_>>() {
            lose_life(g, o, 1, Some(caster), "drain", None)?;
        }
        gain(g, caster, 1)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Cost of Brilliance
/// Cost of Brilliance: the AI draws two (and loses 2 life) itself and puts the counter on its best creature
fn cost_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let q = ctx.face.unwrap_or(p);
    // two targets: a player who is dead or no longer targetable (hexproof) gets nothing (never redirected to the caster),
    // and the counter still goes on its creature, as a spell resolves for the targets that are still legal
    if player_target_ok(g, p, c, q) {
        draw(g, q, 2, false)?;
        lose_life(g, q, 2, Some(p), "other", None)?;
    }
    // a creature that was named and is gone is not replaced by another one; the best creature only stands in when none was named
    let host = match ctx.host {
        Some(m) => Some(m).filter(|&m| live_creature(g, m)),
        None => best_creature(g, p),
    };
    if let Some(m) = host {
        plus_counter(g, m, 1);
    }
    Ok("gy")
}

fn best_creature(g: &Game, p: PlayerId) -> Option<PermId> {
    let cs: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| live_creature(g, m)).collect();
    max_by(&cs, |m| pval(g, m))
}

/// with Sheoldred out, the opponent a draw spell should hand cards to: the lowest life total (the drain can kill
/// them first), who has cards left to draw. With a spell (`spell`), not one it can't target (hexproof from its colour)
fn drain_target(g: &Game, p: PlayerId, spell: Option<CardId>, cards: usize) -> Option<PlayerId> {
    if !sheoldred_out(g, p) {
        return None;
    }
    let opps: Vec<PlayerId> = g
        .opps(p)
        .filter(|&q| {
            g.player(q).alive
                && g.player(q).library.len() > cards
                && spell.is_none_or(|c| player_target_ok(g, p, c, q))
                && crate::engine::choice::player_legal(g, p, q, &|_, _| true)
        })
        .collect();
    crate::engine::life::lowest_face(g, &opps)
}

fn cost_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if human(g, p) || post.is_none() || g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    let host = best_creature(g, p);
    if let Some(q) = drain_target(g, p, Some(c), 2) {
        // each card they draw costs them 2 life, and the spell 2 more: six in all
        let u = 5.0
            + if crate::engine::life::would_die(g, q, 6) { 3.0 } else { 0.0 }
            + if host.is_some() { 0.3 } else { 0.0 };
        return Ok(vec![Opt {
            utility: u,
            label: format!("Cost of Brilliance ({} draws two)", g.player(q).name),
            act: Some(Action::Plan { f: cost_plan, arg: c.0 as i64 | (((q.0 as i64) + 1) << 16) }),
        }]);
    }
    let pl = g.player(p);
    if pl.life <= 6 || !crate::ai::guards::may_draw_keeping(g, p, 2, 6) {
        return Ok(vec![]);
    }
    let mut u = 3.2 + if pl.hand.len() <= 2 { 1.2 } else { 0.0 } - if pl.life < 12 { 1.0 } else { 0.0 };
    if pl.hand.len() >= 6 {
        u -= 1.5;
    }
    u += if host.is_some() { 0.3 } else { 0.0 };
    Ok(vec![Opt {
        utility: u,
        label: "Cost of Brilliance (draw two)".into(),
        act: Some(Action::Plan { f: cost_plan, arg: c.0 as i64 }),
    }])
}

fn cost_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId((arg & 0xffff) as u16);
    let face = match arg >> 16 {
        0 => p,
        k => PlayerId((k - 1) as u8),
    };
    // a plan made earlier: a target that died or became untargetable since is rejected before anything is paid
    if !player_target_ok(g, p, c, face) {
        return Ok(false);
    }
    let host = best_creature(g, p);
    crate::ai::brain::do_cast_with(g, p, c, None, Ctx { face: Some(face), host, ..Ctx::default() })
}

// ------------------------------------------------------------------ Foolish Fate
/// Foolish Fate: destroy target creature; infusion: if you gained life this turn, its controller loses 3 life
fn fate_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| on_bf(g, t)) else { return Ok("gy") };
    let ctrl = owner(g, t);
    let infused = gained_life(g, p);
    apply_removal(g, Some(p), t, "destroy", Some(c))?;
    if infused {
        lose_life(g, ctrl, 3, Some(p), "other", None)?;
    }
    Ok("gy")
}

// ------------------------------------------------------------------ Vona's Hunger
/// Vona's Hunger: ascend (the city's blessing with ten or more permanents as it resolves: no other ascend card in
/// these lists, so the check at resolution is exact), then each opponent sacrifices a creature, or with the blessing
/// half the creatures they control, rounded up
fn vona_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let city = g.player(p).perms.len() + g.player(p).lands.len() >= 10;
    if city {
        crate::glog!(g, "    {} has the city's blessing", pname(g, p));
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        let n = if city {
            let cr = g.player(q).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count();
            cr.div_ceil(2).max(1)
        } else {
            1
        };
        for i in 0..n {
            crate::engine::zones::edict_nth(g, q, false, i + 1, n)?;
        }
    }
    Ok("gy")
}

// ------------------------------------------------------------------ Canyon Crawler
/// Canyon Crawler: a Food token as it enters
fn crawler_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src && trigger_window(g, owner(g, src), Some(src), "a Food token", None)? {
        make_artifact_tokens(g, owner(g, src), "Food", 1)?;
    }
    let _ = p;
    Ok(())
}

/// swampcycling {2}: when the hand needs lands, discard it and fetch a Swamp
fn crawler_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    let act = Some(Action::Use { how: crate::hooks::CardUse::Ability, f: crawler_cycle, arg: c.0 as i64 });
    if human(g, p) {
        return Ok(vec![Opt { utility: 0.0, label: "Swampcycling {2}: search for a Swamp".into(), act }]);
    }
    if post == Some(true) {
        return Ok(vec![]);
    }
    let pl = g.player(p);
    let lands = pl.lands.len() + pl.hand.iter().filter(|&&x| g.db.get(x).land).count();
    if !pl.library.iter().any(|&x| name_of(g, x) == "Swamp") || lands >= 7 {
        return Ok(vec![]);
    }
    let hand_lands = pl.hand.iter().filter(|&&x| g.db.get(x).land).count();
    let u = if lands <= 4 && hand_lands == 0 {
        4.5
    } else if lands <= 5 && hand_lands == 0 {
        2.5
    } else {
        return Ok(vec![]);
    };
    Ok(vec![Opt { utility: u, label: "Canyon Crawler (swampcycling)".into(), act }])
}

fn crawler_cycle(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !crate::engine::mana::pay(g, p, 2, "", false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} swampcycles Canyon Crawler", g.player(p).name);
    discard_cards(g, p, &[c])?;
    let found = if human(g, p) {
        let cs: Vec<CardId> =
            crate::engine::zones::searchable(g, p).into_iter().filter(|&x| g.db.get(x).has_subtype("swamp")).collect();
        crate::human::gaps_t2::pick_card(g, p, &cs, "Swampcycling: search for which Swamp?", Some("none"))?
    } else {
        crate::engine::zones::searchable(g, p).into_iter().rev().find(|&x| name_of(g, x) == "Swamp")
    };
    if let Some(s) = found.filter(|&s| crate::engine::zones::take_found(g, p, s)) {
        g.player_mut(p).hand.push(s);
        crate::glog!(g, "    {} reveals {}", g.player(p).name, name_of(g, s));
    }
    shuffle_library(g, p);
    Ok(true)
}

// ------------------------------------------------------------------ Mabel, Vault Plunderer, Seymour, Bugenhagen
/// Mabel, Bitter Recluse: remove up to three counters from another target creature or planeswalker: +1/+1 counters
/// off the best opposing creature, -1/-1 counters off one of mine, loyalty off an opposing planeswalker
fn mabel_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let p = owner(g, src);
    let mut best: Option<(f64, PermId)> = None;
    let consider = |v: f64, t: PermId, best: &mut Option<(f64, PermId)>| {
        if v >= 1.0 && best.is_none_or(|b| v > b.0) {
            *best = Some((v, t));
        }
    };
    for q in g.players.iter().filter(|x| x.alive).map(|x| x.id).collect::<Vec<_>>() {
        for &t in &g.player(q).perms {
            if t == src || !on_bf(g, t) || (q != p && untargetable(g, t)) {
                continue;
            }
            if q != p && is_walker(g, t) {
                consider(g.perm(t).loyalty.unwrap_or(0).min(3) as f64, t, &mut best);
            } else if q != p && g.is_creature(t) && g.perm(t).plus > 0 {
                consider(g.perm(t).plus.min(3) as f64 * (1.0 + pval(g, t) / 8.0), t, &mut best);
            } else if q == p && g.is_creature(t) && g.perm(t).plus < 0 {
                consider((-g.perm(t).plus).min(3) as f64, t, &mut best);
            }
        }
    }
    let Some((_, t)) = best else { return Ok(()) };
    if !trigger_window(g, p, Some(src), "remove up to three counters from another target", Some(3.0))? || !on_bf(g, t) {
        return Ok(());
    }
    if owner(g, t) != p {
        crime(g, p)?;
    }
    if is_walker(g, t) {
        let l = g.perm(t).loyalty.unwrap_or(0) - 3;
        g.perm_mut(t).loyalty = Some(l);
        if l <= 0 {
            let o = owner(g, t);
            leave(g, t)?;
            to_zone_card(g, t, Zone::Gy);
            let nm = g.perm(t).name;
            *g.player_mut(o).lost_names.entry(nm).or_insert(0) += 1;
        }
    } else {
        let x = g.perm_mut(t);
        x.plus = if x.plus > 0 { x.plus - x.plus.min(3) } else { x.plus + (-x.plus).min(3) };
    }
    Ok(())
}

/// Vault Plunderer: target player draws a card and loses 1 life (you, unless you are nearly dead; the opponent with the
/// lowest life while Sheoldred is out)
fn plunderer_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let p = owner(g, src);
    if crate::human::is_human(g, p) {
        // the person names the player after the trigger's window (the engine's probe run stops at the first window:
        // asking before it asked twice)
        if trigger_window(g, p, Some(src), "target player draws a card and loses 1 life", Some(3.0))? {
            let Some(target) = crate::human::specs::ask_player(g, p, "Vault Plunderer")? else { return Ok(()) };
            if target != p {
                crime(g, p)?;
            }
            draw(g, target, 1, false)?;
            lose_life(g, target, 1, Some(p), "other", None)?;
        }
        return Ok(());
    }
    let target = if let Some(q) = drain_target(g, p, None, 1) {
        q // Sheoldred is out: an opponent draws and loses 3 in all
    } else if g.player(p).life > 3
        && crate::ai::guards::may_draw_keeping(g, p, 1, 3)
        && may_target_player(g, p, p, Colors::NONE)
    {
        p
    } else if let Some(q) = crate::engine::life::lowest_face(g, &crate::engine::choice::target_opps(g, p)) {
        q
    } else {
        return Ok(());
    };
    if trigger_window(g, p, Some(src), "target player draws a card and loses 1 life", Some(3.0))? {
        if target != p {
            crime(g, p)?;
        }
        draw(g, target, 1, false)?;
        lose_life(g, target, 1, Some(p), "other", None)?;
    }
    Ok(())
}

/// Seymour Flux: at the beginning of your upkeep, you may pay 1 life: draw a card and a +1/+1 counter on it
fn seymour_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let human = crate::human::is_human(g, p); // a person decides for themselves whether it is worth the life
    if p != owner(g, src)
        || (!human && (g.player(p).life <= 8 || !crate::ai::guards::may_draw_keeping(g, p, 1, 3)))
        || !crate::engine::mana::can_pay_life(g, p, 1)
    {
        return Ok(());
    }
    if may_window_ask(
        g,
        p,
        Some(src),
        "pay 1 life: draw a card and a +1/+1 counter",
        Some(4.0),
        "Seymour Flux: pay 1 life to draw a card and put a +1/+1 counter on it?",
    )? && on_bf(g, src)
    {
        lose_life(g, p, 1, Some(p), "other", None)?;
        draw(g, p, 1, false)?;
        plus_counter(g, src, 1);
    }
    Ok(())
}

// ------------------------------------------------------------------ Al Bhed Salvagers
/// a creature or artifact (a permanent that has just left the battlefield keeps its card)
fn creature_or_artifact(g: &Game, m: PermId) -> bool {
    g.is_creature(m) || crate::engine::values::ptypes(g, m).has(Types::ARTIFACT)
}

// ------------------------------------------------------------------ Al Bhed Salvagers
/// the weakest opponent (lowest life, the first of equals)
fn weakest_opp(g: &Game, p: PlayerId) -> Option<PlayerId> {
    crate::engine::life::lowest_face(g, &crate::engine::choice::target_opps(g, p))
}

fn salvagers_drain(g: &mut Game, src: Src) -> Res {
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "drain 1", None)? {
        return Ok(());
    }
    // practice mode: "target opponent" is the person's pick, not the weakest (asked after the window: the engine
    // probes a trigger up to its first window, and a question before it would be asked twice)
    let picked = if human(g, o) {
        crate::human::gaps_t2::pick_opponent(g, o, "Al Bhed Salvagers", crate::cards::Colors::from_letters("B"))?
    } else {
        None
    };
    if let Some(q) = picked.or_else(|| weakest_opp(g, o)).filter(|&q| g.player(q).alive) {
        lose_life(g, q, 1, Some(o), "drain", Some(false))?;
        gain(g, o, 1)?;
    }
    Ok(())
}

/// another creature or artifact you control dies
fn salvagers_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if m != src && owner(g, m) == owner(g, src) && creature_or_artifact(g, m) {
        salvagers_drain(g, src)?;
    }
    Ok(())
}

/// the Salvagers themselves die
fn salvagers_self(g: &mut Game, src: Src, _m: PermId, _cause: Sym) -> Res {
    salvagers_drain(g, src)
}

/// a Clue, Treasure, Food or Blood token of its controller is sacrificed
fn salvagers_token(g: &mut Game, src: Src, p: PlayerId, what: Sacrificed) -> Res {
    if p == owner(g, src) && matches!(what, Sacrificed::Token(_)) && on_bf(g, src) {
        salvagers_drain(g, src)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Necrosquito
fn oil(g: &Game, m: PermId) -> i32 {
    g.perm(m).data.int(DataKey::Oil) as i32
}

/// as it enters (before the state check sees a 0/0): two oil counters, and the size rule on
fn necro_as_enters(g: &mut Game, _p: PlayerId, m: PermId) -> Res {
    g.selfpt = true;
    g.perm_mut(m).data.set(DataKey::Oil, Val::Int(2));
    Ok(())
}

fn necro_oil(g: &mut Game, src: Src) -> Res {
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "put an oil counter on it", Some(1.0))? && on_bf(g, src) {
        let n = oil(g, src) + 1;
        g.perm_mut(src).data.set(DataKey::Oil, Val::Int(n as i64));
    }
    Ok(())
}

fn necro_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if m != src && owner(g, m) == owner(g, src) && creature_or_artifact(g, m) {
        necro_oil(g, src)?;
    }
    Ok(())
}

fn necro_token(g: &mut Game, src: Src, p: PlayerId, what: Sacrificed) -> Res {
    if p == owner(g, src) && matches!(what, Sacrificed::Token(_)) && on_bf(g, src) {
        necro_oil(g, src)?;
    }
    Ok(())
}

fn necro_pt(g: &Game, _p: PlayerId, m: PermId) -> (i32, i32) {
    let k = oil(g, m);
    (k, k)
}

// ------------------------------------------------------------------ Rooftop Assassin
const ROOFTOP: &str = "Rooftop Assassin";

/// the opposing creatures p could destroy with Rooftop Assassin: dealt damage this turn, and targetable
fn rooftop_targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    opp_creatures(g, p).into_iter().filter(|&m| on_bf(g, m) && g.was_damaged_now(m) && !untargetable(g, m)).collect()
}

/// Rooftop Assassin: when it enters, destroy target creature an opponent controls that was dealt damage this turn
fn rooftop_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let p = owner(g, src);
    let Some(t) = rooftop_targets(g, p)
        .into_iter()
        .max_by(|&a, &b| pval(g, a).partial_cmp(&pval(g, b)).unwrap_or(std::cmp::Ordering::Equal))
    else {
        return Ok(());
    };
    if !trigger_window(g, p, Some(src), "destroy a damaged creature", Some(pval(g, t)))? || !on_bf(g, t) {
        return Ok(());
    }
    apply_removal(g, Some(p), t, "destroy", None)
}

// ------------------------------------------------------------------ Callous Inspector
/// when it dies it deals 1 damage to you and you create a Clue
fn inspector_dies(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, m);
    if trigger_window(g, o, Some(m), "1 damage to you and a Clue", None)? {
        lose_life(g, o, 1, Some(o), "burn", None)?;
        crate::engine::zones::make_artifact_tokens(g, o, "Clue", 1)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Apex Witchstalker
fn apex_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src && trigger_window(g, p, Some(src), "gain 2 life", None)? {
        gain(g, p, 2)?;
    }
    Ok(())
}

fn apex_dies(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, m);
    if trigger_window(g, o, Some(m), "gain 2 life", None)? {
        gain(g, o, 2)?;
    }
    Ok(())
}

/// basic landcycling {2}: when the hand has no land to play and the Witchstalker can't be cast soon
fn apex_hand(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !can_pay(g, p, 2, "", false) || g.player(p).library.is_empty() {
        return Ok(vec![]);
    }
    let lands_in_hand = g.player(p).hand.iter().filter(|&&x| g.db.get(x).land).count();
    let on_bf = g.player(p).lands.len();
    let u = if lands_in_hand == 0 && on_bf < 6 {
        2.4
    } else if on_bf < 5 && lands_in_hand < 2 {
        1.2
    } else if post.is_none() && on_bf < 8 {
        0.6
    } else {
        return Ok(vec![]);
    };
    Ok(vec![Opt {
        utility: u,
        label: "Apex Witchstalker (basic landcycling)".into(),
        act: Some(Action::Use { how: crate::hooks::CardUse::Ability, f: apex_cycle, arg: c.0 as i64 }),
    }])
}

fn apex_cycle(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} basic landcycles Apex Witchstalker", pname(g, p));
    discard_cards(g, p, &[c])?;
    land_to_hand(g, p)?;
    Ok(true)
}
// ------------------------------------------------------------------ size rules: Gravblade Heavy, Ulna Alley Shopkeep, Bloodseeker
fn gravblade_pt(g: &Game, p: PlayerId, _m: PermId) -> (i32, i32) {
    (i32::from(crate::engine::values::artifact_count(g, p) > 0), 0)
}

/// deathtouch is read from the permanent's flag in combat: keep it in step with the artifact count
fn gravblade_sba(g: &mut Game, src: Src) -> Res {
    let want = crate::engine::values::artifact_count(g, owner(g, src)) > 0;
    if g.perm(src).dt != want {
        g.perm_mut(src).dt = want;
    }
    Ok(())
}

fn gravblade_kw(g: &Game, src: Src, m: PermId, k: Sym) -> bool {
    m == src && k == "deathtouch" && crate::engine::values::artifact_count(g, owner(g, src)) > 0
}

fn ulna_pt(g: &Game, p: PlayerId, _m: PermId) -> (i32, i32) {
    (if gained_life(g, p) { 2 } else { 0 }, 0)
}

fn bloodseeker_pt(g: &Game, _p: PlayerId, m: PermId) -> (i32, i32) {
    (if flipped(g, m) { 2 } else { 0 }, 0)
}

// ------------------------------------------------------------------ Restless Bloodseeker and Blood tokens
/// at the beginning of your end step, if you gained life this turn: a Blood token
fn seeker_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src)
        && on_bf(g, src)
        && gained_life(g, p)
        && trigger_window(g, p, Some(src), "create a Blood token", Some(1.0))?
    {
        make_blood(g, p, 1)?;
    }
    Ok(())
}

/// n Blood tokens (a count on the player, like Clues)
pub fn make_blood(g: &mut Game, p: PlayerId, n: i32) -> Res {
    let n = n * repl::token_mult(g, p) as i32;
    if n <= 0 {
        return Ok(());
    }
    g.player_mut(p).bloods += n as u32;
    if !g.hooks.is_empty() {
        crate::engine::hooks::fire_trigger(
            g,
            Event::TokenCreated,
            Call::ArtifactTokens { p, kinds: vec!["Blood"], n },
        )?;
    }
    Ok(())
}

fn sac_blood(g: &mut Game, p: PlayerId, n: u32) -> Res<bool> {
    if g.player(p).bloods < n {
        return Ok(false);
    }
    g.player_mut(p).bloods -= n;
    for _ in 0..n {
        if !g.hooks.is_empty() {
            crate::engine::hooks::fire_trigger(
                g,
                Event::Sacrifice,
                Call::Sacrifice { p, what: Sacrificed::Token("Blood") },
            )?;
        }
    }
    Ok(true)
}

/// the Bloodseeker's plays: sacrifice two Blood tokens to transform (sorcery speed); once Bloodsoaked Reveler,
/// {4}{B}: each opponent loses 2 life and you gain 2; and a Blood's own ability ({1}, {T}, discard a card, sacrifice:
/// draw a card) when the hand has a card to spare
fn seeker_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut out = vec![];
    if owner(g, src) != p || !on_bf(g, src) || g.perm(src).neutered {
        return Ok(out);
    }
    if !flipped(g, src) {
        if post == Some(false) && g.active == Some(p) && g.player(p).bloods >= 2 {
            out.push(Opt {
                utility: 2.2,
                label: "Restless Bloodseeker: transform".into(),
                act: Some(Action::Plan { f: seeker_flip, arg: src.0 as i64 }),
            });
        }
    } else if post.is_some() && can_pay(g, p, 4, "B", false) {
        if let Some(q) = weakest_opp(g, p) {
            out.push(Opt {
                utility: if crate::engine::life::would_die(g, q, 2) { 9.0 } else { 1.0 },
                label: "Bloodsoaked Reveler: drain 2".into(),
                act: Some(Action::Plan { f: reveler_drain, arg: src.0 as i64 }),
            });
        }
    }
    // a Blood's rummage: discard a card of no use to draw a new one
    if g.player(p).bloods > 0
        && can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)
        && !g.player(p).hand.is_empty()
        && !g.player(p).library.is_empty()
    {
        let hand = g.player(p).hand.clone();
        let worst = min_by(&hand, |c| card_worth(g, p, c, false));
        if worst.is_some_and(|c| card_worth(g, p, c, false) < 15.0) {
            out.push(Opt {
                utility: 1.1,
                label: "rummage with a Blood".into(),
                act: Some(Action::Plan { f: blood_rummage, arg: 0 }),
            });
        }
    }
    Ok(out)
}

fn seeker_flip(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !on_bf(g, m) || flipped(g, m) || g.player(p).bloods < 2 {
        return Ok(false);
    }
    sac_blood(g, p, 2)?;
    ability_run(g, p, Some(m), None, "transform", Some(2.0), None, |g| {
        if on_bf(g, m) {
            g.perm_mut(m).data.set(DataKey::Flipped, Val::Bool(true));
            g.selfpt = true;
            crate::glog!(g, "  Restless Bloodseeker transforms into Bloodsoaked Reveler");
        }
        Ok(())
    })?;
    Ok(true)
}

fn reveler_drain(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !on_bf(g, m) || !flipped(g, m) || !can_pay(g, p, 4, "B", false) {
        return Ok(false);
    }
    if !pay(g, p, 4, "B", false)? {
        return Ok(false);
    }
    ability_run(g, p, Some(m), None, "each opponent loses 2 life and you gain 2", Some(3.0), None, |g| {
        let opps: Vec<PlayerId> = g.opps(p).collect();
        for q in opps {
            lose_life(g, q, 2, Some(p), "drain", Some(false))?;
        }
        gain(g, p, 2)
    })?;
    Ok(true)
}

pub(crate) fn blood_rummage(g: &mut Game, p: PlayerId, _arg: i64) -> Res<bool> {
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0); // Forensic Gadgeteer (never under {1})
    if g.player(p).bloods == 0 || g.player(p).hand.is_empty() || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    if !pay(g, p, cost, "", false)? {
        return Ok(false);
    }
    discard_worst(g, p, 1)?;
    sac_blood(g, p, 1)?;
    draw(g, p, 1, false)?;
    Ok(true)
}
// ------------------------------------------------------------------ End of the Hunt
/// the opponent whose greatest-mana-value creature or planeswalker is worth the most loses it; they exile the least
/// valuable among those tied for the greatest mana value
pub(crate) fn hunt_pick(g: &Game, among: &[PlayerId]) -> Option<(PlayerId, PermId)> {
    let mut best: Option<(PlayerId, PermId, f64)> = None;
    for (q, m) in among.iter().filter_map(|&q| hunt_of(g, q)) {
        let v = pval(g, m);
        if best.is_none_or(|b| v > b.2) {
            best = Some((q, m, v));
        }
    }
    best.map(|b| (b.0, b.1))
}

/// what opponent q would exile: among their creatures and planeswalkers of the greatest mana value, the least
fn hunt_of(g: &Game, q: PlayerId) -> Option<(PlayerId, PermId)> {
    let cands: Vec<PermId> = g
        .player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| on_bf(g, m) && (g.is_creature(m) || crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER)))
        .collect();
    let mv = |m: PermId| crate::engine::values::mv_of(g, m);
    let top = cands.iter().map(|&m| mv(m)).max()?;
    let tied: Vec<PermId> = cands.into_iter().filter(|&m| mv(m) == top).collect();
    min_by(&tied, |m| pval(g, m)).map(|m| (q, m))
}

fn hunt_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &crate::state::Ctx) -> Res<Sym> {
    // "target opponent": named as it is cast; with none named a person names one and the AI takes the one that loses
    // the most
    let black = crate::cards::Colors::from_letters("B");
    let among = crate::engine::values::target_opponents(g, p, black);
    let hit = match ctx.face {
        Some(q) => among.contains(&q).then(|| hunt_of(g, q)).flatten(),
        None if crate::human::is_human(g, p) => {
            let q = crate::human::choices::target_opponent(g, p, "End of the Hunt", black)?;
            q.and_then(|q| hunt_of(g, q))
        }
        None => hunt_pick(g, &among),
    };
    if let Some((q, m)) = hit {
        let mut m = m;
        if crate::human::is_human(g, q) {
            // the person picks among their creatures and planeswalkers tied for the greatest mana value
            let mv = |g: &Game, x: PermId| crate::engine::values::mv_of(g, x);
            let top = mv(g, m);
            let tied: Vec<PermId> = g
                .player(q)
                .perms
                .iter()
                .copied()
                .filter(|&x| {
                    on_bf(g, x)
                        && (g.is_creature(x) || crate::engine::values::ptypes(g, x).has(Types::PLANESWALKER))
                        && mv(g, x) == top
                })
                .collect();
            if tied.len() > 1 {
                let labels: Vec<String> = tied
                    .iter()
                    .map(|&x| crate::human::legal::describe_target(g, q, crate::human::Target::Perm(x)))
                    .collect();
                let k = crate::human::choices::choose_one(
                    g,
                    q,
                    "choose",
                    "End of the Hunt: exile a creature or planeswalker with the greatest mana value among yours",
                    &labels,
                )?;
                m = tied[k];
            }
        }
        crate::glog!(g, "    {} exiles {}", pname(g, q), g.perm(m).name);
        exile_perm(g, m)?;
    }
    Ok("gy")
}

fn hunt_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let black = crate::cards::Colors::from_letters("B");
    match hunt_pick(g, &crate::engine::values::target_opponents(g, p, black)) {
        Some((_, m)) if pval(g, m) >= 2.0 => (45.0 + 4.0 * pval(g, m)).min(75.0) as i32,
        _ => 0,
    }
}

// ------------------------------------------------------------------ Phyrexian Delver, Soul Enervation, Perigee Beckoner
/// what a creature card in the graveyard is worth to bring back: the table's bomb value or its size, its mana value,
/// and the value of its own enter / death triggers
fn cv(g: &Game, c: CardId) -> f64 {
    let d = g.db.get(c);
    let mut v = if d.bomb != 0 { d.bomb as f64 } else { 1.0 + 0.5 * d.pow as f64 };
    v += 0.15 * d.cmc as f64;
    v += match &*d.name {
        DELVER => 2.5,
        "Dread Drone" => 1.8,
        "Blood Artist" => 1.2,
        "Accursed Marauder" => 1.0,
        BECKONER => 0.8,
        "Phyrexian Rager" | "Burglar Rat" | "Undercity Dire Rat" | "Death Cultist" | "Festering Goblin" => 0.7,
        "Carrion Feeder" | "Sangrophage" => 0.4,
        _ => 0.0,
    };
    v
}

/// the best creature card of p's graveyard that `pred` accepts
fn best_gy(g: &Game, p: PlayerId, pred: impl Fn(&Game, CardId) -> bool) -> Option<CardId> {
    let cs: Vec<CardId> = gy_creatures(g, p).into_iter().filter(|&c| pred(g, c)).collect();
    max_by(&cs, |c| cv(g, c))
}

/// a graveyard card enters the battlefield under p's control. Returns the permanent.
fn reanimate(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<PermId>> {
    let Some(i) = g.player(p).gy.iter().position(|&x| x == c) else { return Ok(None) };
    g.player_mut(p).gy.remove(i);
    g.player_mut(p).stat("rean_resolved", 1);
    let m = enter(g, p, c, Enter::default())?;
    crate::glog!(g, "    {} returns to the battlefield", name_of(g, c));
    Ok(Some(m))
}

/// suspect m: menace, and it can't block (until it leaves the battlefield)
fn suspect(g: &mut Game, m: PermId) {
    g.perm_mut(m).data.set(DataKey::Suspect, Val::Bool(true));
    crate::glog!(g, "    {} is suspected", g.perm(m).name);
}

/// -n/-n until end of turn on m (a lethal one goes through the removal code)
fn shrink(g: &mut Game, p: PlayerId, m: PermId, n: i32) -> Res {
    if !g.perm(m).on_bf {
        return Ok(());
    }
    if etgh(g, m) <= n {
        return apply_removal(g, Some(p), m, &format!("shrink{n}"), None);
    }
    let x = g.perm_mut(m);
    x.eot_pt = (x.eot_pt.0 - n, x.eot_pt.1 - n);
    Ok(())
}

/// `zones::die_rest`: a creature that died with Presumed Dead's or Perigee Beckoner's grant on it returns to the
/// battlefield under its owner's control (tapped, or suspected). `x` is the permanent as it died. True if it returned.
pub fn returns_when_dies(g: &mut Game, x: &Perm, cause: Sym) -> Res<bool> {
    if x.eot_kw.contains(&super::mikaeus_recursion::FEIGN_KW) && super::mikaeus_recursion::feign_returns(g, x, cause)? {
        return Ok(true); // Feign Death: back tapped with a +1/+1 counter (the better return when a creature has two)
    }
    let tapped = x.eot_kw.contains(&"ret_dies_tapped");
    let susp = x.eot_kw.contains(&"ret_dies_suspect");
    let Some(cd) = x.cd else { return Ok(false) };
    if (!tapped && !susp) || x.token || x.is_cmd || !returns_left(g, cd) {
        return Ok(false);
    }
    if repl::no_graveyard(g, x.orig) {
        return Ok(false);
    }
    let n = enter(g, x.orig, cd, Enter::default())?;
    crate::glog!(g, "    {} returns to the battlefield", name_of(g, cd));
    if tapped {
        g.perm_mut(n).tapped = true;
    }
    if susp {
        suspect(g, n);
    }
    Ok(true)
}

pub fn grant_eot(g: &mut Game, m: PermId, kind: &str) {
    let k = intern(kind);
    let x = g.perm_mut(m);
    if !x.eot_kw.contains(&k) {
        x.eot_kw.push(k);
    }
}
// ------------------------------------------------------------------ Soul Enervation
/// -4/-4 on the opposing creature it kills (the most valuable), else the one it shrinks most
fn enervation_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    snapshot(g, src);
    let tg: Vec<PermId> = opp_creatures(g, o).into_iter().filter(|&x| !untargetable(g, x)).collect();
    let kill: Vec<PermId> = tg.iter().copied().filter(|&x| etgh(g, x) <= 4).collect();
    let pick = max_by(&kill, |x| pval(g, x)).or_else(|| max_by(&tg, |x| pval(g, x)));
    if let Some(x) = pick
        && trigger_window(g, o, Some(src), "-4/-4 until end of turn", Some(4.0))?
    {
        shrink(g, o, x, 4)?;
    }
    Ok(())
}

/// the creature cards in p's graveyard as of the last look
fn snapshot(g: &mut Game, src: PermId) {
    let o = g.perm(src).owner;
    let cur: Vec<Val> = gy_creatures(g, o).into_iter().map(|c| Val::Int(c.0 as i64)).collect();
    g.perm_mut(src).data.set(DataKey::Held, Val::List(cur));
}

/// whenever one or more creature cards leave your graveyard, each opponent loses 1 life and you gain 1 life. Seen as a
/// state check: a creature card of the last look that is no longer in the graveyard left it (reanimated, returned to
/// hand, cast, exiled).
fn enervation_sba(g: &mut Game, src: Src) -> Res {
    let x = g.perm(src);
    if !x.on_bf || x.phased || x.neutered {
        return Ok(());
    }
    let o = x.owner;
    let Some(Val::List(prev)) = x.data.get(DataKey::Held).cloned() else {
        snapshot(g, src);
        return Ok(());
    };
    let left = prev.iter().any(|v| {
        let c = CardId(v.int() as u16);
        !g.player(o).gy.contains(&c)
    });
    snapshot(g, src);
    if left && g.player(o).alive {
        crate::glog!(g, "    Soul Enervation: each opponent loses 1 life, {} gains 1", pname(g, o));
        for q in g.opps(o).collect::<Vec<_>>() {
            lose_life(g, q, 1, Some(o), "drain", None)?;
        }
        gain(g, o, 1)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ the reanimation spells
/// the best graveyard creature card that costs no more than `life` - 6 to bring back with a life loss of its mana value
fn rean_pick(g: &Game, p: PlayerId, max_mv: u32, pay_life: bool) -> Option<CardId> {
    let life = g.player(p).life;
    best_gy(g, p, |g, c| {
        let d = g.db.get(c);
        d.cmc <= max_mv && (!pay_life || life - d.cmc as i32 >= 6)
    })
}

/// Rewrite Regrets: return target creature or planeswalker card with mana value 6 or less from your graveyard to the

/// Phyrexian Delver: when it enters, return target creature card from your graveyard to the battlefield; you lose
/// life equal to its mana value
fn delver_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !human(g, o) && rean_pick(g, o, 99, true).is_none() {
        return Ok(());
    }
    let cands = |g: &Game| {
        let mine = g.player(o).gy.iter().copied().filter(|&c| g.db.get(c).creature);
        mine.map(|c| Tgt::Card(c, o)).collect::<Vec<_>>()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let prompt =
        "Phyrexian Delver: return which creature card from your graveyard? (you lose life equal to its mana value)";
    let slot = Slot::one(prompt, &cands, &legal);
    let ai = |g: &Game| rean_pick(g, o, 99, true).map(|c| TrigChoice::of(Tgt::Card(c, o)));
    let what = "return a creature card from your graveyard";
    let Some(ch) = target_window(g, o, Some(src), what, Some(5.0), &Spec::single(&slot), &ai)? else {
        return Ok(());
    };
    if let Some(c) = ch.card(0)
        && reanimate(g, o, c)?.is_some()
    {
        let mv = g.db.get(c).cmc as i32;
        lose_life(g, o, mv, Some(o), "other", None)?;
    }
    Ok(())
}

/// Send in the Pest: each opponent discards a card (their choice); you create a 1/1 black and green Pest (it gains
/// Perigee Beckoner: when it enters, until end of turn another target creature you control gets +2/+0 and gains "When
/// this creature dies, return it to the battlefield tapped under its owner's control."
fn beckoner_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let cs: Vec<PermId> = my_creatures(g, o).into_iter().filter(|&x| x != src).collect();
    // practice mode: the person picks the creature (a required target), after the trigger's window (the engine's probe
    // run stops at the first window: asking before it asked twice)
    if human(g, o) && !cs.is_empty() {
        if !trigger_window(g, o, Some(src), "+2/+0 and returns when it dies", Some(3.0))? {
            return Ok(());
        }
        let cs: Vec<PermId> = my_creatures(g, o).into_iter().filter(|&x| x != src).collect();
        let t = crate::human::cards::pick_perm(
            g,
            o,
            "target",
            "Perigee Beckoner: +2/+0 and a return-when-it-dies grant on which creature?",
            &cs,
            None,
        )?;
        if let Some(t) = t.filter(|&t| g.perm(t).on_bf) {
            g.perm_mut(t).eot_pt.0 += 2;
            grant_eot(g, t, "ret_dies_tapped");
        }
        return Ok(());
    }
    let t = max_by(&cs, |x| pval(g, x) + if g.perm(x).sick { 0.0 } else { 1.0 });
    let Some(t) = t else { return Ok(()) };
    if trigger_window(g, o, Some(src), "+2/+0 and returns when it dies", Some(3.0))? && g.perm(t).on_bf {
        g.perm_mut(t).eot_pt.0 += 2;
        grant_eot(g, t, "ret_dies_tapped");
    }
    Ok(())
}

/// the warped Beckoner is exiled at the beginning of the next end step; its card can be cast from exile later
fn beckoner_end(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if !g.perm(src).on_bf || !g.perm(src).data.truthy(DataKey::Warp) {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let c = g.perm(src).cd.unwrap();
    g.perm_mut(src).data.remove(DataKey::Warp);
    crate::glog!(g, "    {} (warp) is exiled", name_of(g, c));
    crate::engine::zones::exile_perm(g, src)?;
    let st = g.turn_stamp();
    g.player_mut(o).flag_turn.insert(intern("beckoner_warped"), st);
    if !g.player(o).exile.contains(&c) {
        g.player_mut(o).exile.push(c);
    }
    Ok(())
}

pub(crate) fn warp_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, 1, "B", false) {
        return Ok(false);
    }
    if !pay_spell(g, p, c, 1, "B", false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default())?;
    let found = g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(c));
    if let Some(m) = found {
        g.perm_mut(m).data.set(DataKey::Warp, Val::Bool(true));
    }
    Ok(true)
}

/// Arnim Zola, Bio-Fanatic: {3}, {T}: create a tapped 2/1 black Villain creature token with menace. Activate only if

// ------------------------------------------------------------------ Locust Spray
/// Locust Spray: target creature gets -1/-1 until end of turn
fn spray_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|&t| live_creature(g, t)) {
        shrink(g, p, t, 1)?;
    }
    Ok("gy")
}

/// cast at an opposing creature the -1/-1 kills; otherwise cycle it ({B}) once the turn's real plays are made
fn spray_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if human(g, p) {
        // (the person casts it the usual way; cycling {B} is theirs whenever they hold priority)
        if !can_pay(g, p, 0, "B", false) {
            return Ok(vec![]);
        }
        return Ok(vec![Opt {
            utility: 0.9,
            label: "Locust Spray (cycling)".into(),
            act: Some(Action::Use { how: crate::hooks::CardUse::Ability, f: spray_cycle, arg: c.0 as i64 }),
        }]);
    }
    if g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    let tg: Vec<PermId> = legal_targets(g, p, "destroy", "c", false, Some(c))
        .into_iter()
        .filter(|&m| etgh(g, m) <= 1 && pval(g, m) >= 1.0)
        .collect();
    if let Some(t) = max_by(&tg, |m| pval(g, m)) {
        return Ok(vec![Opt {
            utility: pval(g, t) - 3.0,
            label: format!("Locust Spray -> {}", g.perm(t).name),
            act: Some(Action::Plan { f: spray_cast, arg: c.0 as i64 | ((t.0 as i64) << 16) }),
        }]);
    }
    if post == Some(true) && !g.player(p).library.is_empty() {
        return Ok(vec![Opt {
            utility: 0.9,
            label: "Locust Spray (cycling)".into(),
            act: Some(Action::Use { how: crate::hooks::CardUse::Ability, f: spray_cycle, arg: c.0 as i64 }),
        }]);
    }
    Ok(vec![])
}

fn spray_cast(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = (CardId((arg & 0xffff) as u16), PermId((arg >> 16) as u32));
    if !g.player(p).hand.contains(&c) || !live_creature(g, t) {
        return Ok(false);
    }
    crate::ai::brain::do_cast_with(g, p, c, None, Ctx { target: Some(t), ..Ctx::default() })
}

fn spray_cycle(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 0, "B", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "B", false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} cycles Locust Spray", pname(g, p));
    discard_cards(g, p, &[c])?;
    // cycling is an activated ability: it goes on the stack
    crate::engine::stack::ability_run(g, p, None, Some(c), "cycling: draw a card", None, None, |g| {
        draw(g, p, 1, false)
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Ribskiff
/// Ribskiff: when it enters, draw a card
fn ribskiff_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src && trigger_window(g, o, Some(src), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// crew 3 with creatures that would not attack anyway (summoning sick, or weaker than the 4/4); never Sheoldred
fn ribskiff_crew(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let x = g.perm(src);
    if p != x.owner || x.tapped || x.sick || !x.on_bf || x.data.truthy(DataKey::Anim) {
        return Ok(());
    }
    let mut cands: Vec<PermId> = my_creatures(g, p)
        .into_iter()
        .filter(|&m| !g.perm(m).tapped && m != src && !g.perm(m).is_cmd && !sheoldred_card(g, m))
        .collect();
    cands.sort_by(|&a, &b| {
        (pval(g, a), -epow(g, a)).partial_cmp(&(pval(g, b), -epow(g, b))).unwrap_or(std::cmp::Ordering::Equal)
    });
    let (mut power, mut pick) = (0, vec![]);
    for m in cands {
        if power >= 3 {
            break;
        }
        if g.perm(m).sick || g.perm(m).noatk || epow(g, m) < 4 {
            pick.push(m);
            power += epow(g, m);
        }
    }
    if power < 3 || !super::lands::open_attack(g, p, 4, false) {
        return Ok(());
    }
    for m in pick {
        g.perm_mut(m).tapped = true;
        crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
    }
    let st = g.turn_stamp();
    let s = g.perm_mut(src);
    s.data.set(DataKey::Anim, Val::Bool(true));
    s.data.set(DataKey::Crewed, Val::Stamp(st));
    s.pow = 4;
    s.tgh = 4;
    g.bf_ver += 1;
    crate::glog!(g, "  {} crews Ribskiff", pname(g, p));
    Ok(())
}

pub fn sheoldred_card(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| name_of(g, c) == SHEOLDRED)
}

// ------------------------------------------------------------------ Tome of Legends and Diary of Dreams
fn pages(g: &Game, m: PermId) -> i32 {
    g.perm(m).data.int(DataKey::Counters) as i32
}

fn add_pages(g: &mut Game, m: PermId, n: i32) {
    let k = g.perm(m).data.int(DataKey::Counters);
    g.perm_mut(m).data.set(DataKey::Counters, Val::Int(k + n as i64));
}

/// Tome of Legends: it enters with a page counter (a replacement, CR 614.1c)
fn tome_as_enters(g: &mut Game, _p: PlayerId, m: PermId) -> Res {
    add_pages(g, m, 1);
    Ok(())
}

/// ... and gets one whenever your commander enters (a triggered ability: the dispatcher blanks and copies it)
fn tome_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src && g.perm(m).is_cmd && g.perm(m).owner == owner(g, src) && on_bf(g, src) {
        add_pages(g, src, 1);
    }
    Ok(())
}

/// ... or attacks
fn tome_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p == owner(g, src) && on_bf(g, src) && atk.iter().any(|&m| g.perm(m).is_cmd) {
        add_pages(g, src, 1);
    }
    Ok(vec![])
}

fn tome_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    38
}

/// a draw is worth more with Sheoldred out (it gains 2); a full hand wants nothing
fn draw_utility(g: &Game, p: PlayerId) -> f64 {
    let pl = g.player(p);
    let mut u = 1.8 + if sheoldred_out(g, p) { 1.5 } else { 0.0 };
    if pl.hand.len() >= 6 {
        u -= 1.5;
    }
    u
}

fn tome_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if owner(g, src) != p || !x.on_bf || x.tapped || x.phased || x.neutered || post.is_none() {
        return Ok(vec![]);
    }
    if pages(g, src) < 1
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)
        || g.player(p).library.is_empty()
    {
        return Ok(vec![]);
    }
    let u = draw_utility(g, p);
    if u <= 0.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: u,
        label: "Tome of Legends: draw".into(),
        act: Some(Action::Ability { src, f: tome_go, arg: 0 }),
    }])
}

fn tome_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !on_bf(g, src)
        || g.perm(src).tapped
        || pages(g, src) < 1
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)
    {
        return Ok(false);
    }
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    add_pages(g, src, -1);
    ability_run(g, p, Some(src), None, "draw a card", Some(2.0), None, |g| draw(g, p, 1, false))?;
    Ok(true)
}

/// Diary of Dreams: a page counter whenever you cast an instant or sorcery spell
fn diary_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let d = g.db.get(c);
    if caster == owner(g, src) && on_bf(g, src) && (d.instant || d.sorcery) {
        add_pages(g, src, 1);
    }
    Ok(())
}

/// {5}, {T}: draw a card; it costs {1} less for each page counter
fn diary_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if owner(g, src) != p || !x.on_bf || x.tapped || x.phased || x.neutered || post.is_none() {
        return Ok(vec![]);
    }
    let cost = (5 - pages(g, src)).max(0) as u32;
    if !can_pay(g, p, cost, "", false) || g.player(p).library.is_empty() {
        return Ok(vec![]);
    }
    let u = draw_utility(g, p) - 0.1 * cost as f64;
    if u <= 0.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: u,
        label: "Diary of Dreams: draw".into(),
        act: Some(Action::Ability { src, f: diary_go, arg: 0 }),
    }])
}

fn diary_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let cost = (5 - pages(g, src)).max(0) as u32;
    if !on_bf(g, src) || g.perm(src).tapped || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    if !pay(g, p, cost, "", false)? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    ability_run(g, p, Some(src), None, "draw a card", Some(2.0), None, |g| draw(g, p, 1, false))?;
    Ok(true)
}

// ------------------------------------------------------------------ Leech Collector // Bloodletting
/// the first time each turn you gain life, it becomes prepared
fn leech_gain(g: &mut Game, src: Src, p: PlayerId, n: i32) -> Res {
    if n > 0 && p == owner(g, src) && on_bf(g, src) {
        g.perm_mut(src).data.set(DataKey::Prepared, Val::Bool(true));
        crate::glog!(g, "    Leech Collector becomes prepared");
    }
    Ok(())
}

/// Bloodletting ({B}, sorcery): each opponent loses 2 life. Cast as a copy while Leech Collector is prepared.
fn leech_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if owner(g, src) != p
        || !x.on_bf
        || x.phased
        || !x.data.truthy(DataKey::Prepared)
        || post.is_none()
        || g.active != Some(p)
        || !can_pay(g, p, 0, "B", false)
        || !crate::impls::mine::copy_allowed(g, p, "Bloodletting")
        || human(g, p)
        || !crate::impls::mine::copy_allowed(g, p, "Bloodletting")
    {
        return Ok(vec![]);
    }
    let opps = g.opps(p).filter(|&q| g.player(q).alive).count() as f64;
    let near = g.opps(p).any(|q| g.player(q).alive && crate::engine::life::would_die(g, q, 2));
    Ok(vec![Opt {
        utility: 1.4 + 0.5 * opps + if near { 6.0 } else { 0.0 },
        label: "Bloodletting (prepared copy)".into(),
        act: Some(Action::Ability { src, f: leech_go, arg: 0 }),
    }])
}

fn leech_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !g.perm(src).data.truthy(DataKey::Prepared)
        || !can_pay(g, p, 0, "B", false)
        || !crate::impls::mine::copy_allowed(g, p, "Bloodletting")
    {
        return Ok(false);
    }
    if !pay(g, p, 0, "B", false)? {
        return Ok(false);
    }
    g.perm_mut(src).data.set(DataKey::Prepared, Val::Bool(false));
    crate::impls::mine::cast_copy_with(g, p, None, Some("Bloodletting"), false, 3.0, &mut |g, who| {
        for q in g.opps(who).collect::<Vec<_>>() {
            lose_life(g, q, 2, Some(who), "drain", None)?;
        }
        Ok(())
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Moseo, Vein's New Dean
/// Infusion: at the beginning of your end step, if you gained life this turn, return up to one creature card with
/// mana value X or less from your graveyard to the battlefield, X being the life you gained this turn
fn moseo_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) || !on_bf(g, src) || !gained_life(g, p) {
        return Ok(());
    }
    let x = g.player(p).gained_turn.map_or(0, |t| t.1);
    let Some(c) = best_gy(g, p, |g, c| g.db.get(c).cmc as i32 <= x) else { return Ok(()) };
    if may_window(g, p, Some(src), "return a creature card from your graveyard", Some(cv(g, c)))?
        && g.player(p).gy.contains(&c)
    {
        reanimate(g, p, c)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Witch of the Moors
/// At the beginning of your end step, if you gained life this turn, each opponent sacrifices a creature of their
/// choice and you return up to one target creature card from your graveyard to your hand. The target is chosen as the
/// trigger goes on the stack (before the opponents sacrifice) and checked again as it resolves: the AI takes its best
/// creature card, a person picks one or none ("up to one"). With the chosen card gone from the graveyard the whole
/// ability does nothing, the sacrifices too (CR 608.2b); with none chosen the sacrifices happen. The opponents'
/// sacrifices are `edict` (each picks its least valuable creature).
fn witch_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if p != o || !gained_life(g, p) {
        return Ok(());
    }
    let cands = |g: &Game| gy_creatures(g, o).into_iter().map(|c| Tgt::Card(c, o)).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Card(c, q) if q == o && gy_creatures(g, o).contains(&c));
    let slot = Slot::up_to(
        1,
        "Witch of the Moors: return which creature card from your graveyard to your hand?",
        &cands,
        &legal,
    );
    let ai_card = |g: &Game| max_by(&gy_creatures(g, o), |c| cv(g, c));
    let ai = |g: &Game| Some(ai_card(g).map_or_else(TrigChoice::none, |c| TrigChoice::of(Tgt::Card(c, o))));
    let opp_creatures = g.opps(p).any(|q| g.player(q).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased));
    let imp = if opp_creatures { 5.0 } else { 0.0 } + ai_card(g).map_or(0.0, |c| cv(g, c).max(0.0));
    let Some(ch) = target_window(
        g,
        o,
        Some(src),
        "each opponent sacrifices a creature; a creature card back to hand",
        Some(imp),
        &Spec::single(&slot),
        &ai,
    )?
    else {
        return Ok(());
    };
    let qs: Vec<PlayerId> = g.opps(p).collect();
    for q in qs {
        crate::engine::zones::edict(g, q, false)?;
    }
    if let Some(c) = ch.card(0)
        && let Some(i) = g.player(p).gy.iter().position(|&x| x == c)
    {
        let pl = g.player_mut(p);
        pl.gy.remove(i);
        pl.hand.push(c);
        crate::glog!(g, "    {} returns {} to hand", pname(g, p), name_of(g, c));
    }
    Ok(())
}

// ------------------------------------------------------------------ Diamond Mare
const DIAMOND_MARE: &str = "Diamond Mare";

/// the colour the AI names: the one most of the nonland spells in its library, hand, graveyard and command zone have
/// (a spell of two colours counts for both, a spell with no mana cost by its printed colour: `spell_has_color`); the
/// earlier of W, U, B, R, G breaks a tie
fn mare_ai_color(g: &Game, p: PlayerId) -> char {
    let pl = g.player(p);
    let mut cards: Vec<CardId> = pl.library.iter().chain(&pl.hand).chain(&pl.gy).copied().collect();
    if pl.cmd_in_zone {
        cards.push(pl.cmd);
    }
    if let Some(c) = pl.cmd2.filter(|_| pl.cmd2_in_zone) {
        cards.push(c);
    }
    let mut best = ('B', 0usize);
    for ch in ['W', 'U', 'B', 'R', 'G'] {
        let n = cards.iter().filter(|&&c| !g.db.get(c).land && spell_has_color(g, c, ch)).count();
        if n > best.1 {
            best = (ch, n);
        }
    }
    best.0
}

/// As it enters, choose a color. This is not a triggered ability (`as_enters`): an opponent's Elesh Norn, Mother of
/// Machines or Hushbringer does not stop it, and Panharmonicon does not double it. The choice is the permanent's own, so
/// a Clone of it, or the card after a blink, chooses again. A person picks from the five colors, the AI's pick first
/// (what a stray answer falls back to).
fn mare_as_enters(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let mut ch = mare_ai_color(g, p);
    if human(g, p) {
        let mut order = vec![ch];
        order.extend(['W', 'U', 'B', 'R', 'G'].into_iter().filter(|&x| x != ch));
        let names = |x: char| match x {
            'W' => "white",
            'U' => "blue",
            'B' => "black",
            'R' => "red",
            _ => "green",
        };
        let labels: Vec<String> = order.iter().map(|&x| names(x).to_string()).collect();
        let k = crate::human::choices::choose_one(g, p, "choose", "Diamond Mare: choose a color", &labels)?;
        ch = order[k.min(order.len() - 1)];
    }
    g.perm_mut(m).data.set(DataKey::ChosenColor, Val::Str(intern(&ch.to_string())));
    crate::glog!(g, "    {} chooses {ch}: Diamond Mare", pname(g, p));
    Ok(())
}

/// does the spell card c have color ch? Its colors come from its mana cost; a card with no mana cost (Profane Tutor,
/// Slaughter Pact, Pact of Negation, Gitaxian Probe, Resurgent Belief, Rograkh) has the color it is printed with, which
/// the card data records only as its identity
fn spell_has_color(g: &Game, c: CardId, ch: char) -> bool {
    let d = g.db.get(c);
    d.colors.has(ch)
        || (!d.land
            && d.cmc == 0
            && d.generic == 0
            && d.xcount == 0
            && d.pips.is_empty()
            && d.identity.is_some_and(|i| i.has(ch)))
}

/// Whenever you cast a spell of the chosen color, you gain 1 life. The trigger's controller is whoever controlled the
/// Mare as the spell was cast (a stolen Mare triggers for its thief); the dispatcher queued it only while the Mare was
/// on the battlefield and not phased out, and it still gains the life if the Mare has left since (the trigger does not
/// depend on it). The spell's printed colors are read (no card in the pool changes a spell's color on the stack).
fn mare_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster != crate::engine::hooks::trigger_controller(g, src) {
        return Ok(());
    }
    let Some(Val::Str(s)) = g.perm(src).data.get(DataKey::ChosenColor) else { return Ok(()) };
    let Some(ch) = s.chars().next() else { return Ok(()) };
    if !spell_has_color(g, c, ch) {
        return Ok(());
    }
    // the trigger's commit point (after its conditions, before its effect): the table may respond, and a probe of the
    // pending hooks stops here, so the life is gained once, after the window
    if !trigger_window(g, caster, Some(src), "gain 1 life", Some(2.0))? {
        return Ok(());
    }
    crate::glog!(g, "    Diamond Mare: {} casts a {ch} spell and gains 1 life", pname(g, caster));
    gain(g, caster, 1)
}

// ------------------------------------------------------------------ Lethal Throwdown
/// the creature p would sacrifice to Lethal Throwdown: a modified one is best (the extra card), otherwise the cheapest
fn throwdown_fodder(g: &Game, p: PlayerId, target: PermId) -> Option<PermId> {
    let cands: Vec<PermId> = my_creatures(g, p)
        .into_iter()
        .filter(|&m| m != target && !g.perm(m).is_cmd && !crate::engine::values::no_sac(g, m))
        .collect();
    min_by(&cands, |m| crate::engine::zones::sac_worth(g, m) - if modified(g, p, m) { 1.5 } else { 0.0 })
}

/// a creature with a counter on it, or with Equipment or an Aura of yours attached
pub fn modified(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).plus != 0
        || g.perm(m).data.int(DataKey::Counters) != 0
        || g.player(p).perms.iter().any(|&a| a != m && g.perm(a).attached == Some(m))
}

fn throwdown_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if human(g, p) || post.is_none() || g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    let tg = legal_targets(g, p, "destroy", "cp", false, Some(c));
    let Some(t) = max_by(&tg, |m| pval(g, m)) else { return Ok(vec![]) };
    let Some(f) = throwdown_fodder(g, p, t) else { return Ok(vec![]) };
    let gain = pval(g, t) - crate::engine::zones::sac_worth(g, f) + if modified(g, p, f) { 1.5 } else { 0.0 };
    if gain < 1.5 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: gain - 3.0,
        label: format!("Lethal Throwdown -> {} (sacrifice {})", g.perm(t).name, g.perm(f).name),
        act: Some(Action::Plan { f: throwdown_plan, arg: c.0 as i64 | ((t.0 as i64) << 16) }),
    }])
}

/// pay the additional cost (sacrifice a creature, noting whether it was modified), then cast it at the target
fn throwdown_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = (CardId((arg & 0xffff) as u16), PermId((arg >> 16) as u32));
    if !g.player(p).hand.contains(&c) || !on_bf(g, t) || !affordable(g, p, c) {
        return Ok(false);
    }
    let Some(f) = throwdown_fodder(g, p, t) else { return Ok(false) };
    let was_modified = modified(g, p, f);
    crate::glog!(g, "  {} sacrifices {} to Lethal Throwdown", pname(g, p), g.perm(f).name);
    crate::engine::zones::die(g, f, "sac")?;
    crate::ai::brain::do_cast_with(g, p, c, None, Ctx { target: Some(t), x: was_modified as i32, ..Ctx::default() })
}

/// destroy target creature or planeswalker; if the sacrificed creature was modified, draw a card
fn throwdown_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|&t| on_bf(g, t)) {
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
    }
    if ctx.x == 1 {
        draw(g, p, 1, false)?;
    }
    Ok("gy")
}

const SHEOLDRED: &str = "Sheoldred, the Apocalypse";

const BECKONER: &str = "Perigee Beckoner";
const DELVER: &str = "Phyrexian Delver";

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Melancholic Poet")?.cast = Some(poet_cast);
    let c = r.card(db, "Cost of Brilliance")?;
    c.resolve = Some(cost_resolve);
    c.hand_options = Some(cost_options);
    c.prio = Some(zero_prio);
    r.card(db, "Foolish Fate")?.resolve = Some(fate_resolve);
    r.card(db, "Vona's Hunger")?.resolve = Some(vona_resolve);
    let c = r.card(db, "Canyon Crawler")?;
    c.etb = Some(crawler_etb);
    c.hand_options = Some(crawler_options);
    r.card(db, "Mabel, Bitter Recluse")?.etb = Some(mabel_etb);
    let c = r.card(db, ROOFTOP)?;
    c.etb = Some(rooftop_etb);
    r.card(db, "Vault Plunderer")?.etb = Some(plunderer_etb);
    r.card(db, "Seymour Flux")?.upkeep = Some(seymour_upkeep);
    let c = r.card(db, "Al Bhed Salvagers")?;
    c.dies = Some(salvagers_dies);
    c.self_dies = Some(salvagers_self);
    c.sacrifice = Some(salvagers_token);
    *c = c.enter_trigger(crate::hooks::Event::Sacrifice); // an artifact token put into a graveyard from the battlefield
    let c = r.card(db, "Necrosquito")?;
    c.as_enters = Some(necro_as_enters);
    c.etb = Some(selfpt_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // a state registration (its size rule, enters with counters)
    c.self_pt = Some(necro_pt);
    c.dies = Some(necro_dies);
    c.sacrifice = Some(necro_token);
    *c = c.enter_trigger(crate::hooks::Event::Sacrifice); // an artifact token put into a graveyard from the battlefield
    r.card(db, "Callous Inspector")?.self_dies = Some(inspector_dies);
    let c = r.card(db, "Apex Witchstalker")?;
    c.etb = Some(apex_etb);
    c.self_dies = Some(apex_dies);
    c.hand_options = Some(apex_hand);
    let c = r.card(db, "Gravblade Heavy")?;
    c.etb = Some(selfpt_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // a state registration (its size rule, enters with counters)
    c.as_enters = Some(selfpt_as);
    c.self_pt = Some(gravblade_pt);
    c.sba = Some(gravblade_sba);
    c.grant_kw = Some(gravblade_kw);
    let c = r.card(db, "Ulna Alley Shopkeep")?;
    c.etb = Some(selfpt_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // a state registration (its size rule, enters with counters)
    c.as_enters = Some(selfpt_as);
    c.self_pt = Some(ulna_pt);
    let c = r.card(db, "Restless Bloodseeker // Bloodsoaked Reveler")?;
    c.etb = Some(selfpt_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // a state registration (its size rule, enters with counters)
    c.as_enters = Some(selfpt_as);
    c.self_pt = Some(bloodseeker_pt);
    c.end_step = Some(seeker_end);
    c.options = Some(seeker_options);
    let c = r.card(db, "End of the Hunt")?;
    c.resolve = Some(hunt_resolve);
    c.prio = Some(hunt_prio);
    let c = r.card(db, "Soul Enervation")?;
    c.etb = Some(enervation_etb);
    c.sba = Some(enervation_sba);
    r.card(db, "Phyrexian Delver")?.etb = Some(delver_etb);
    let c = r.card(db, BECKONER)?;
    c.etb = Some(beckoner_etb);
    c.end_step = Some(beckoner_end);
    let c = r.card(db, "Locust Spray")?;
    c.resolve = Some(spray_resolve);
    c.hand_options = Some(spray_options);
    c.prio = Some(zero_prio);
    let c = r.card(db, "Ribskiff")?;
    c.etb = Some(ribskiff_etb);
    c.crew = Some(ribskiff_crew);
    super::partials::at_once(c, Event::Crew, true);
    let c = r.card(db, "Tome of Legends")?;
    c.etb = Some(tome_etb);
    c.as_enters = Some(tome_as_enters);
    c.attack = Some(tome_attack);
    c.options = Some(tome_options);
    c.prio = Some(tome_prio);
    let c = r.card(db, "Diary of Dreams")?;
    c.cast = Some(diary_cast);
    c.options = Some(diary_options);
    c.prio = Some(tome_prio);
    let c = r.card(db, "Leech Collector // Bloodletting")?;
    c.gain_life = Some(leech_gain);
    c.first_gain_only = true;
    c.options = Some(leech_options);
    r.card(db, "Moseo, Vein's New Dean")?.end_step = Some(moseo_end);
    r.card(db, "Witch of the Moors")?.end_step = Some(witch_end);
    let c = r.card(db, DIAMOND_MARE)?;
    c.as_enters = Some(mare_as_enters);
    c.cast = Some(mare_cast);
    let c = r.card(db, "Lethal Throwdown")?;
    c.resolve = Some(throwdown_resolve);
    c.hand_options = Some(throwdown_options);
    c.prio = Some(zero_prio);
    register_upgrade(r, db)
}

// ------------------------------------------------------------------ the upgrade package (not in the list yet)
// Seizan, Perverter of Truth; Underworld Dreams; Dark Deal; Painful Lesson. JD may buy them; they are tested with
// `--swap`.
const SEIZAN: &str = "Seizan, Perverter of Truth";

/// Seizan: at the beginning of each player's upkeep, that player loses 2 life and draws two cards (life loss, not
/// damage; the draws fire Sheoldred, Underworld Dreams and every other draw hook)
fn seizan_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if !on_bf(g, src) || !g.player(p).alive {
        return Ok(());
    }
    lose_life(g, p, 2, Some(owner(g, src)), "other", Some(false))?;
    if g.player(p).alive {
        draw(g, p, 2, false)?;
    }
    Ok(())
}

/// Underworld Dreams: whenever an opponent draws a card, 1 damage to that player (damage: Glacial Chasm and the
/// other prevention in `lose_life` apply, since the kind "triggers" is a damage kind)
fn dreams_draw(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = owner(g, src);
    if p != o && on_bf(g, src) && g.player(p).alive {
        let ll = crate::engine::life::has_lifelink(g, src); // Fate Unraveler is a creature: Vito can give it lifelink
        let dealt = crate::engine::life::lose_life_dealt(g, p, 1, Some(o), "triggers", Some(true))?;
        crate::engine::life::lifelink(g, src, ll, dealt)?;
    }
    Ok(())
}

/// Painful Lesson: the target player draws two cards, then loses 2 life. No `ctx.face` means the caster is the target; a
/// named target that is dead or no longer targetable (hexproof) makes the spell fizzle: nothing happens, it goes to the
/// graveyard (it is never redirected to the caster)
fn lesson_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let q = ctx.face.unwrap_or(p);
    if !player_target_ok(g, p, c, q) {
        return Ok("gy");
    }
    draw(g, q, 2, false)?;
    if g.player(q).alive {
        lose_life(g, q, 2, Some(p), "other", Some(false))?;
    }
    Ok("gy")
}

fn lesson_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !plays(g, p, name_of(g, c)) || human(g, p) || post.is_none() || g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    if let Some(q) = drain_target(g, p, Some(c), 2) {
        let u = 4.8 + if crate::engine::life::would_die(g, q, 6) { 3.0 } else { 0.0 };
        return Ok(vec![Opt {
            utility: u,
            label: format!("Painful Lesson ({} draws two)", g.player(q).name),
            act: Some(Action::Plan { f: lesson_plan, arg: c.0 as i64 | (((q.0 as i64) + 1) << 16) }),
        }]);
    }
    let pl = g.player(p);
    if pl.life <= 6 || !crate::ai::guards::may_draw_keeping(g, p, 2, 6) {
        return Ok(vec![]);
    }
    let mut u = 3.0 + if pl.hand.len() <= 2 { 1.2 } else { 0.0 } - if pl.life < 12 { 1.0 } else { 0.0 };
    if pl.hand.len() >= 6 {
        u -= 1.5;
    }
    Ok(vec![Opt {
        utility: u,
        label: "Painful Lesson (draw two)".into(),
        act: Some(Action::Plan { f: lesson_plan, arg: c.0 as i64 }),
    }])
}

fn lesson_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId((arg & 0xffff) as u16);
    let face = match arg >> 16 {
        0 => p,
        k => PlayerId((k - 1) as u8),
    };
    // a plan made earlier is revalidated before anything is paid: a target that died or became untargetable fizzles the plan
    if !player_target_ok(g, p, c, face) {
        return Ok(false);
    }
    crate::ai::brain::do_cast_with(g, p, c, None, Ctx { face: Some(face), ..Ctx::default() })
}

/// can p's spell c (Damnable Pact, Painful Lesson) still target the player q: a live player, and not one with hexproof
/// (Shalai; p itself is always a legal target of its own spell)
pub(crate) fn player_target_ok(g: &Game, p: PlayerId, c: CardId, q: PlayerId) -> bool {
    may_target_player(g, p, q, g.db.get(c).colors)
}

/// Damnable Pact ({X}{B}{B}): target player draws X cards, then loses X life (X from `ctx.x`; the draws go through the
/// normal draw path, so Sheoldred, Underworld Dreams and Fate Unraveler fire; a target that died on the way loses nothing).
/// No `ctx.face` means the caster is the target; a named target that is dead or no longer targetable (hexproof) makes
/// the spell fizzle: nothing happens, it goes to the graveyard (it is never redirected to the caster)
fn pact_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let q = ctx.face.unwrap_or(p);
    if !player_target_ok(g, p, c, q) {
        return Ok("gy");
    }
    let x = ctx.x.max(0);
    if x > 0 {
        draw(g, q, x as u32, false)?;
        if g.player(q).alive {
            lose_life(g, q, x, Some(p), "other", Some(false))?;
        }
    }
    Ok("gy")
}

/// the most X the mana allows for Damnable Pact (0 when it can't be cast at all). The cost is `cost_of_x`; it never
/// falls as X grows, and an X that can be paid can be paid for every smaller X, so a binary search finds the largest
/// payable X without assuming the cost is linear in X (reducers let X run past the spare mana; Trinisphere and
/// K'rrik's life pips bend the line). 64 above the mana is far more than generic reducers can take off.
fn pact_max_x(g: &Game, p: PlayerId, c: CardId) -> i32 {
    if !castable(g, p, c, "hand") {
        return 0;
    }
    let total = total_mana_spell(g, p, c, false) as i32;
    let payable = |x: i32| {
        let (gn, pips) = cost_of_x(g, p, c, x);
        can_pay_price(g, p, c, gn, &pips, false)
    };
    if !payable(1) {
        return 0;
    }
    let (mut lo, mut hi) = (1, total.saturating_add(64).max(1));
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if payable(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// Damnable Pact as a main-phase play (own turn only: it is a sorcery; the deck's plan must `plays` it).
/// - A draw punisher out (Sheoldred, Underworld Dreams, Fate Unraveler): aim it at the lowest-life opponent whose library
///   is longer than X. Each card costs them the toll (Sheoldred 2, Dreams 1, Unraveler 1 each) plus 1 from the spell.
///   X is the most the spare mana allows, less when a smaller X already kills. A kill scores like `x_drain_option`
///   (7 on top); with no kill it is cast only for X >= 2 and a total loss of 10 or more, which is a real chunk of a
///   40-life table and worth the cards it hands over.
/// - Otherwise (no punisher out, or no opponent worth aiming at): never at an opponent (that only gives them cards).
///   At ourselves only when safe: X >= 2, X no more than half the library and at most 6, so the hand stays playable,
///   and life after paying X stays at 12 or more (7 with Sheoldred out: every card then gains 2 life and the spell
///   costs 1, so life rises by X).
fn pact_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !plays(g, p, name_of(g, c)) || human(g, p) || post.is_none() || g.active != Some(p) {
        return Ok(vec![]);
    }
    let xmax = pact_max_x(g, p, c);
    if xmax < 1 {
        return Ok(vec![]);
    }
    let toll = draw_toll(g, p);
    if toll > 0 {
        // each card costs the target our toll plus 1 for the spell, less the 2 their own Sheoldred gains them
        let per_of = |g: &Game, q: PlayerId| toll + 1 - if sheoldred_out(g, q) { 2 } else { 0 };
        // not a target whose life can't change (the drain would only hand them cards), that can't be targeted, or that
        // gains as much as it loses
        let opps: Vec<PlayerId> = g
            .opps(p)
            .filter(|&q| {
                player_target_ok(g, p, c, q)
                    && !g.player(q).life_locked
                    && g.player(q).library.len() as i32 > xmax
                    && per_of(g, q) >= 1
            })
            .collect();
        if let Some(q) = crate::engine::life::lowest_face(g, &opps) {
            let per = per_of(g, q);
            let life = g.player(q).life;
            let kills = crate::engine::life::would_die(g, q, xmax * per); // not through Platinum Angel or a locked total
            let x = if kills { ((life + per - 1) / per).max(1) } else { xmax };
            let total = (x * per).min(life.max(0));
            if kills || (x >= 2 && total >= 10) {
                let u = 1.5 + 0.12 * total as f64 + if kills { 7.0 } else { 0.0 };
                return Ok(vec![Opt {
                    utility: u,
                    label: format!("Damnable Pact ({} draws {x} and loses {total})", g.player(q).name),
                    act: Some(Action::Plan { f: pact_plan, arg: pact_pack(c, q.0 as i64 + 1, x) }),
                }]);
            }
        }
    }
    // no opponent worth aiming at: draw for ourselves. With Sheoldred out each card gains 2 life and the spell costs 1,
    // so life only rises and the floor is a margin against her being answered in response (7); otherwise it is 12.
    // An opponent's draw punishers (their Sheoldred 2, Underworld Dreams 1, Fate Unraveler 1, Orcish Bowmasters 1) cost
    // each card of ours more life, and their triggers resolve before our gains: with any out the floor is 12 and each card
    // counts its whole cost (the spell plus their toll), ignoring our own gain.
    // (the life the black pips cost with K'rrik out comes off first)
    // at the most X it could pay: the more X, the fewer {B} the mana covers, so that is the most life the pips cost
    let pips_life = phyrexian_life(g, p, c, &cost_of_x(g, p, c, xmax).1);
    let foe = foe_toll(g, p);
    let pl = g.player(p);
    let floor = if foe == 0 && sheoldred_out(g, p) { 7 } else { 12 };
    let x = xmax.min((pl.life - pips_life - floor) / (1 + foe)).min(pl.library.len() as i32 / 2).min(6);
    if x < 2 {
        return Ok(vec![]);
    }
    let mut u = 2.0 + 0.4 * x as f64 + if pl.hand.len() <= 2 { 1.2 } else { 0.0 };
    if pl.hand.len() >= 6 {
        u -= 1.5;
    }
    Ok(vec![Opt {
        utility: u,
        label: format!("Damnable Pact (draw {x})"),
        act: Some(Action::Plan { f: pact_plan, arg: pact_pack(c, 0, x) }),
    }])
}

/// the card (16 bits), the target (player index + 1, 0 = the caster; 16 bits) and X (the rest)
fn pact_pack(c: CardId, face: i64, x: i32) -> i64 {
    c.0 as i64 | (face << 16) | ((x as i64) << 32)
}

fn pact_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId((arg & 0xffff) as u16);
    let face = match (arg >> 16) & 0xffff {
        0 => p,
        k => PlayerId((k - 1) as u8),
    };
    let x = (arg >> 32) as i32;
    // a plan made earlier is revalidated before anything is paid: the card, the target, a new Silence, the mana
    if !g.player(p).hand.contains(&c) || x < 1 || !player_target_ok(g, p, c, face) || !castable(g, p, c, "hand") {
        return Ok(false);
    }
    let (gn, pips) = cost_of_x(g, p, c, x);
    if !crate::engine::mana::can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    // K'rrik: each {B} it left out of the mana is paid with 2 life
    if !crate::engine::mana::pay_price(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { face: Some(face), x, ..Ctx::default() })?;
    Ok(true)
}

/// Dark Deal: each player discards their whole hand, then draws that many cards minus one (discards first, for all,
/// then the draws, starting with the caster)
fn deal_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = g.players.len();
    let order: Vec<PlayerId> =
        (0..n).map(|k| PlayerId(((p.0 as usize + k) % n) as u8)).filter(|&q| g.player(q).alive).collect();
    let mut counts = vec![];
    for &q in &order {
        let hand = crate::engine::values::hand_proper(g, q); // exactly the cards discarded: not the exiled ones held in hand
        counts.push(hand.len());
        discard_cards(g, q, &hand)?;
    }
    for (&q, &k) in order.iter().zip(&counts) {
        if k > 1 {
            draw(g, q, (k - 1) as u32, false)?;
        }
    }
    Ok("gy")
}

/// the cards in the live opponents' hands
fn opp_hand_total(g: &Game, p: PlayerId) -> usize {
    g.opps(p).filter(|&q| g.player(q).alive).map(|q| g.player(q).hand.len()).sum()
}

fn deal_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !plays(g, p, name_of(g, c)) || human(g, p) || post.is_none() || g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    // each card an opponent redraws costs them 2; keep it for when they hold plenty and we hold little
    let mine = g.player(p).hand.len().saturating_sub(1);
    let theirs = opp_hand_total(g, p);
    if !sheoldred_out(g, p) || theirs < 4 || mine > 3 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 5.0 + (theirs as f64 - 4.0) * 0.3,
        label: "Dark Deal".into(),
        act: Some(Action::Plan { f: deal_plan, arg: c.0 as i64 }),
    }])
}

fn deal_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    crate::ai::brain::do_cast_with(g, p, CardId((arg & 0xffff) as u16), None, Ctx::default())
}

// ------------------------------------------------------------------ the second upgrade package (not in the list yet)
// Howling Mine, Temple Bell, Fate Unraveler, Peer into the Abyss, Geier Reach Sanitarium, Ambition's Cost, Syphon
// Mind. The draw punishers' activations are offered when a plan's `plays` lists the card.
const MINE: &str = "Howling Mine";
const BELL: &str = "Temple Bell";
const ATLAS: &str = "Otherworld Atlas";
const UNRAVELER: &str = "Fate Unraveler";
const PEER: &str = "Peer into the Abyss";
const GEIER: &str = "Geier Reach Sanitarium";
const MIKOKORO: &str = "Mikokoro, Center of the Sea";

/// the untapped, phased-in permanents named `name` that p controls
fn count_named(g: &Game, p: PlayerId, name: &str) -> i32 {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && !g.perm(m).phased && &*g.perm(m).name == name).count()
        as i32
}

/// what each card an opponent draws costs them while p's draw punishers are out: Sheoldred 2, Underworld Dreams 1,
/// Fate Unraveler 1 (each copy)
fn draw_toll(g: &Game, p: PlayerId) -> i32 {
    (if sheoldred_out(g, p) { 2 } else { 0 }) + count_named(g, p, "Underworld Dreams") + count_named(g, p, UNRAVELER)
}

/// what each card p draws costs p while the opponents' draw punishers are out (see `draw_toll`; an Orcish Bowmasters pings
/// for an extra draw, 1 each)
fn foe_toll(g: &Game, p: PlayerId) -> i32 {
    g.opps(p).map(|q| draw_toll(g, q) + count_named(g, q, "Orcish Bowmasters")).sum()
}

/// one more draw would kill an opponent
fn draw_kills(g: &Game, p: PlayerId) -> bool {
    let toll = draw_toll(g, p);
    toll > 0 && g.opps(p).any(|q| crate::engine::life::would_die(g, q, toll) && !g.player(q).library.is_empty())
}

/// Howling Mine: at the beginning of each player's draw step, if it is untapped, that player draws an additional card.
/// Called by the draw step (engine/turn.rs) for the active player p; every untapped Mine on the table counts.
pub fn howling_mines(g: &mut Game, p: PlayerId) -> Res {
    let mines: Vec<PermId> = g
        .players
        .iter()
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.tapped && !x.phased && !x.neutered && &*x.name == MINE
        })
        .collect();
    for m in mines {
        if !g.player(p).alive {
            break;
        }
        if on_bf(g, m) && !g.perm(m).tapped {
            crate::glog!(g, "    Howling Mine: {} draws an additional card", pname(g, p));
            draw(g, p, 1, false)?;
        }
    }
    Ok(())
}

/// the players in turn order starting with the active player (or p)
fn apnap(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    let n = g.players.len();
    let a = g.active.unwrap_or(p).0 as usize;
    (0..n).map(|k| PlayerId(((a + k) % n) as u8)).filter(|&q| g.player(q).alive).collect()
}

/// Temple Bell: {T}: each player draws a card (the active player first)
fn bell_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !on_bf(g, src) || g.perm(src).tapped || g.perm(src).phased {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} taps Temple Bell: each player draws a card", pname(g, p));
    ability_run(g, p, Some(src), None, "each player draws a card", Some(3.0), None, |g| {
        for q in apnap(g, p) {
            draw(g, q, 1, false)?;
        }
        Ok(())
    })?;
    Ok(true)
}

/// tap the Bell / use the Sanitarium or Mikokoro: only while a draw punisher is out, at the end of an opponent's turn
/// (post: None), or in a main phase when it kills. None: don't.
fn punish_window_utility(g: &Game, p: PlayerId, post: Option<bool>, card: &str) -> Option<f64> {
    if !plays(g, p, card) || human(g, p) || draw_toll(g, p) == 0 || !crate::ai::guards::may_draw_keeping(g, p, 1, 4) {
        return None;
    }
    match post {
        None => Some(3.0),
        Some(_) if g.active == Some(p) && draw_kills(g, p) => Some(7.0),
        Some(_) => None,
    }
}

fn bell_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if owner(g, src) != p || !x.on_bf || x.tapped || x.phased || x.neutered {
        return Ok(vec![]);
    }
    // a person decides when to tap it; the AI only in the punisher windows
    let u = if human(g, p) {
        0.0
    } else {
        let Some(u) = punish_window_utility(g, p, post, g.perm(src).name) else { return Ok(vec![]) };
        u
    };
    Ok(vec![Opt {
        utility: u,
        label: "Temple Bell: each player draws".into(),
        act: Some(Action::Ability { src, f: bell_go, arg: 0 }),
    }])
}

/// Otherworld Atlas: {T}: put a charge counter on it. {T}: each player draws a card for each charge counter on it (the
/// active player first). `arg` 0 adds a counter, 1 draws.
pub(crate) fn atlas_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    if !on_bf(g, src) || g.perm(src).tapped || g.perm(src).phased {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let k = g.perm(src).data.int(DataKey::Charge);
    if arg == 0 {
        if crate::human::is_human(g, p) {
            // a person's ability goes on the stack (Rings of Brighthearth / Peter Parker's Camera copy it); the AI's
            // resolves at once, as it always did
            ability_run(g, p, Some(src), None, "a charge counter", Some(3.0), None, |g| {
                let k = g.perm(src).data.int(DataKey::Charge);
                g.perm_mut(src).data.set(DataKey::Charge, Val::Int(k + 1));
                crate::glog!(g, "  {} taps Otherworld Atlas: a charge counter ({})", pname(g, p), k + 1);
                Ok(())
            })?;
            return Ok(true);
        }
        g.perm_mut(src).data.set(DataKey::Charge, Val::Int(k + 1));
        crate::glog!(g, "  {} taps Otherworld Atlas: a charge counter ({})", pname(g, p), k + 1);
        return Ok(true);
    }
    crate::glog!(g, "  {} taps Otherworld Atlas: each player draws {}", pname(g, p), k);
    if k > 0 {
        ability_run(g, p, Some(src), None, "each player draws a card for each charge counter", Some(3.0), None, |g| {
            for q in apnap(g, p) {
                draw(g, q, k as u32, false)?;
            }
            Ok(())
        })?;
    }
    Ok(true)
}

/// the Atlas: draw in the Bell's windows once it has 2 counters (or 1 that kills); otherwise add a counter at the end
/// of an opponent's turn, punisher out or not
fn atlas_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if owner(g, src) != p || !x.on_bf || x.tapped || x.phased || x.neutered {
        return Ok(vec![]);
    }
    if !plays(g, p, g.perm(src).name) || human(g, p) {
        return Ok(vec![]);
    }
    let k = x.data.int(DataKey::Charge);
    let toll = draw_toll(g, p) as i64;
    let kills = toll > 0 && k > 0 && g.opps(p).any(|q| g.player(q).life as i64 <= toll * k);
    let safe = g.player(p).library.len() as i64 >= k + 4;
    if k > 0 && safe && (k >= 2 || kills) {
        if let Some(u) = punish_window_utility(g, p, post, g.perm(src).name).or(if kills && g.active == Some(p) {
            Some(7.0)
        } else {
            None
        }) {
            return Ok(vec![Opt {
                utility: u,
                label: format!("Otherworld Atlas: each player draws {k}"),
                act: Some(Action::Ability { src, f: atlas_go, arg: 1 }),
            }]);
        }
    }
    if post.is_none() && g.active != Some(p) {
        return Ok(vec![Opt {
            utility: 1.0,
            label: "Otherworld Atlas: a charge counter".into(),
            act: Some(Action::Ability { src, f: atlas_go, arg: 0 }),
        }]);
    }
    Ok(vec![])
}

/// Geier Reach Sanitarium: {2}, {T}: each player draws a card, then discards a card (all the draws, then all the
/// discards, the active player first)
fn geier_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    draw_land_options(g, l, p, post, 0.2, "Geier Reach Sanitarium: each player draws, then discards", geier_go)
}

/// Mikokoro, Center of the Sea: {2}, {T}: each player draws a card (the active player first). Ranked just above the
/// Sanitarium: the opponents keep the card.
fn mikokoro_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    draw_land_options(g, l, p, post, 0.1, "Mikokoro, Center of the Sea: each player draws", mikokoro_go)
}

/// a {2}, {T} land whose activation makes each player draw: offered in the Bell's windows, with spare mana
fn draw_land_options(
    g: &mut Game,
    l: PermId,
    p: PlayerId,
    post: Option<bool>,
    below_bell: f64,
    label: &str,
    go: fn(&mut Game, PlayerId, i64) -> Res<bool>,
) -> Res<Vec<Opt>> {
    if g.perm(l).tapped || !g.player(p).lands.contains(&l) {
        return Ok(vec![]);
    }
    let Some(u) = punish_window_utility(g, p, post, g.perm(l).name) else { return Ok(vec![]) };
    if !can_pay_without(g, p, l, 2, "") {
        return Ok(vec![]);
    }
    Ok(vec![Opt { utility: u - below_bell, label: label.into(), act: Some(Action::Plan { f: go, arg: l.0 as i64 }) }])
}

pub(crate) fn geier_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    draw_land_go(g, p, PermId(arg as u32), true)
}

pub(crate) fn mikokoro_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    draw_land_go(g, p, PermId(arg as u32), false)
}

/// pay {2}, tap the land, then each player draws a card (and with `loot`, all the draws, then each discards one)
fn draw_land_go(g: &mut Game, p: PlayerId, l: PermId, loot: bool) -> Res<bool> {
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !pay_without(g, p, l, 2, "")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    let (name, what) =
        if loot { (GEIER, "each player draws, then discards") } else { (MIKOKORO, "each player draws a card") };
    crate::glog!(g, "  {} uses {}", pname(g, p), name);
    let cd = g.perm(l).card();
    ability_run(g, p, None, Some(cd), what, Some(3.0), None, |g| {
        let order = apnap(g, p);
        for &q in &order {
            draw(g, q, 1, false)?;
        }
        if loot {
            for &q in &order {
                if g.player(q).alive && !g.player(q).hand.is_empty() {
                    discard_worst(g, q, 1)?;
                }
            }
        }
        Ok(())
    })?;
    Ok(true)
}

/// Peer into the Abyss: the target draws half their library (rounded up) and loses half their life (rounded up,
/// worked out after the draws)
fn peer_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let q = ctx.face.unwrap_or(p);
    if !player_target_ok(g, p, c, q) {
        return Ok("gy"); // the target died or became untargetable: the spell fizzles (never redirected to the caster)
    }
    let n = g.player(q).library.len().div_ceil(2) as u32;
    draw(g, q, n, false)?;
    let life = g.player(q).life;
    if g.player(q).alive && life > 0 {
        lose_life(g, q, (life + 1) / 2, Some(p), "other", Some(false))?;
    }
    Ok("gy")
}

/// would Peer kill q: the draws cost `toll` life each, then half of what is left (rounded up) goes
fn peer_kills(g: &Game, q: PlayerId, toll: i32) -> bool {
    let draws = g.player(q).library.len().div_ceil(2) as i32;
    !g.player(q).life_locked && g.player(q).life - draws * toll <= 1
}

fn peer_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !plays(g, p, name_of(g, c)) || human(g, p) || post.is_none() || g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    let toll = draw_toll(g, p);
    if toll > 0 {
        let victims: Vec<PlayerId> =
            g.opps(p).filter(|&q| player_target_ok(g, p, c, q) && peer_kills(g, q, toll)).collect();
        if let Some(q) = min_by(&victims, |q| g.player(q).life as f64) {
            return Ok(vec![Opt {
                utility: 12.0,
                label: format!("Peer into the Abyss ({} draws half their library and dies)", g.player(q).name),
                act: Some(Action::Plan { f: lesson_plan, arg: c.0 as i64 | (((q.0 as i64) + 1) << 16) }),
            }]);
        }
    }
    // no kill: draw half our own library only with plenty of both library and life (the margin of thirty is a choice
    // of play, kept only where an empty library loses)
    let pl = g.player(p);
    if pl.library.len() < 30 && crate::ai::guards::library_reserve(g, p) > 0 || pl.life < 30 || pl.hand.len() > 2 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.5,
        label: "Peer into the Abyss (draw half our library)".into(),
        act: Some(Action::Plan { f: lesson_plan, arg: c.0 as i64 }),
    }])
}

/// Ambition's Cost: you draw three cards and lose 3 life
fn ambition_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    draw(g, p, 3, false)?;
    lose_life(g, p, 3, Some(p), "other", Some(false))?;
    Ok("gy")
}

/// Syphon Mind: each other player discards a card (their choice); you draw a card for each one that did
fn syphon_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mut n = 0;
    for q in g.opps(p).collect::<Vec<_>>() {
        let before = g.player(q).hand.len();
        if before > 0 {
            discard_worst(g, q, 1)?;
            n += before.saturating_sub(g.player(q).hand.len());
        }
    }
    if n > 0 {
        draw(g, p, n as u32, false)?;
    }
    Ok("gy")
}

pub fn register_upgrade(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, SEIZAN)?;
    c.upkeep = Some(seizan_upkeep);
    super::partials::at_once(c, Event::Upkeep, true);
    let c = r.card(db, "Underworld Dreams")?;
    c.draw = Some(dreams_draw);
    super::partials::at_once(c, Event::Draw, true);
    let c = r.card(db, "Dark Deal")?;
    c.resolve = Some(deal_resolve);
    c.hand_options = Some(deal_options);
    c.prio = Some(zero_prio);
    let c = r.card(db, "Painful Lesson")?;
    c.resolve = Some(lesson_resolve);
    c.hand_options = Some(lesson_options);
    c.prio = Some(zero_prio);
    let c = r.card(db, "Damnable Pact")?;
    c.resolve = Some(pact_resolve);
    c.hand_options = Some(pact_options);
    c.prio = Some(zero_prio);
    let c = r.card(db, UNRAVELER)?;
    c.draw = Some(dreams_draw);
    super::partials::at_once(c, Event::Draw, true);
    r.card(db, BELL)?.options = Some(bell_options);
    r.card(db, ATLAS)?.options = Some(atlas_options);
    r.card(db, GEIER)?.land_options = Some(geier_options);
    r.card(db, MIKOKORO)?.land_options = Some(mikokoro_options);
    r.card(db, TOWER)?.land_options = Some(tower_options);
    let c = r.card(db, PEER)?;
    c.resolve = Some(peer_resolve);
    c.hand_options = Some(peer_options);
    c.prio = Some(zero_prio);
    r.card(db, "Ambition's Cost")?.resolve = Some(ambition_resolve);
    r.card(db, "Syphon Mind")?.resolve = Some(syphon_resolve);
    r.card(db, MINE)?;
    register_seph(r, db)?;
    Ok(())
}

// ------------------------------------------------------------------ Sephiroth, Fabled SOLDIER // One-Winged Angel
pub const SEPH: &str = "Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel";

/// the creatures p would sacrifice to Sephiroth: never the commander, nothing worth more than a card and a drain
fn seph_fodder(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let mut v: Vec<PermId> = my_creatures(g, p)
        .into_iter()
        .filter(|&m| {
            m != src
                && !super::common::is_sac_outlet(&g.perm(m).name)
                && !g.perm(m).is_cmd
                && !sheoldred_perm(g, m)
                && !crate::engine::values::no_sac(g, m)
                && crate::engine::zones::sac_worth(g, m) < 2.2
        })
        .collect();
    v.sort_by(|&a, &b| {
        crate::engine::zones::sac_worth(g, a).partial_cmp(&crate::engine::zones::sac_worth(g, b)).unwrap()
    });
    v
}

fn sheoldred_perm(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| g.db.get(c).tags.has(Tag::SheoA))
}

/// Whenever Sephiroth enters or attacks, you may sacrifice another creature (any number, once it is One-Winged Angel);
/// draw a card for each
fn seph_sacrifice(g: &mut Game, src: PermId) -> Res {
    let p = owner(g, src);
    if human(g, p) {
        return seph_sacrifice_human(g, p, src);
    }
    if g.player(p).library.is_empty() {
        return Ok(());
    }
    let fodder = seph_fodder(g, p, src);
    let n = if flipped(g, src) { fodder.len() } else { fodder.len().min(1) };
    if n == 0 || !trigger_window(g, p, Some(src), "sacrifice creatures to draw", Some(2.0))? {
        return Ok(());
    }
    let mut done = 0;
    for &m in fodder.iter().take(n) {
        if on_bf(g, m) {
            crate::glog!(g, "    {} sacrifices {} to Sephiroth", pname(g, p), g.perm(m).name);
            crate::engine::zones::die(g, m, "sac")?;
            done += 1;
        }
    }
    if done > 0 && g.player(p).alive {
        g.player_mut(p).stat("sf_seph_draws", done as i64);
        draw(g, p, done, false)?;
    }
    Ok(())
}

/// the person's choice for the same trigger: another creature to sacrifice, or none (any number, one at a time,
/// once it is One-Winged Angel); a card for each
fn seph_sacrifice_human(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let many = flipped(g, src);
    let others = |g: &Game| -> Vec<PermId> { my_creatures(g, p).into_iter().filter(|&m| m != src).collect() };
    if others(g).is_empty() || !trigger_window(g, p, Some(src), "sacrifice creatures to draw", Some(2.0))? {
        return Ok(());
    }
    let mut done = 0;
    loop {
        let cands = others(g);
        if cands.is_empty() {
            break;
        }
        let labels: Vec<String> =
            cands.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
        let prompt = if many {
            format!("Sephiroth: sacrifice another creature to draw a card ({done} so far; any number)")
        } else {
            "Sephiroth: you may sacrifice another creature. If you do, draw a card.".to_string()
        };
        let cancel = if done == 0 { "don't sacrifice" } else { "done" };
        let Some(k) = crate::human::choices::choose(g, p, "choose", &prompt, &labels, Some(cancel), None)? else {
            break;
        };
        crate::glog!(g, "    {} sacrifices {} to Sephiroth", pname(g, p), g.perm(cands[k]).name);
        crate::engine::zones::die(g, cands[k], "sac")?;
        done += 1;
        if !many || !g.player(p).alive {
            break;
        }
    }
    if done > 0 && g.player(p).alive {
        g.player_mut(p).stat("sf_seph_draws", done as i64);
        draw(g, p, done, false)?;
    }
    Ok(())
}

fn seph_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.selfpt = true;
        if on_bf(g, src) {
            seph_sacrifice(g, src)?;
        }
    }
    Ok(())
}

fn seph_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p == owner(g, src) && on_bf(g, src) && atk.contains(&src) {
        seph_sacrifice(g, src)?;
    }
    Ok(vec![])
}

/// target opponent (the one with the least life) loses 1 life and p gains 1
fn seph_drain(g: &mut Game, p: PlayerId) -> Res {
    // practice mode: "target opponent" is the person's pick, not the one with the least life
    let picked = if human(g, p) {
        crate::human::gaps_t2::pick_opponent(g, p, "Sephiroth", crate::cards::Colors::from_letters("B"))?
    } else {
        None
    };
    if let Some(q) = picked.or_else(|| weakest_opp(g, p)) {
        lose_life(g, q, 1, Some(p), "drain", Some(false))?;
    }
    gain(g, p, 1)
}

/// Whenever another creature dies, drain 1; the fourth time that resolves in a turn, Sephiroth transforms and its
/// controller gets the emblem
fn seph_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if m == src || !g.is_creature(m) || flipped(g, src) || !on_bf(g, src) {
        return Ok(());
    }
    let p = owner(g, src);
    if !trigger_window(g, p, Some(src), "drain 1", Some(1.0))? {
        return Ok(());
    }
    seph_drain(g, p)?;
    let st = g.turn_stamp();
    let n = match g.perm(src).data.get(DataKey::SephTimes) {
        Some(Val::List(l)) if matches!(l.first(), Some(Val::Stamp(s)) if *s == st) => l.get(1).map_or(0, Val::int),
        _ => 0,
    } + 1;
    g.perm_mut(src).data.set(DataKey::SephTimes, Val::List(vec![Val::Stamp(st), Val::Int(n)]));
    if n == 4 && on_bf(g, src) {
        g.perm_mut(src).data.set(DataKey::Flipped, Val::Bool(true));
        g.player_mut(p).stat("seph_flips", 1);
        if g.player(p).stats.get("sf_flips").copied().unwrap_or(0) == 0 {
            g.player_mut(p).stat("sf_first_flips", 1);
            let round = g.round as i64;
            g.player_mut(p).stat("sf_first_flip_round", round);
        }
        g.player_mut(p).stat("sf_flips", 1);
        if g.player(p).key == "sephfs" {
            let t = g.player(p).turns;
            g.player_mut(p).milestone.entry("sephfs").or_insert(t); // the plan report: the turn he first flipped
        }
        g.player_mut(p).emblems.push("seph");
        g.selfpt = true;
        crate::glog!(
            g,
            "  Sephiroth transforms into One-Winged Angel; {} gets an emblem (creature dies: drain 1)",
            pname(g, p)
        );
    }
    Ok(())
}

/// the emblem: whenever a creature dies, its owner's controller drains 1 for each Sephiroth emblem (run from
/// engine::zones::die_triggers through cardcode::emblem_dies)
pub fn seph_emblem_dies(g: &mut Game) -> Res {
    for i in 0..g.players.len() {
        let p = PlayerId(i as u8);
        let n = g.player(p).emblems.iter().filter(|&&e| e == "seph").count();
        for _ in 0..n {
            if g.player(p).alive {
                g.player_mut(p).stat("sf_emblem_drains", 1);
                seph_drain(g, p)?;
            }
        }
    }
    Ok(())
}

fn seph_pt(g: &Game, _p: PlayerId, m: PermId) -> (i32, i32) {
    if flipped(g, m) { (2, 2) } else { (0, 0) }
}

fn seph_kw(g: &Game, src: Src, m: PermId, k: Sym) -> bool {
    m == src && k == "flying" && flipped(g, src)
}

/// what the next creature death is worth beyond common's table: Sephiroth's drain (every death once he is out, one
/// per emblem after he flips) and the turn the fourth drain is next, which flips him
pub fn seph_flip_bonus(g: &Game, p: PlayerId) -> f64 {
    let emblems = g.player(p).emblems.iter().filter(|&&e| e == "seph").count() as f64;
    let seph = g
        .player(p)
        .perms
        .iter()
        .copied()
        .find(|&m| g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == SEPH) && !g.perm(m).phased && !flipped(g, m));
    let drains = emblems + if seph.is_some() { 1.0 } else { 0.0 };
    let mut v = drains * g.opps(p).count() as f64 * 0.8;
    if let Some(s) = seph {
        let st = g.turn_stamp();
        let n = match g.perm(s).data.get(DataKey::SephTimes) {
            Some(Val::List(l)) if matches!(l.first(), Some(Val::Stamp(x)) if *x == st) => l.get(1).map_or(0, Val::int),
            _ => 0,
        };
        v += match n {
            3 => 3.0, // the next death flips him: the emblem drains on every death from then on
            2 => 0.5,
            _ => 0.0,
        };
    }
    v
}

// ------------------------------------------------------------------ Phyrexian Tower
const TOWER: &str = "Phyrexian Tower";

/// the creature p would sacrifice to the Tower: the cheapest that isn't the commander, a death payoff or worth more
/// than a card
fn tower_fodder(g: &Game, p: PlayerId) -> Option<PermId> {
    let v: Vec<PermId> = my_creatures(g, p)
        .into_iter()
        .filter(|&m| {
            !g.perm(m).is_cmd
                && !sheoldred_perm(g, m)
                && !super::common::is_payoff(g, m)
                && !crate::engine::values::no_sac(g, m)
                && crate::engine::zones::sac_worth(g, m) < 2.2
        })
        .collect();
    min_by(&v, |m| crate::engine::zones::sac_worth(g, m))
}

/// {T}, Sacrifice a creature: Add {B}{B}. Offered when a death payoff makes the sacrifice worth it (the same test as
/// common's outlets), or on p's own turn when the extra mana puts a spell in hand within reach
fn tower_options(g: &mut Game, l: PermId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(l).tapped || !g.player(p).lands.contains(&l) || human(g, p) {
        return Ok(vec![]);
    }
    let Some(m) = tower_fodder(g, p) else { return Ok(vec![]) };
    let worth = crate::engine::zones::sac_worth(g, m);
    let payoff = super::common::death_value(g, p, None) - 1.5 * worth;
    let mana = g.active == Some(p) && worth < 1.5 && super::common::mana_needed_now(g, p, 1);
    let u = if mana { 2.0f64.max(1.0 + payoff) } else { 1.0 + payoff };
    if !mana && payoff < 1.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: u,
        label: format!("Phyrexian Tower: sacrifice {} for {{B}}{{B}}", g.perm(m).name),
        act: Some(Action::Plan { f: tower_go, arg: l.0 as i64 }),
    }])
}

fn tower_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if g.perm(l).tapped || !g.player(p).lands.contains(&l) {
        return Ok(false);
    }
    let Some(m) = tower_fodder(g, p) else { return Ok(false) };
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} sacrifices {} to Phyrexian Tower", pname(g, p), g.perm(m).name);
    crate::engine::zones::die(g, m, "sac")?;
    g.player_mut(p).mana.add(Kind::B, 2);
    Ok(true)
}

fn register_seph(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, SEPH)?;
    c.etb = Some(seph_etb);
    c.as_enters = Some(selfpt_as);
    c.attack = Some(seph_attack);
    c.dies = Some(seph_dies);
    c.self_pt = Some(seph_pt);
    c.grant_kw = Some(seph_kw);
    Ok(())
}
