//! Tier 6 table rules: how a cEDH pod plays around the player who is about to win. Every entry point is gated to
//! Tier 6 players by the caller (`impls::t6_plans::is_t6`); Tier 0-5 games never reach this file.
//!
//! - archenemy: a 0-10 score per opponent for "about to win" (`archenemy_score`), used to pick counter and removal
//!   targets, whom to attack, and whether to keep mana up.
//! - spend answers on the win: `counter_verdict` (a combo step or Ad Nauseam is always countered when possible, free
//!   counters included; a lesser spell is not, while the archenemy is still to come).
//! - go when it can't be stopped: `go_ok` counts what the table can answer against what the line needs.
//! - protection first: `protect_before_go` casts Silence / Orim's Chant before the line starts.
//! - Angel's Grace: `grace_save` answers a lethal state when the card and {W} are there.

use crate::ai::brain::{open_mana, prob_holding};
use crate::cards::Types;
use crate::engine::cast::{LIKELY_IMP, WIN_IMP, castable};
use crate::engine::mana::can_pay_price;
use crate::engine::reserve::{self, Later};
use crate::engine::stack::{self, free_counter};
use crate::engine::values::commander_out;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::{combos, t6_plans};
use crate::state::{Ctx, Game, StackItem, StackKind};
use crate::tag::Tag;

/// an opponent at or above this score is about to win: hold up answers for it, spend them on its plays
pub const NEAR: f64 = 5.0;

/// what an AI at Tier 6 does with a counterspell
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// counter it if any counter can be cast (a win attempt)
    Counter,
    /// hold the counter
    Pass,
    /// the usual roll, with this value and threshold
    Roll(f64, f64),
}

fn is_free_ctr(g: &Game, q: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if &*d.name == "Deflecting Swat" {
        return commander_out(g, q);
    }
    d.tag(Tag::Ctr)
        && (d.tag(Tag::Free) || d.tag(Tag::Pact) || d.tag(Tag::Misstep) || d.tag(Tag::Fon) || free_counter(g, q, c))
}

/// Silence, Orim's Chant, Ranger-Captain, Grand Abolisher, Teferi ... : q can cast no noncreature spell now
pub fn muted(g: &Game, q: PlayerId) -> bool {
    !crate::engine::cast::may_cast_spell(g, q, true)
}

/// P(q can stop one spell or ability of a player going for a win right now): free counters whatever its mana, counters
/// paid from the blue it has open, and instant-speed removal for a permanent step
pub fn stop_chance(g: &Game, q: PlayerId) -> f64 {
    if g.player(q).hand.is_empty() {
        return 0.0;
    }
    if !crate::engine::cast::may_cast_spell(g, q, false) {
        return 0.0;
    }
    let can = |c: CardId| crate::engine::cast::may_cast(g, q, c);
    // (a free counter into Vexing Bauble and the like stops nothing)
    let free =
        prob_holding(g, q, |c| can(c) && is_free_ctr(g, q, c) && !crate::engine::cast::free_cast_countered(g, q, c, 0));
    let up = open_mana(g, q, Some('U'));
    let paid = prob_holding(g, q, |c| can(c) && g.db.get(c).tag(Tag::Ctr))
        * if up >= 2 {
            0.9
        } else if up >= 1 {
            0.45
        } else {
            0.0
        };
    let rem = prob_holding(g, q, |c| {
        let d = g.db.get(c);
        can(c) && d.instant && d.tag(Tag::Rem)
    }) * if open_mana(g, q, None) >= 1 { 0.5 } else { 0.0 };
    1.0 - (1.0 - free) * (1.0 - paid) * (1.0 - rem)
}

/// 0-10: how close q is to winning, as `viewer` can read it. Pieces of its best line on the battlefield (public), a
/// ready line, mana open with cards in hand, tutors and Ad Nauseam it may hold, and board pieces that are part of a
/// combo already.
pub fn archenemy_score(g: &Game, q: PlayerId) -> f64 {
    let pl = g.player(q);
    if !pl.alive {
        return 0.0;
    }
    let (frac, ready) = combos::line_progress(g, q);
    let mut s = 5.0 * frac * frac;
    if ready {
        s += 4.0;
    }
    let up = open_mana(g, q, None) as f64;
    if pl.hand.len() >= 2 {
        s += (up / 8.0).min(1.0);
    }
    let tut = prob_holding(g, q, |c| g.db.get(c).tag(Tag::Tut) || g.db.get(c).tag(Tag::Seal));
    s += 1.5 * tut * (up / 4.0).min(1.0);
    if prob_holding(g, q, |c| g.db.get(c).tag(Tag::Adnaus)) > 0.0 && up >= 4.0 {
        s += 1.5;
    }
    s.min(10.0)
}

/// the opponent of `viewer` closest to winning, with its score; None below 3
pub fn archenemy(g: &Game, viewer: PlayerId) -> Option<(PlayerId, f64)> {
    let mut best: Option<(PlayerId, f64)> = None;
    for q in g.opps(viewer) {
        let s = archenemy_score(g, q);
        if best.is_none_or(|b| s > b.1) {
            best = Some((q, s));
        }
    }
    best.filter(|b| b.1 >= 3.0)
}

/// the threat bonus the archenemy adds to a Tier 6 player's reading of `q`
pub fn threat_bonus(g: &Game, q: PlayerId) -> f64 {
    let s = archenemy_score(g, q);
    if s >= 3.0 { 1.2 * s } else { 0.0 }
}

/// What q does with its counterspell(s) against `top` (a spell on the stack that q may counter). `val`/`thr`/`nc` are
/// the generic inputs (value to q, threshold, counters in hand).
///
/// These are the rules of a cEDH pod answering each other: they apply only when q itself plays a Tier 6 deck. A
/// counterer of any other tier judges a Tier 6 player's spells by the generic rules, as it does anyone's: the generic
/// roll here, and `engine::stack::ai_respond` doesn't ask this for such a counterer. (A winning spell is answered by
/// every tier, by its importance.) Only public information is read: never that the caster has started a line.
pub fn counter_verdict(g: &Game, q: PlayerId, top: &StackItem, val: f64, thr: f64, nc: usize) -> Verdict {
    if !t6_plans::is_t6(g, q) {
        return Verdict::Roll(val, thr); // not a cEDH pod: the generic roll, whoever cast it
    }
    let ctrl = top.controller;
    // a spell that wins, or very likely wins, from what the table can see
    if stack::imp_seen_by(g, q, top) >= WIN_IMP || stack::danger_to(g, q, top) >= LIKELY_IMP {
        return Verdict::Counter;
    }
    // a spell that protects one: the caster has a winning spell, or Thassa's Oracle's trigger, waiting on the stack
    if winning_item_waits(g, q, top) {
        return Verdict::Counter;
    }
    // a piece of one of the caster's lines (quiet Tier 6 lines too: Godo, Kinnan, Dack): the closer it takes the line,
    // the more it is worth stopping; the last piece is the win
    let piece = top.card.map_or(0.0, |c| combos::piece_gain(g, ctrl, &g.db.get(c).name));
    if piece >= 1.0 {
        return Verdict::Counter;
    }
    // an instant or sorcery short of the last piece is judged by its own value
    let piece = if top.card.is_some_and(|c| g.db.get(c).perm) { piece } else { 0.0 };
    let val = if piece > 0.0 { val + 2.0 + 4.0 * piece } else { val };
    let arch = archenemy(g, q);
    let held = |extra: f64| thr + extra + if nc <= 1 { 1.0 } else { 0.0 };
    match arch {
        Some((a, s)) if a == ctrl && s >= NEAR => {
            if s >= 8.0 && val >= 3.0 {
                Verdict::Counter
            } else {
                Verdict::Roll(val + 0.3 * s, thr - 1.0)
            }
        }
        Some((_, s)) if s >= NEAR => {
            // somebody else is about to win: keep the counters for them unless this spell is a real threat
            if val >= 7.0 { Verdict::Roll(val, thr) } else { Verdict::Pass }
        }
        _ => {
            if val >= 7.0 {
                Verdict::Roll(val, thr)
            } else {
                Verdict::Roll(val, held(0.5)) // not at the first spell: the win attempt is still to come
            }
        }
    }
}

/// does the caster of `top` have something that wins on the stack under it, as q reads it: an uncountered spell that
/// wins (`LIKELY_IMP` or more), or Thassa's Oracle (the spell or its enters trigger) that wins as things stand or whose
/// library a spell above it empties
fn winning_item_waits(g: &Game, q: PlayerId, top: &StackItem) -> bool {
    let ctrl = top.controller;
    g.stack.iter().enumerate().any(|(i, it)| {
        it.controller == ctrl
            && !it.countered
            && it.card != top.card
            && (it.kind == StackKind::Spell
                && stack::imp_seen_by(g, q, it).max(stack::danger_to(g, q, it)) >= LIKELY_IMP
                || it.card.is_some_and(|c| &*g.db.get(c).name == "Thassa's Oracle") && oracle_wins(g, i))
    })
}

/// would the Thassa's Oracle at `g.stack[i]` (the spell or its trigger) win: devotion as it stands covers the library,
/// or a spell above it takes the library down that far
fn oracle_wins(g: &Game, i: usize) -> bool {
    let it = &g.stack[i];
    let p = it.controller;
    // the spell still has its own {U}{U} to bring; the trigger's Oracle is on the battlefield already
    let bring = if it.kind == StackKind::Spell { 2 } else { 0 };
    let devotion = crate::impls::rules2::devotion(g, p, 'U') + bring;
    let lib = g.player(p).library.len();
    crate::ai::prereq::etb_fires(g, p)
        && (lib <= devotion
            || g.stack[i + 1..].iter().any(|x| {
                x.controller == p
                    && !x.countered
                    && x.card.is_some_and(|c| {
                        matches!(&*g.db.get(c).name, "Demonic Consultation" | "Tainted Pact")
                            || x.kind == StackKind::Spell
                                && lib.saturating_sub(crate::ai::prereq::draws_of(g, c) as usize) <= devotion
                    })
            }))
}

/// is `c` a protection spell we use before going for a win, and for whom
fn protection(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|&c| matches!(&*g.db.get(c).name, "Silence" | "Orim's Chant")).collect()
}

/// P(the table stops the line `cmb` right now), with p's own protection counted
pub fn go_risk(g: &Game, p: PlayerId) -> f64 {
    go_risk_covered(g, p, false)
}

/// `go_risk` with cover the caller holds that `protection` does not see (`covered`: the line carries its own lock, as a
/// Doomsday pile with Silence in it does): it counts like Silence or Orim's Chant held in hand, once. Silence or Orim's
/// Chant in hand always counts here (card code that any deck reaches, Doomsday's `risk_ok`, relies on it).
pub fn go_risk_covered(g: &Game, p: PlayerId, covered: bool) -> f64 {
    go_risk_with(g, p, covered, true)
}

/// does p cast Silence / Orim's Chant before a line: a Tier 6 seat, or a plan deck with the opt-in knob (the two
/// protection branches of `combos::attempt`; `go_rules = all` does not widen them)
pub fn casts_cover(g: &Game, p: PlayerId) -> bool {
    t6_plans::is_t6(g, p) || crate::ai::plan_data::protect_before_go(g, p)
}

/// The risk `go_ok` gates a catalogued line by: `go_risk`, but Silence or Orim's Chant in hand counts as cover only for a
/// seat that will cast it (`casts_cover`). Under `go_rules = all` a generic seat holding Silence casts none, so it gets
/// no cover. For a Tier 6 seat or a knob seat this is `go_risk`.
pub fn go_gate_risk(g: &Game, p: PlayerId) -> f64 {
    go_risk_with(g, p, false, casts_cover(g, p))
}

/// `go_risk_covered`, with whether Silence / Orim's Chant held in hand counts (`hand_cover`)
pub fn go_risk_with(g: &Game, p: PlayerId, covered: bool, hand_cover: bool) -> f64 {
    let mut miss = 1.0;
    for q in g.opps(p) {
        miss *= 1.0 - stop_chance(g, q);
    }
    let mut risk = 1.0 - miss;
    let prot = protection(g, p);
    if (hand_cover && prot.iter().any(|&c| crate::engine::mana::can_pay_cast(g, p, c, 0, "W"))) || covered {
        risk *= 0.2; // Silence / Chant first
    }
    let mine_free = g.player(p).hand.iter().filter(|&&c| is_free_ctr(g, p, c)).count().min(2);
    risk * 0.75f64.powi(mine_free as i32)
}

/// the risk `go_ok` accepts: it falls as the game goes on and as somebody else gets close to winning
pub fn go_threshold(g: &Game, p: PlayerId) -> f64 {
    let other = g.opps(p).map(|q| archenemy_score(g, q)).fold(0.0, f64::max);
    // waiting costs turns, and a cEDH pod does not wait long: the bar drops as the game goes on
    let mut thr: f64 = if other >= 6.0 {
        0.85 // somebody else is about to win: waiting is worse
    } else if other >= NEAR {
        0.75
    } else {
        0.6
    };
    if g.round >= 4 {
        thr += 0.15;
    }
    if g.round >= 6 {
        thr = 1.0;
    }
    thr
}

/// --- cali-c4: the per-seat counters of the go gates: stats only (no log line, no random draw), kept only when the
/// table's `go_rules` is `all` so that a Commander game's stats are exactly what they were. `go_held`: turns on which a
/// ready line was held back (`go_ok` false: the table could still stop it), once a turn; `go_went`: lines gone for
/// under the rules (counted in `combos::attempt`); `t6_protect` (protection spells cast) is counted in `protect_step`.
pub fn note_go_held(g: &mut Game, p: PlayerId) {
    if g.settings.table.go_rules != crate::format::GoRules::All {
        return;
    }
    let st = g.turn_stamp();
    let key = crate::sym::intern("go_held_turn");
    if g.player(p).flag_turn.get(key) != Some(&st) {
        let pl = g.player_mut(p);
        pl.flag_turn.insert(key, st);
        pl.stat("go_held", 1);
    }
}

/// Should p go for combo `cmb` (index into `combos::all()`) now? The plan slot decides first.
pub fn go_ok(g: &Game, p: PlayerId, combo: &str) -> bool {
    if let Some(v) = t6_plans::go_now(g, p, combo) {
        return v;
    }
    go_gate_risk(g, p) <= go_threshold(g, p)
}

/// Cast Silence (two or more opponents could answer) or Orim's Chant (one) before the line starts, when the mana for
/// both is there. Returns true if a protection spell was cast.
pub fn protect_before_go(g: &mut Game, p: PlayerId, need: (u32, String)) -> Res<bool> {
    protect_step(g, p, need, vec![], vec![], None)
}

/// `protect_before_go` for a line whose costs are known one by one (`parts`): the protection leaves them payable. A
/// line with steps pays more than its `need`. `pieces`: the line's permanents, left untapped where the protection can
/// be paid without them
pub(crate) fn protect_line(
    g: &mut Game,
    p: PlayerId,
    need: (u32, String),
    parts: Vec<Later>,
    pieces: Vec<PermId>,
) -> Res<bool> {
    protect_step(g, p, need, parts, pieces, None)
}

/// --- stage4: the protection step of a plan deck that opted in (`knobs.protect_before_go`), which is not a Tier 6 deck.
/// Two differences from `protect_before_go`, both only here: with no Orim's Chant in hand, Silence is cast against a
/// single opponent who could answer too (such a list has no Chant for that case); and `reprice(g, card)` gives the
/// line's mana once `card` counts as a spell cast this turn (a per-spell tax such as Damping Sphere, a cap such as Rule
/// of Law), or None when the line could not be cast after it: a protection spell that would make the line unplayable is
/// not cast.
pub fn protect_before_go_opt_in(
    g: &mut Game,
    p: PlayerId,
    need: (u32, String),
    reprice: &dyn Fn(&Game, CardId) -> Option<(u32, String)>,
) -> Res<bool> {
    protect_step(g, p, need, vec![], vec![], Some(reprice))
}

/// `protect_before_go_opt_in` with the line's costs one by one
pub(crate) fn protect_line_opt_in(
    g: &mut Game,
    p: PlayerId,
    need: (u32, String),
    parts: Vec<Later>,
    pieces: Vec<PermId>,
    reprice: &dyn Fn(&Game, CardId) -> Option<(u32, String)>,
) -> Res<bool> {
    protect_step(g, p, need, parts, pieces, Some(reprice))
}

/// `opt_in`: None for a Tier 6 player (the rules above, unchanged); Some(reprice) for a plan deck that opted in
fn protect_step(
    g: &mut Game,
    p: PlayerId,
    need: (u32, String),
    parts: Vec<Later>,
    pieces: Vec<PermId>,
    opt_in: Option<&dyn Fn(&Game, CardId) -> Option<(u32, String)>>,
) -> Res<bool> {
    let stops: Vec<(PlayerId, f64)> = g.opps(p).map(|q| (q, stop_chance(g, q))).filter(|x| x.1 >= 0.15).collect();
    if stops.is_empty() {
        return Ok(false);
    }
    let prot = protection(g, p);
    let chant_held = prot.iter().any(|&c| &*g.db.get(c).name == "Orim's Chant");
    // a duel table waits for no Chant it cannot pay for now ({2}{W}): Silence covers the one opponent then
    let chant_usable = prot.iter().any(|&c| {
        let (cg, cp) = crate::engine::mana::cost_of(g, p, c).parts();
        &*g.db.get(c).name == "Orim's Chant" && can_pay_price(g, p, c, cg, &cp, false)
    });
    for c in prot {
        let d = g.db.get(c);
        let silence = &*d.name == "Silence";
        // one opponent: an opt-in deck casts Silence when it holds no Orim's Chant; a duel table (`table.duel`, from the
        // format's seats) when it holds none it can pay for now
        let want_silence =
            stops.len() >= 2 || (opt_in.is_some() && !chant_held) || (g.settings.table.duel && !chant_usable);
        if silence != want_silence {
            continue;
        }
        let need = match opt_in {
            Some(reprice) => match reprice(g, c) {
                Some(n) => n,
                None => continue,
            },
            None => need.clone(),
        };
        // the protection is paid so that the line's mana is left (`reserve`); without such a payment it is not cast
        let cost = crate::engine::mana::cost_of(g, p, c);
        // one by one where they are known and the mana pays them (a repriced line: only when it has no sum of its own)
        let listed = !parts.is_empty()
            && (opt_in.is_none() || (need.0 == 0 && need.1.is_empty()))
            && reserve::payable(g, p, &parts);
        let line = if listed { parts.clone() } else { vec![Later::ability(need.0, &need.1)] };
        let all: Vec<Later> = std::iter::once(Later::spell(c, &cost)).chain(line.iter().cloned()).collect();
        if !reserve::payable(g, p, &all) {
            continue;
        }
        let ctx = if silence { Ctx::default() } else { Ctx { face: Some(stops[0].0), ..Ctx::default() } };
        crate::glog!(g, "  {} protects the win with {}", g.player(p).name, d.name);
        // the line's pieces are held out of the payment where the spell is paid without them and the line's mana
        // is still there after it
        let mut held = reserve::Held { perms: pieces.clone(), ..Default::default() };
        if held != reserve::Held::default() {
            let mut after = g.clone();
            after.log = None;
            let paid = reserve::holding(&mut after, p, held.clone(), |g| {
                crate::engine::mana::pay_spell(g, p, c, &cost, false)
            })?;
            if !paid.ok() || (listed && !reserve::payable(&after, p, &line)) {
                held = reserve::Held::default();
            }
        }
        let cast = reserve::keeping(g, p, line, |g| crate::ai::brain::do_cast_beside(g, p, c, None, ctx, held.perms));
        if cast? {
            g.player_mut(p).stat("t6_protect", 1);
            return Ok(true);
        }
    }
    Ok(false)
}

/// p is about to lose (life, commander damage or poison): cast Angel's Grace from hand if {W} is open and it may be
/// cast (a lock, or a permanent that would counter it as it is cast). Split second, so nothing answers it. True if p is
/// saved this turn.
pub fn grace_save(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = g.player(p).hand.iter().copied().find(|&c| &*g.db.get(c).name == "Angel's Grace") else {
        return Ok(false);
    };
    if !castable(g, p, c, "hand")
        || !crate::engine::mana::can_pay_cast(g, p, c, 0, "W")
        || !crate::engine::mana::pay_cast(g, p, c, 0, "W")?.ok()
    {
        return Ok(false);
    }
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    if let Some(i) = pl.hand.iter().position(|&x| x == c) {
        pl.hand.remove(i);
    }
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    // Grace does nothing until it resolves: what its cast triggers do to p happens first (a Kaervek can kill p with
    // the spell still on the stack). Only when p already meets a losing condition (this is called from the state-based
    // check itself, standing for a Grace cast just before) is it in place while the triggers resolve.
    let life = pl.life;
    let flag = crate::sym::intern("stax_grace");
    let late = crate::engine::life::dying(g, p);
    if late {
        let pl = g.player_mut(p);
        pl.flag_turn.insert(flag, st);
        pl.life = life.max(1); // damage can't take you below 1
    }
    crate::glog!(g, "    {} casts Angel's Grace: it can't lose this turn", g.player(p).name);
    // on the stack for its cast triggers and what counters it as it is cast; split second: nothing answers it
    let ctx = crate::state::Ctx::default();
    let resolves = crate::engine::stack::cast_window(g, p, c, "hand", ctx, 6.0, vec![])?.is_some();
    let pl = g.player_mut(p);
    if resolves {
        pl.gy.push(c);
        pl.flag_turn.insert(flag, st);
        pl.life = pl.life.max(1);
        pl.stat("t6_grace", 1);
    } else if late {
        pl.flag_turn.shift_remove(&flag);
        pl.life = pl.life.min(life.max(0));
    }
    Ok(resolves)
}

/// does the card count as a land or a mana source for the "hold up" reserve (never held back for)
pub fn is_ramp(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.land || d.tag(Tag::Rock) || d.tag(Tag::Fastmana) || d.types.has(Types::LAND)
}

/// A plan's priority at or above this on a cast is a "do it now" play (see `must_option`).
pub const MUST_PRIO: f64 = 90.0;

/// Tier 6 "must-do" plays, taken before the look-ahead (which kept voting them down: `Sisay: Mount Doom 100%` lost to
/// "stop (hold mana)", Chord over Kinnan, Dack scored and not cast). Returns the index in `opts` of the play to make:
/// the highest-priority cast whose plan priority (`t6_plans::prio`) is at least `MUST_PRIO` (commanders, fast mana,
/// the protection pre-cast), a card that would complete one of the player's lines (`combos::piece_gain` >= 1.0), or
/// Sisay's fetch. None while the plan's `hold_up` slot asks to pass with the mana up.
/// --- ai-fix: D: a `combo:` option (a line ready, affordable and cleared to go) comes first, and a forced cast that
/// would leave a ready line unpayable is not forced.
pub fn must_option(g: &Game, p: PlayerId, opts: &[crate::hooks::Opt]) -> Option<usize> {
    use crate::hooks::Action;
    if t6_plans::hold_up(g, p).is_some_and(|x| x > 0.0) {
        return None;
    }
    // --- ai-fix: D: a ready, affordable line (offered only when the table and the plan say go) comes before any
    // forced play; for every deck, as it already did for Sisay
    let line = |o: &crate::hooks::Opt| matches!(o.act, Some(Action::Plan { .. })) && o.label.starts_with("combo: ");
    if let Some(i) = opts.iter().position(line) {
        return Some(i);
    }
    // --- ai-fix: D: the lines ready now, read once and only if a cast is forced; a forced cast that would leave one of
    // them unpayable is skipped (a rock or dork cast first made Oracle + Consultation one mana short)
    let mut ready: Option<Vec<((u32, String), Vec<CardId>)>> = None;
    let mut keeps_lines = |c: CardId| -> bool {
        let lines = ready.get_or_insert_with(|| combos::ready_lines(g, p));
        if lines.is_empty() {
            return true;
        }
        let u = crate::engine::mana::mana_units(g, p, false);
        let Some(after) = crate::engine::mana::units_after_cast(g, p, c, &u) else { return true };
        lines.iter().filter(|(_, cards)| !cards.contains(&c)).all(|((gn, pips), cards)| {
            let mut skip = cards.clone();
            skip.push(c);
            crate::engine::mana::units_pay_with_rituals(g, p, &after, *gn, pips, &skip)
        })
    };
    let mut best: Option<(f64, f64, usize)> = None;
    for (i, o) in opts.iter().enumerate() {
        let score = match &o.act {
            Some(Action::Cast { card, zone: None }) => {
                let pr = t6_plans::prio(g, p, *card);
                if pr.is_some_and(|x| x >= MUST_PRIO) {
                    pr.unwrap_or(0.0)
                } else if pr.is_none_or(|x| x > 0.0)
                    && !g.db.get(*card).land
                    && combos::piece_gain(g, p, &g.db.get(*card).name) >= 1.0
                {
                    89.0
                } else {
                    // --- ai-eval: the cheap-rock (turns 1-4), Chrome Mox and "mana first" (turns 1-3) rules are gone:
                    // the look-ahead casts mana permanents itself now (eval-fix.md, Part 3: nothing lost without them)
                    continue;
                }
            }
            _ => continue,
        };
        if let Some(Action::Cast { card, .. }) = &o.act
            && !keeps_lines(*card)
        {
            continue; // --- ai-fix: D
        }
        if best.is_none_or(|b| (score, o.utility) > (b.0, b.1)) {
            best = Some((score, o.utility, i));
        }
    }
    best.map(|b| b.2)
}
