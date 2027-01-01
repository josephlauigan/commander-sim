//! The self-mill package of the `emet_selch` deck (Emet-Selch): Liliana the Repentant, Unmarked Grave, and the size rule of
//! Dark Matter Manipulator (restored here; it went with the Gix candidate, commit 9c289b5d). Design:
//! `/tmp/handoff/lili-design.md` as amended by `/tmp/handoff/opus-lili-design-review.md`.
//!
//! - **Liliana the Repentant** (2/2 Human Warlock): "Whenever another creature or planeswalker you control enters, mill two
//!   cards" is an `Etb` hook (every permanent entering, a planeswalker too) plus a `TokensEnter` queue adapter, one
//!   trigger per creature token (the Trostani pattern, `impls/trostani_life.rs`); a new Orc Army made by `amass` reaches
//!   it through `army_entered` (`engine/zones.rs`). Her trigger is mandatory and goes on the stack, so Elesh Norn blanks and
//!   Panharmonicon doubles it. "Exhaust {5}{B}: return target creature or planeswalker card from your graveyard to the
//!   battlefield, then a +1/+1 counter on Liliana. Activate only as a sorcery": an `options` hook (the AI and a person
//!   share it); the target is chosen as the ability is activated and kept (it fizzles, with no counter, if the card is gone
//!   when it resolves); a copy of the ability (Rings of Brighthearth) chooses again; once per object by
//!   `DataKey::Exhausted` (a Liliana that returns, is blinked or copied is a new object and can exhaust again).
//! - **The AI's play rule** (the guide's: "sacrifice her at about 25 cards, before the Tombstone Stairwell, under Rest in
//!   Peace"): an AI-only option to sacrifice her through a free outlet (a person is never shown it), the cast rule
//!   (`prio`), and the exhaust's target scores. Every number is PROVISIONAL (named consts, tuned from the paired run).
//! - **Unmarked Grave** for an outside-deck seat (the Entomb pattern, `impls/t45_urza_yawgmoth.rs`): the AI casts it in a
//!   main phase when a card is worth binning, never a legendary card (the `leg` tag); the card found is put into the
//!   graveyard through `Event::CardsToGy` (Syr Konrad pings), in the AI's path and a person's.
//! - **Dark Matter Manipulator**: +2/+0 for every seven cards in its controller's graveyard (a `self_pt` rule, the Gravblade Heavy
//!   registration).
//! - **pl.stat counters** (the per-deck output): `mill_lili_cards`, `mill_lili_triggers`, `lili_enters`,
//!   `lili_enter_round`, `lili_cast`, `lili_cast_round`, `lili_exhaust`, `lili_ex_<card>` (the exhaust's target),
//!   `lili_left_rule_floor`, `lili_left_rule_stairwell`, `lili_left_rule_no_graveyard`, `lili_left_sac_other`,
//!   `lili_left_removal`, `lili_left_exiled`, `lili_rule_n` and `lili_rule_lib` (the rule's firings and the library sizes
//!   then: their ratio is the mean), `lili_rule_forfeit` (the rule sacrificed her with the exhaust payable, unexhausted and worth using), `mills_dmm` (Dark Matter Manipulator's enter mill, one per entering), `lili_stair_cast`
//!   (a Stairwell cast while she is out), `ug_cast` and `ug_pick_<card>` (Unmarked Grave). She stays on the battlefield
//!   when `lili_enters` is more than the `lili_left_*` counts; decking is the engine's own `death_kind` ("decked").

use super::common;
use super::mine::loop_need;
use super::partials::{at_once, remove_card};
use crate::cards::{CardDb, Types};
use crate::engine::cast::{cast_card, castable};
use crate::engine::chars::card_types;
use crate::engine::hooks::{fire_trigger, fire_trigger_where, trigger_controller};
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay, pay_price, total_mana};
use crate::engine::repl;
use crate::engine::stack::{ability_run_w, trigger_window};
use crate::engine::tutors::shuffle_library;
use crate::engine::zones::take_found;
use crate::engine::zones::{Enter, enter, mill};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Src};
use crate::human::{choices, is_human};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Step, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

pub const LILI: &str = "Liliana the Repentant";
const UNMARKED: &str = "Unmarked Grave";
const SUPPLIER: &str = "Stitcher's Supplier";
const DMM: &str = "Dark Matter Manipulator";
const STAIRWELL: &str = "Tombstone Stairwell";

// ------------------------------------------------------------------ the AI's numbers (all PROVISIONAL)
/// PROVISIONAL: the AI sacrifices Liliana at this many cards in the library or fewer (the guide's number)
pub const LILI_LIBRARY_FLOOR: usize = 25;
/// PROVISIONAL: the AI casts neither Liliana, Stitcher's Supplier, Dark Matter Manipulator nor Unmarked Grave at this
/// many cards in the library or fewer
pub const LILI_CAST_FLOOR: usize = 30;
/// PROVISIONAL: the cast priority of Liliana (the plan's outlets and payoffs are 60, the Monument 55)
pub const LILI_PRIO: i32 = 58;
/// PROVISIONAL: the cast priority of Stitcher's Supplier and Dark Matter Manipulator on turns 1-4, and later
pub const FILLER_PRIO_EARLY: i32 = 56;
pub const FILLER_PRIO_LATE: i32 = 40;
/// PROVISIONAL: the AI exhausts only for a card scoring at least this
pub const EXH_MIN: f64 = 4.0;
/// PROVISIONAL: the exhaust's utility is `min(0.8 * score, EXH_UTIL_CAP)`, under the 9.0 of a lethal combo
pub const EXH_UTIL_CAP: f64 = 8.8;
/// PROVISIONAL: the utility of the AI's sacrifice of Liliana (above the Stairwell cast)
pub const LILI_SAC_UTIL: f64 = 8.0;
/// PROVISIONAL: threat value of Liliana for opposing removal (Grave Pact is 6.0)
pub const LILI_PVAL: f64 = 3.5;
/// the sacrifice waits for the exhaust in her controller's main phase while the library has this many cards or more
const SAC_WAIT_LIBRARY: usize = 10;
/// PROVISIONAL: Unmarked Grave bins a card only when it scores at least this
pub const UG_MIN: f64 = 3.0;
/// PROVISIONAL: Unmarked Grave is not cast when the graveyard already holds this many cards the exhaust wants
pub const UG_GY_WANTED: usize = 2;

/// exhaust scores (PROVISIONAL): completes a catalogued loop now 11; Thraximundar in main 1 8 (main 2: 0); Grave Titan 7;
/// Mikaeus, Sauron, Marchesa 6; Yawgmoth, Nicol Bolas 5; Syr Konrad 4.5; Sorin 4; else the enters value + half the power.
/// A card already waiting on Marchesa's return counts 0.3 of that, unless it completes a loop.
pub const SC_LOOP: f64 = 11.0;
pub const SC_THRAX: f64 = 8.0;
pub const SC_TITAN: f64 = 7.0;
pub const SC_KEY: f64 = 6.0;
pub const SC_ENGINE: f64 = 5.0;
pub const SC_KONRAD: f64 = 4.5;
pub const SC_SORIN: f64 = 4.0;
pub const SC_DUE: f64 = 0.3;

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn name_is(g: &Game, c: CardId, n: &str) -> bool {
    &*g.db.get(c).name == n
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

/// p's own main phase with nothing on the stack
fn sorcery_time(g: &Game, p: PlayerId) -> bool {
    g.active == Some(p) && matches!(g.step, Step::Main1 | Step::Main2) && g.stack.is_empty()
}

fn exhausted(g: &Game, m: PermId) -> bool {
    matches!(g.perm(m).data.get(DataKey::Exhausted), Some(Val::Bool(true)))
}

/// the creature cards in p's graveyard
fn gy_creature_cards(g: &Game, p: PlayerId) -> usize {
    g.player(p).gy.iter().filter(|&&c| g.db.get(c).creature).count()
}

fn lilis(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && &*g.perm(m).name == LILI).collect()
}

// ================================================================== Liliana's mill trigger
/// "Whenever another creature or planeswalker you control enters, mill two cards" (mandatory, on the stack)
fn lili_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src {
        return Ok(()); // her own entering: no trigger (it is recorded by `lili_as_enters`)
    }
    if p != trigger_controller(g, src) || !(g.is_creature(m) || card_types(g, m).has(Types::PLANESWALKER)) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "mill two cards", Some(2.0))? {
        return Ok(());
    }
    let before = lib_len(g, p);
    mill(g, p, 2)?;
    let got = before.saturating_sub(lib_len(g, p)) as i64;
    let pl = g.player_mut(p);
    pl.stat("mill_lili_triggers", 1);
    pl.stat("mill_lili_cards", got);
    Ok(())
}

/// her own entering, recorded as it enters (not a trigger, so Hushbringer and Elesh Norn cannot blank the count)
fn lili_as_enters(g: &mut Game, p: PlayerId, _m: PermId) -> Res {
    let round = g.round as i64;
    let pl = g.player_mut(p);
    pl.stat("lili_enters", 1);
    pl.stat("lili_enter_round", round);
    Ok(())
}

/// "when you cast this spell": the cast count and its round (a spell that is countered is still a cast)
fn lili_self_cast(g: &mut Game, p: PlayerId, _c: CardId) -> Res {
    let round = g.round as i64;
    let pl = g.player_mut(p);
    pl.stat("lili_cast", 1);
    pl.stat("lili_cast_round", round);
    Ok(())
}

/// creature tokens entered under p's control (a run-now hook): one of the enters triggers for each token
fn lili_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let toks: Vec<PermId> = toks.iter().copied().filter(|&t| g.is_creature(t)).collect();
    crate::engine::hooks::queue_etb_per_token(g, src, p, &toks)
}

/// `zones::amass` made a new Orc Army for p: the one path that fires neither `Etb` nor `TokensEnter` (the Army is built by
/// hand). Fire `TokensEnter` for Liliana's hook alone, through the dispatcher (so an opponent's Elesh Norn blanks it and
/// Hushbringer too), with the triggers held as `make_tokens` holds them: they go on the stack once the amass has put its
/// counters on the Army (a 0/0 Army would die first), at the next stack window.
pub fn army_entered(g: &mut Game, p: PlayerId, a: PermId) -> Res {
    if g.hooks.is_empty() {
        return Ok(());
    }
    g.resolving += 1;
    let r = fire_trigger_where(
        g,
        Event::TokensEnter,
        Call::Tokens { p, toks: vec![a] },
        &|g, s| &*g.perm(s).name == LILI,
        false,
    );
    g.resolving -= 1;
    r
}

// ================================================================== the exhaust
/// the creature and planeswalker cards in p's graveyard
fn exhaust_cands(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            d.creature || d.types.has(Types::PLANESWALKER)
        })
        .collect()
}

/// the AI's value of returning card c now (PROVISIONAL scores, see the consts)
pub(crate) fn exhaust_score(g: &Game, p: PlayerId, c: CardId, need: &[&str]) -> f64 {
    let d = g.db.get(c);
    let n = &*d.name;
    let completes = need.contains(&n);
    let base = if completes {
        SC_LOOP
    } else if n == "Thraximundar" {
        if g.step == Step::Main1 { SC_THRAX } else { SC_KEY }
    } else if n == "Grave Titan" {
        SC_TITAN
    } else if n == "Mikaeus, the Unhallowed" || n.starts_with("Sauron") {
        SC_KEY
    } else if n == "Marchesa, the Black Rose" {
        SC_KEY // (a card in the graveyard is never the one on the battlefield)
    } else if n.starts_with("Yawgmoth") || n.starts_with("Nicol Bolas") {
        SC_ENGINE
    } else if n.starts_with("Syr Konrad") {
        SC_KONRAD
    } else if n.starts_with("Sorin") {
        SC_SORIN
    } else if n == "Liliana, the Last Hope" {
        super::lili_last_hope::SC_LAST_HOPE
    } else {
        super::marchesa::card_etb_value(g, p, Some(c)) + 0.5 * d.pow as f64
    };
    if !completes && g.marchesa_due.iter().any(|&(q, x, _)| q == p && x == c) { base * SC_DUE } else { base }
}

/// the AI's best card to return, not `skip` (the original's target when a copy chooses), with its score. The AI skips a
/// legendary card whose name it already controls (policy: the legend rule would put one of the two into the graveyard).
fn exhaust_best(g: &Game, p: PlayerId, skip: Option<CardId>) -> Option<(CardId, f64)> {
    let need = loop_need(g, p, &[]);
    let mut best: Option<(CardId, f64)> = None;
    for c in exhaust_cands(g, p) {
        let d = g.db.get(c);
        if Some(c) == skip {
            continue;
        }
        if d.tag(Tag::Leg) && g.player(p).perms.iter().any(|&m| live(g, m) && &*g.perm(m).name == &*d.name) {
            continue;
        }
        let s = exhaust_score(g, p, c, &need);
        if best.is_none_or(|b| s > b.1) {
            best = Some((c, s));
        }
    }
    best
}

/// the person's choice of a card to return; None: they cancel
fn exhaust_ask(g: &Game, p: PlayerId, cands: &[CardId], cancel: &str, prompt: &str) -> Res<Option<CardId>> {
    let labels: Vec<String> = cands.iter().map(|&c| choices::card_label(g, c)).collect();
    Ok(choices::choose(g, p, "target", prompt, &labels, Some(cancel), None)?.map(|i| cands[i]))
}

/// {5}{B}, exhaust: the target is chosen now (arg: the AI's card, -1: a person chooses), the cost is paid, the flag set;
/// the ability resolves later, and does nothing (no counter either) if the card has left the graveyard by then
fn lili_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    if owner(g, src) != p || !live(g, src) {
        return Ok(false);
    }
    if exhausted(g, src) {
        crate::glog!(g, "  Liliana the Repentant has been exhausted already");
        return Ok(false);
    }
    if !sorcery_time(g, p) {
        crate::glog!(g, "  Liliana's exhaust is only for your main phase, with the stack empty");
        return Ok(false);
    }
    let cands = exhaust_cands(g, p);
    if cands.is_empty() {
        crate::glog!(g, "  Liliana's exhaust: no creature or planeswalker card in your graveyard");
        return Ok(false);
    }
    if !can_pay(g, p, 5, "B", false) {
        crate::glog!(g, "  Liliana's exhaust needs {{5}}{{B}}");
        return Ok(false);
    }
    let human = is_human(g, p);
    let cd = if human {
        let pr = "Liliana the Repentant: return which creature or planeswalker card from your graveyard?";
        match exhaust_ask(g, p, &cands, "cancel", pr)? {
            Some(c) => c,
            None => return Ok(true), // (they cancelled before paying: nothing happened)
        }
    } else {
        let want = (arg >= 0).then(|| CardId(arg as u16)).filter(|c| cands.contains(c));
        match want.or_else(|| exhaust_best(g, p, None).map(|b| b.0)) {
            Some(c) => c,
            None => return Ok(false),
        }
    };
    if !pay(g, p, 5, "B", false)?.ok() {
        return Ok(false);
    }
    g.perm_mut(src).data.set(DataKey::Exhausted, Val::Bool(true));
    g.player_mut(p).stat("lili_exhaust", 1);
    crate::glog!(g, "  {} exhausts Liliana the Repentant: {}", g.player(p).name, g.db.get(cd).name);
    // a copy of the ability (Rings of Brighthearth) is worth what the next best card is to the AI
    let worth = if human { 0.0 } else { exhaust_best(g, p, Some(cd)).map_or(0.0, |b| 0.8 * b.1) };
    let label = format!("exhaust: return {}", g.db.get(cd).name);
    ability_run_w(g, p, Some(src), None, &label, None, None, worth, |g, is_copy| {
        let t = if is_copy {
            // it chooses again; the AI leaves the original's card for the original
            if human {
                let c = exhaust_cands(g, p);
                exhaust_ask(g, p, &c, "no card", "The copy of Liliana's exhaust: return which card?")?
            } else {
                exhaust_best(g, p, Some(cd)).map(|b| b.0)
            }
        } else {
            Some(cd)
        };
        let Some(t) = t else { return Ok(()) };
        if !remove_card(&mut g.player_mut(p).gy, t) {
            crate::glog!(g, "    the exhaust finds no {} in the graveyard and does nothing", g.db.get(t).name);
            return Ok(());
        }
        let is_cmd = g.player(p).is_commander(t);
        let m = enter(g, p, t, Enter { orig: Some(p), ..Enter::default() })?;
        if is_cmd {
            g.perm_mut(m).is_cmd = true;
        }
        let st = intern(&format!("lili_ex_{}", g.db.get(t).name));
        g.player_mut(p).stat(st, 1);
        // the counter goes on this Liliana only while she is the same object, still on the battlefield
        if live(g, src) && owner(g, src) == p {
            repl::put_plus(g, src, 1);
        }
        Ok(())
    })?;
    Ok(true)
}

// ================================================================== the AI's sacrifice rule
const WHY_FLOOR: i64 = 1;
const WHY_STAIRWELL: i64 = 2;
const WHY_NO_GY: i64 = 3;

/// p controls a phased-in Tombstone Stairwell, or holds one it would cast now (a cast priority above 0 and the mana)
fn stairwell_pending(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && &*g.perm(m).name == STAIRWELL)
        || g.player(p).hand.iter().any(|&c| {
            name_is(g, c, STAIRWELL) && g.registry.get(c).and_then(|i| i.prio).is_some_and(|f| f(g, p, c) > 0) && {
                let (gn, pips) = cost_of(g, p, c).parts();
                can_pay_price(g, p, c, gn, &pips, false)
            }
        })
}

/// why the AI sacrifices Liliana now (the guide's rule), if it does
fn sac_reason(g: &Game, p: PlayerId) -> Option<i64> {
    if repl::no_graveyard(g, p) {
        Some(WHY_NO_GY)
    } else if stairwell_pending(g, p) {
        Some(WHY_STAIRWELL)
    } else if lib_len(g, p) <= LILI_LIBRARY_FLOOR {
        Some(WHY_FLOOR)
    } else {
        None
    }
}

/// the AI sacrifices Liliana through its best free outlet (arg: why)
fn lili_sac_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    if owner(g, src) != p || !live(g, src) || is_human(g, p) {
        return Ok(false);
    }
    let outs: Vec<PermId> = common::outlets(g, p).into_iter().filter(|&o| o != src).collect();
    let Some(&o) = outs.iter().max_by(|&&a, &&b| {
        common::outlet_gain(g, p, a).partial_cmp(&common::outlet_gain(g, p, b)).unwrap_or(std::cmp::Ordering::Equal)
    }) else {
        return Ok(false);
    };
    let (why, key) = match arg {
        WHY_STAIRWELL => ("a Tombstone Stairwell", "lili_left_rule_stairwell"),
        WHY_NO_GY => ("graveyard hate", "lili_left_rule_no_graveyard"),
        _ => ("the library", "lili_left_rule_floor"),
    };
    let lib = lib_len(g, p) as i64;
    // the exhaust she could have used is lost: unexhausted, payable, and a card worth it in the graveyard
    let forfeits =
        !exhausted(g, src) && can_pay(g, p, 5, "B", false) && exhaust_best(g, p, None).is_some_and(|b| b.1 >= EXH_MIN);
    crate::glog!(g, "  {} sacrifices Liliana the Repentant ({why}, {lib} cards in the library)", g.player(p).name);
    let pl = g.player_mut(p);
    pl.stat(key, 1);
    pl.stat("lili_rule_n", 1);
    pl.stat("lili_rule_lib", lib);
    if forfeits {
        pl.stat("lili_rule_forfeit", 1);
    }
    g.perm_mut(src).data.set(DataKey::RuleSac, Val::Bool(true)); // read by her death or exile hook, which counts the exit once
    common::sac_through(g, p, o, src)?;
    g.perm_mut(src).data.remove(DataKey::RuleSac); // (never left set)
    Ok(true)
}

/// her activated abilities for the AI and a person (a person never sees the sacrifice: it is the AI's play rule)
fn lili_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != owner(g, src) || !live(g, src) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    let usable = post.is_some() && !exhausted(g, src) && sorcery_time(g, p);
    if is_human(g, p) {
        // listed whenever she is unexhausted at sorcery time: the go says why it cannot be done (before paying)
        if usable {
            out.push(Opt {
                utility: 2.0,
                label: "Liliana: Exhaust {5}{B}: return a creature or planeswalker card from your graveyard".into(),
                act: Some(Action::Ability { src, f: lili_go, arg: -1 }),
            });
        }
        return Ok(out);
    }
    let mut ready = false;
    if usable && can_pay(g, p, 5, "B", false) {
        if let Some((c, s)) = exhaust_best(g, p, None).filter(|b| b.1 >= EXH_MIN) {
            ready = true;
            out.push(Opt {
                utility: (0.8 * s).min(EXH_UTIL_CAP),
                label: format!("Liliana: exhaust, return {}", g.db.get(c).name),
                act: Some(Action::Ability { src, f: lili_go, arg: c.0 as i64 }),
            });
        }
    }
    // the sacrifice waits for the exhaust in her controller's main phase (a library of 10 or more)
    let wait = ready && sorcery_time(g, p) && lib_len(g, p) >= SAC_WAIT_LIBRARY;
    if !wait
        && let Some(why) = sac_reason(g, p)
        && common::outlets(g, p).iter().any(|&o| o != src)
    {
        out.push(Opt {
            utility: LILI_SAC_UTIL,
            label: format!("sacrifice Liliana the Repentant ({} cards in the library)", lib_len(g, p)),
            act: Some(Action::Ability { src, f: lili_sac_go, arg: why }),
        });
    }
    Ok(out)
}

/// how she left: the rule's sacrifice is counted where it is made; any other sacrifice and every death by removal here
fn lili_self_dies(g: &mut Game, src: Src, _m: PermId, cause: Sym) -> Res {
    let p = owner(g, src);
    let by_rule = g.perm_mut(src).data.remove(DataKey::RuleSac).is_some();
    let pl = g.player_mut(p);
    if cause == "sac" {
        if !by_rule {
            pl.stat("lili_left_sac_other", 1);
        }
    } else {
        pl.stat("lili_left_removal", 1);
    }
    Ok(())
}

fn lili_self_exiled(g: &mut Game, src: Src, _m: PermId) -> Res {
    let p = owner(g, src);
    // the rule's sacrifice under graveyard hate: she is exiled instead of dying, and that exit is counted already
    if g.perm_mut(src).data.remove(DataKey::RuleSac).is_none() {
        g.player_mut(p).stat("lili_left_exiled", 1);
    }
    Ok(())
}

/// a Stairwell cast while she is out (the guard keeps this at zero without a free outlet)
fn lili_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster == owner(g, src) && name_is(g, c, STAIRWELL) {
        g.player_mut(caster).stat("lili_stair_cast", 1);
    }
    Ok(())
}

/// the cast rule: not at or under the cast floor, under graveyard hate, or with a Stairwell live or castable
fn lili_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if lib_len(g, p) <= LILI_CAST_FLOOR || repl::no_graveyard(g, p) || stairwell_pending(g, p) { 0 } else { LILI_PRIO }
}

/// the cast rule of the one- and two-mana fillers: not at or under the cast floor or under graveyard hate; 56 on turns 1-4
fn filler_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if lib_len(g, p) <= LILI_CAST_FLOOR || repl::no_graveyard(g, p) {
        0
    } else if g.player(p).turns <= 4 {
        FILLER_PRIO_EARLY
    } else {
        FILLER_PRIO_LATE
    }
}

// ================================================================== Unmarked Grave
fn plan(utility: f64, label: String, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Plan { f, arg }) }
}

/// what binning card c (a nonlegendary creature card in the library) is worth to this deck (PROVISIONAL)
fn unmarked_score(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let d = g.db.get(c);
    let mikaeus = g.player(p).perms.iter().any(|&m| live(g, m) && &*g.perm(m).name == "Mikaeus, the Unhallowed")
        || g.player(p).hand.iter().any(|&x| name_is(g, x, "Mikaeus, the Unhallowed"));
    match &*d.name {
        "Triskelion" if mikaeus => 10.0,
        "Grave Titan" => SC_TITAN,
        "Grim Servant" => 5.0,
        "Priest of Gix" => 4.0,
        _ => super::marchesa::card_etb_value(g, p, Some(c)),
    }
}

/// the library card Unmarked Grave puts into the graveyard for the AI: a nonlegendary creature card (the `leg` tag is the
/// engine's one reading of legendary), the best score, at least `UG_MIN`
fn unmarked_pick(g: &Game, p: PlayerId) -> Option<(CardId, f64)> {
    let mut best: Option<(CardId, f64)> = None;
    for c in crate::engine::zones::searchable(g, p) {
        let d = g.db.get(c);
        if !d.creature || d.tag(Tag::Leg) {
            continue;
        }
        let s = unmarked_score(g, p, c);
        if s >= UG_MIN && best.is_none_or(|b| s > b.1) {
            best = Some((c, s));
        }
    }
    best
}

/// the AI casts it for a card it can use: a Liliana (out and unexhausted, or in hand with the mana for both) or a Sauron
/// out, or the third creature card a Stairwell in hand needs; not with the graveyard already full of cards the exhaust
/// wants, at or under the cast floor, or under graveyard hate
fn unmarked_wanted(g: &Game, p: PlayerId, c: CardId) -> bool {
    if lib_len(g, p) <= LILI_CAST_FLOOR || repl::no_graveyard(g, p) {
        return false;
    }
    let need = loop_need(g, p, &[]);
    let wanted = exhaust_cands(g, p).into_iter().filter(|&x| exhaust_score(g, p, x, &need) >= EXH_MIN).count();
    if wanted >= UG_GY_WANTED {
        return false;
    }
    let pl = g.player(p);
    let lili_out = lilis(g, p).iter().any(|&m| !exhausted(g, m));
    let sauron_out = pl.perms.iter().any(|&m| live(g, m) && g.perm(m).name.starts_with("Sauron"));
    let lili_hand = pl
        .hand
        .iter()
        .copied()
        .find(|&x| name_is(g, x, LILI))
        .is_some_and(|x| total_mana(g, p, false) >= g.db.get(c).cmc + g.db.get(x).cmc);
    let stair = pl.hand.iter().any(|&x| name_is(g, x, STAIRWELL))
        && gy_creature_cards(g, p) + 1 == super::marchesa::STAIR_MIN_GY;
    lili_out || sauron_out || lili_hand || stair
}

fn unmarked_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if crate::ai::is_main(crate::ai::hand_key(g, p)) || is_human(g, p) || post.is_none() || !sorcery_time(g, p) {
        return Ok(vec![]);
    }
    let (gn, cp) = cost_of(g, p, c).parts();
    if !can_pay_price(g, p, c, gn, &cp, false) || !castable(g, p, c, "hand") || !unmarked_wanted(g, p, c) {
        return Ok(vec![]);
    }
    let Some((pick, _)) = unmarked_pick(g, p) else { return Ok(vec![]) };
    Ok(vec![plan(1.6, format!("Unmarked Grave ({})", g.db.get(pick).name), unmarked_go, c.0 as i64)])
}

fn unmarked_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let (gn, cp) = cost_of(g, p, c).parts();
    if !g.player(p).hand.contains(&c) || !can_pay_price(g, p, c, gn, &cp, false) {
        return Ok(false);
    }
    if !pay_price(g, p, c, gn, &cp, false)? {
        return Ok(false);
    }
    cast_card(g, p, c, intern("hand"), Ctx::default())?;
    Ok(true)
}

/// the cards that reached p's graveyard from the library go through `Event::CardsToGy` (Syr Konrad pings once for each
/// creature card), as a mill does
fn cards_to_gy(g: &mut Game, p: PlayerId, cards: Vec<CardId>) -> Res {
    if cards.is_empty() || g.hooks.is_empty() {
        return Ok(());
    }
    fire_trigger(g, Event::CardsToGy, Call::Cards { p, cards })
}

fn note_pick(g: &mut Game, p: PlayerId, c: CardId) {
    let st = intern(&format!("ug_pick_{}", g.db.get(c).name));
    g.player_mut(p).stat(st, 1);
}

/// "Search your library for a nonlegendary card, put it into your graveyard, then shuffle." JD's main decks and a person
/// keep `ai::seph_fill_resolve` (a person chooses; the main decks' own pick); an outside deck takes `unmarked_pick`. In
/// every path the card found goes through `Event::CardsToGy`, and Opposition Agent takes what is searched for.
fn unmarked_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    g.player_mut(p).stat("ug_cast", 1);
    if crate::ai::is_main(crate::ai::hand_key(g, p)) || is_human(g, p) {
        let before = g.player(p).gy.len();
        crate::ai::seph_fill_resolve(g, p, intern("unmarked"), ctx)?;
        let found: Vec<CardId> = g.player(p).gy.get(before..).unwrap_or_default().to_vec();
        for &c in &found {
            note_pick(g, p, c);
        }
        cards_to_gy(g, p, found)?;
        return Ok("gy");
    }
    let legal: Vec<CardId> =
        crate::engine::zones::searchable(g, p).into_iter().filter(|&c| !g.db.get(c).tag(Tag::Leg)).collect();
    if crate::engine::zones::agent_search(g, p, &legal, 1, "search for a nonlegendary card", false)? {
        return Ok("gy");
    }
    let Some((pick, _)) = unmarked_pick(g, p) else {
        shuffle_library(g, p);
        return Ok("gy");
    };
    let found = take_found(g, p, pick);
    note_pick(g, p, pick);
    shuffle_library(g, p); // before anything the card's arrival sets off
    if found {
        cards_to_gy(g, p, vec![pick])?;
        g.player_mut(p).gy.push(pick);
        crate::impls::t12_brago_meren::note_gy(g, pick); // Twilight Diviner's record
        crate::glog!(g, "    {} puts {} into the graveyard (Unmarked Grave)", g.player(p).name, g.db.get(pick).name);
    }
    Ok("gy")
}

// ================================================================== Dark Matter Manipulator
/// +2/+0 for every seven cards in its controller's graveyard (`self_pt` is called with `Perm.owner`, the controller)
fn dark_matter_pt(g: &Game, p: PlayerId, _m: PermId) -> (i32, i32) {
    (2 * (g.player(p).gy.len() / 7) as i32, 0)
}

/// the Gravblade Heavy registration (its size rule is applied while `g.selfpt` is on), and a count of its enter mill
fn dmm_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    super::sheoldred::selfpt_etb(g, src, p, m)?;
    if m == src {
        g.player_mut(p).stat("mills_dmm", 1);
    }
    Ok(())
}

// ================================================================== registry
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, LILI)?;
    c.etb = Some(lili_etb);
    c.as_enters = Some(lili_as_enters);
    c.self_cast = Some(lili_self_cast);
    c.tokens_enter = Some(lili_tokens);
    *c = c.enter_queues(Event::TokensEnter);
    c.options = Some(lili_options);
    c.prio = Some(lili_prio);
    c.pval = Some(LILI_PVAL);
    c.self_dies = Some(lili_self_dies);
    at_once(c, Event::SelfDies, true);
    c.self_exiled = Some(lili_self_exiled);
    at_once(c, Event::SelfExiled, true);
    c.cast = Some(lili_cast);
    at_once(c, Event::Cast, true);
    r.card(db, SUPPLIER)?.prio = Some(filler_prio);
    let c = r.card(db, DMM)?;
    c.prio = Some(filler_prio);
    c.etb = Some(dmm_etb);
    *c = c.at_once(Event::Etb); // a state registration (its size rule, enters with counters)
    c.as_enters = Some(super::sheoldred::selfpt_as);
    c.self_pt = Some(dark_matter_pt);
    let c = r.card(db, UNMARKED)?;
    c.hand_options = Some(unmarked_options);
    c.resolve = Some(unmarked_resolve);
    Ok(())
}
