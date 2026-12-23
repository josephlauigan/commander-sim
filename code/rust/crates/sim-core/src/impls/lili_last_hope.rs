//! Liliana, the Last Hope ({1}{B}{B}, loyalty 3), a card-code walker (`dsl = []`): the AI's list is `LAST_HOPE` here, a
//! person's is in `human/walkers.rs` (both call the effects below). Design: `/tmp/handoff/opus-lili-exigent-design.md`.
//!
//! - **+1: up to one target creature gets -2/-1 until your next turn.** The target is committed on activation (CR 602.2b,
//!   `plus_go`: the Elspeth, Knight-Errant pattern), kept through any response, and is checked again as the ability
//!   resolves: a creature that is gone, phased out, hexproof, shrouded or protected from black by then is not shrunk and
//!   nothing else is. Ward is paid as it resolves (`ward::pay_ward`), or the ability is countered (the loyalty stays
//!   paid). "Up to one" lets her tick up with no target. The change is `DataKey::PtUntil` on the creature, read by
//!   `chars::power` and `chars::toughness` (`until_pt`): it holds while the caster's turn count is the one it was made on
//!   (it ends as the caster's next turn begins). A caster who has left the game has no more turns: the change then holds
//!   until the round after the one it was made in reaches the caster's seat, where the next turn would have begun (CR 800.4m,
//!   `pt_holds`). A creature left at toughness 0 or less dies as a state-based action (indestructible included).
//! - **-2: mill two cards, then you may return a creature card from your graveyard to your hand.** The mill goes through
//!   `zones::mill` (`Event::CardsToGy`: Syr Konrad pings), then the choice is made, so a card just milled can be chosen.
//!   The mill's triggers wait until the ability has finished (`hold_triggers`, CR 603.3: they go on the stack afterwards).
//!   The AI declines when nothing in the graveyard scores `LH_RETURN_MIN`; a person may return none.
//! - **-7: an emblem** ("at the beginning of your end step, create X 2/2 black Zombie creature tokens, where X is two plus
//!   the number of Zombies you control"): `Player::emblems`, one trigger per emblem at the beginning of its controller's
//!   end step (`turn::end_step` calls `emblem_end_step`); X is counted as each trigger resolves, so a second emblem counts
//!   the first one's tokens.
//!
//! The AI's numbers are PROVISIONAL (named consts, to be tuned from the paired run).

use super::common::{WalkerAb, walker, walker_options, walker_pay_run};
use super::mine::loop_need;
use super::self_mill::{LILI, LILI_LIBRARY_FLOOR, exhaust_score};
use super::vondam_elspeth::may_target;
use crate::cards::CardDb;
use crate::engine::stack::trigger_window;
use crate::engine::values::{colors_of, epow, etgh, has_type, protected_from, pval};
use crate::engine::zones::mill;
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

pub const LAST_HOPE_NAME: &str = "Liliana, the Last Hope";
/// the emblem the -7 gives (`Player::emblems`)
pub const EMBLEM: &str = "lili_last_hope";

// ------------------------------------------------------------------ the AI's numbers (all PROVISIONAL)
/// PROVISIONAL: the +1 on a creature the -1 toughness kills is worth `min(pval, LH_KILL_CAP)` ...
pub const LH_KILL_CAP: f64 = 6.0;
/// PROVISIONAL: ... and a kill of a creature worth less than this is not worth aiming at
pub const LH_KILL_MIN: f64 = 1.5;
/// PROVISIONAL: the +1 on the opposing creature that hits hardest (its -2 power protects her loyalty)
pub const LH_SHRINK_UTIL: f64 = 1.5;
/// PROVISIONAL: the +1 with no target, only for the loyalty
pub const LH_TICK_UTIL: f64 = 1.0;
/// PROVISIONAL: the -2's value is this share of the returned card's score (the card must be recast)
pub const LH_RETURN_SHARE: f64 = 0.6;
/// PROVISIONAL: the -2 is worth this much more with Syr Konrad out (the mill pings)
pub const LH_KONRAD_BONUS: f64 = 0.5;
/// PROVISIONAL: the AI returns a card only when it scores at least this
pub const LH_RETURN_MIN: f64 = 3.0;
/// PROVISIONAL: at 2 loyalty the -2 kills her: the card must score at least this
pub const LH_DYING_MIN: f64 = 6.0;
/// PROVISIONAL: the -7's value (as other ultimates)
pub const LH_ULT_UTIL: f64 = 9.0;
/// PROVISIONAL: with Liliana the Repentant out the AI uses the -7 only with this many cards in the library per token
/// the first trigger makes (two mills each), plus `LH_ULT_MARGIN`
pub const LH_ULT_PER_TOKEN: usize = 2;
pub const LH_ULT_MARGIN: usize = 10;
/// PROVISIONAL: Liliana the Repentant's exhaust scores a returned Last Hope like an engine card
pub const SC_LAST_HOPE: f64 = 5.0;

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

// ================================================================== -2/-1 until your next turn
/// does a change made by `q` on its turn number `t`, in round `round`, still hold: while `q` is in the game, until its turn
/// count moves on (its next turn begins); once `q` has left the game it has no more turns, so until the place in the turn
/// order where its next turn would begin (the round after, at its seat: CR 800.4m)
fn pt_holds(g: &Game, q: PlayerId, t: i64, round: i64) -> bool {
    if g.player(q).alive {
        return g.player(q).turns as i64 == t;
    }
    // `turn_round`, not `round`: `round` moves on before the end-of-turn window ahead of seat 0, while `active` still
    // names the last turn's player (that window is before the turn that would have begun, so it still holds)
    let r = g.turn_round as i64;
    r <= round || (r == round + 1 && g.active.is_some_and(|a| a.0 < q.0))
}

/// the change `DataKey::PtUntil` puts on m now: (power, toughness). An entry is `[caster, the caster's turn count it was
/// made on, the round it was made in, power, toughness]`; it holds as `pt_holds` says.
pub fn until_pt(g: &Game, m: PermId) -> (i32, i32) {
    let Some(Val::List(v)) = g.perm(m).data.get(DataKey::PtUntil) else { return (0, 0) };
    let (mut dp, mut dt) = (0i32, 0i32);
    for e in v.chunks_exact(5) {
        if let [Val::Player(q), Val::Int(t), Val::Int(r), Val::Int(a), Val::Int(b)] = e
            && pt_holds(g, *q, *t, *r)
        {
            dp = dp.saturating_add(*a as i32);
            dt = dt.saturating_add(*b as i32);
        }
    }
    (dp, dt)
}

/// m gets (dp, dt) until `caster`'s next turn (entries that have ended are dropped as a new one is added)
pub fn pt_until_next_turn(g: &mut Game, caster: PlayerId, m: PermId, dp: i32, dt: i32) {
    let turns = g.player(caster).turns as i64;
    let mut v: Vec<Val> = match g.perm(m).data.get(DataKey::PtUntil) {
        Some(Val::List(v)) => v
            .chunks_exact(5)
            .filter(|e| matches!(e, [Val::Player(q), Val::Int(t), Val::Int(r), ..] if pt_holds(g, *q, *t, *r)))
            .flatten()
            .cloned()
            .collect(),
        _ => vec![],
    };
    v.extend([
        Val::Player(caster),
        Val::Int(turns),
        Val::Int(g.round as i64),
        Val::Int(dp as i64),
        Val::Int(dt as i64),
    ]);
    g.perm_mut(m).data.set(DataKey::PtUntil, Val::List(v));
    g.bf_ver += 1;
}

/// can `p`'s Liliana `src` still target creature t: it is a creature on the battlefield that p may target (hexproof and
/// shroud respected), not protected from black
pub fn plus_legal(g: &Game, p: PlayerId, src: PermId, t: PermId) -> bool {
    g.is_creature(t) && may_target(g, p, t) && !protected_from(g, t, colors_of(g, src))
}

/// the +1 as it resolves on target t: it must still be a legal target and any ward is paid, else nothing happens
pub fn plus_resolve(g: &mut Game, p: PlayerId, src: PermId, t: PermId) -> Res {
    if plus_legal(g, p, src, t) && crate::engine::ward::pay_ward(g, p, t)? {
        pt_until_next_turn(g, p, t, -2, -1);
        crate::glog!(g, "    {} gets -2/-1 until {}'s next turn", g.perm(t).name, g.player(p).name);
        crate::engine::life::check_state(g)?;
    }
    Ok(())
}

/// the AI's +1 target and what it is worth: the opposing creature the -1 toughness kills (worth `min(pval, cap)`), else
/// the opposing creature that hits hardest, else none. Never one of its own creatures; ward must be affordable.
fn plus_target(g: &Game, p: PlayerId, src: PermId) -> (Option<PermId>, f64) {
    let cands: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.creature_field(q).copied().collect::<Vec<_>>())
        .filter(|&t| plus_legal(g, p, src, t) && crate::engine::ward::ward_affordable(g, p, t, 0, ""))
        .collect();
    let kill = cands
        .iter()
        .copied()
        .filter(|&t| etgh(g, t) <= 1 && pval(g, t) >= LH_KILL_MIN)
        .max_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)));
    if let Some(t) = kill {
        return (Some(t), pval(g, t).min(LH_KILL_CAP));
    }
    let hit = cands
        .iter()
        .copied()
        .filter(|&t| epow(g, t) >= 1 && !g.perm(t).noatk)
        .max_by(|&a, &b| (epow(g, a) as f64 + 0.1 * pval(g, a)).total_cmp(&(epow(g, b) as f64 + 0.1 * pval(g, b))));
    match hit {
        Some(t) => (Some(t), LH_SHRINK_UTIL),
        None => (None, LH_TICK_UTIL),
    }
}

fn plus_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    Some(plus_target(g, p, src).1)
}

/// kept as the table's `eff`; the AI never reaches it (`options` swaps in `plus_go`, which commits the target on activation)
fn plus_eff(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    if let (Some(t), _) = plus_target(g, p, src) {
        plus_resolve(g, p, src, t)?;
    }
    Ok(())
}

/// the AI's +1, index 0 of `LAST_HOPE`: the target is chosen now, on activation, before the loyalty is paid; as the ability
/// resolves the same creature is shrunk if it is still a legal target, never another one
fn plus_go(g: &mut Game, src: PermId, p: PlayerId, i: i64) -> Res<bool> {
    let (t, _) = plus_target(g, p, src);
    walker_pay_run(g, src, p, i as usize, t, &mut |g| {
        if let Some(t) = t {
            plus_resolve(g, p, src, t)?;
        }
        Ok(())
    })
}

/// the framework's options, with the +1's action swapped for `plus_go` (the same `arg`, so it is still ability 0)
fn options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut out = walker_options(g, src, p, post)?;
    for o in &mut out {
        if let Some(Action::Ability { f, arg: 0, .. }) = &mut o.act {
            *f = plus_go;
        }
    }
    Ok(out)
}

// ================================================================== -2: mill two, then return a creature card
/// the creature cards in p's graveyard
pub fn gy_creatures(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect()
}

/// the AI's best creature card in p's graveyard and its score (`self_mill::exhaust_score`: a loop piece 11, Thraximundar 8,
/// Grave Titan 7 ...); a legendary card whose name p already controls is skipped
fn best_return(g: &Game, p: PlayerId) -> Option<(CardId, f64)> {
    let need = loop_need(g, p, &[]);
    let mut best: Option<(CardId, f64)> = None;
    for c in gy_creatures(g, p) {
        let d = g.db.get(c);
        if d.tag(Tag::Leg) && g.player(p).perms.iter().any(|&m| live(g, m) && *g.perm(m).name == *d.name) {
            continue;
        }
        let s = exhaust_score(g, p, c, &need);
        if best.is_none_or(|b| s > b.1) {
            best = Some((c, s));
        }
    }
    best
}

fn konrad_out(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && g.perm(m).ability_name(&g.db).starts_with("Syr Konrad"))
}

fn minus2_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let (c, s) = best_return(g, p)?;
    if s < LH_RETURN_MIN {
        return None;
    }
    // a short library: the -2 mills toward her controller's death; only a card that completes a loop is worth it
    if lib_len(g, p) <= LILI_LIBRARY_FLOOR && !loop_need(g, p, &[]).contains(&&*g.db.get(c).name) {
        return None;
    }
    if g.perm(src).loyalty.unwrap_or(0) <= 2 && s < LH_DYING_MIN {
        return None;
    }
    Some(LH_RETURN_SHARE * s + if konrad_out(g, p) { LH_KONRAD_BONUS } else { 0.0 })
}

/// p returns card c from their graveyard to their hand
pub fn return_card(g: &mut Game, p: PlayerId, c: CardId) {
    let pl = g.player_mut(p);
    if let Some(i) = pl.gy.iter().position(|&x| x == c) {
        pl.gy.remove(i);
        pl.hand.push(c);
        crate::glog!(g, "    {} returns {} to their hand", g.player(p).name, g.db.get(c).name);
    }
}

/// run `f` (the -2's mill and return) with the triggers it causes held back: they go on the stack once the ability has
/// finished (CR 603.3 and 608.2), not in the middle of it, so Syr Konrad's pings land after the return choice
pub fn hold_triggers(g: &mut Game, f: impl FnOnce(&mut Game) -> Res) -> Res {
    g.resolving += 1;
    let r = f(g);
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// the AI's -2 as it resolves: mill two, then return the best creature card if it is worth it
fn minus2_eff(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    hold_triggers(g, |g| {
        mill(g, p, 2)?;
        if let Some((c, s)) = best_return(g, p)
            && s >= LH_RETURN_MIN
        {
            return_card(g, p, c);
        }
        Ok(())
    })
}

// ================================================================== -7: the emblem
/// Zombies p controls
pub fn zombies(g: &Game, p: PlayerId) -> usize {
    g.creature_field(p).filter(|&&m| live(g, m) && g.is_creature(m) && has_type(g, m, "zombie")).count()
}

fn repentant_out(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && *g.perm(m).ability_name(&g.db) == *LILI)
}

fn ult_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    if repentant_out(g, p) {
        // each token enters under Liliana the Repentant: two cards milled per token
        let first = 2 + zombies(g, p);
        if lib_len(g, p) < LH_ULT_PER_TOKEN * first + LH_ULT_MARGIN {
            return None;
        }
    }
    Some(LH_ULT_UTIL)
}

/// -7: you get the emblem
pub fn emblem(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    g.player_mut(p).emblems.push(EMBLEM);
    crate::glog!(
        g,
        "    {} gets an emblem: at the beginning of their end step, 2 + Zombies 2/2 Zombies",
        g.player(p).name
    );
    Ok(())
}

/// the emblem's triggers at the beginning of p's end step: one for each emblem, X (two plus the Zombies p controls) counted
/// as it resolves, so a later emblem counts the tokens of an earlier one
pub fn emblem_end_step(g: &mut Game, p: PlayerId) -> Res {
    let n = g.player(p).emblems.iter().filter(|&&e| e == EMBLEM).count();
    for _ in 0..n {
        if !trigger_window(g, p, None, "Liliana, the Last Hope's emblem: create X 2/2 black Zombie tokens", Some(6.0))?
        {
            continue;
        }
        let x = 2 + zombies(g, p) as u32;
        super::t3::tokens(g, p, x, 2, 2, "B", &["zombie"])?;
        crate::glog!(g, "    the emblem makes {x} 2/2 black Zombie tokens for {}", g.player(p).name);
    }
    Ok(())
}

static LAST_HOPE: [WalkerAb; 3] = [
    WalkerAb {
        delta: 1,
        label: "up to one target creature gets -2/-1 until your next turn",
        val: plus_val,
        eff: plus_eff,
    },
    WalkerAb {
        delta: -2,
        label: "mill two cards, then you may return a creature card from your graveyard to your hand",
        val: minus2_val,
        eff: minus2_eff,
    },
    WalkerAb {
        delta: -7,
        label: "you get an emblem: at the beginning of your end step, create X 2/2 black Zombie creature tokens",
        val: ult_val,
        eff: emblem,
    },
];

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    walker(r, db, LAST_HOPE_NAME, &LAST_HOPE)?;
    r.card(db, LAST_HOPE_NAME)?.options = Some(options);
    Ok(())
}
