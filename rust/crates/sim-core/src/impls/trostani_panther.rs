//! Black Panther, Wakandan King ({G}{W}, 2/2 first strike; registered with the Trostani deck, 2026-11-28).
//!
//! - **Survey the Realm**: "Whenever Black Panther or another creature you control enters, put a +1/+1 counter on target
//!   land you control." One trigger for each creature, and for each creature token (`queue_etb_per_token`, as Trostani's).
//!   The counter is placed through every counter effect: Doubling Season and Innkeeper's Talent level 3 double it,
//!   Branching Evolution and Hardened Scales do not (the land is no creature). The AI puts it on the land with the most
//!   counters (they must be on one land to move together), never on a land that sacrifices itself (Fabled Passage, Evolving
//!   Wilds); a person picks the land.
//! - **Mine Vibranium**: "{3}: Move all +1/+1 counters from target land you control onto target creature. If one or more
//!   +1/+1 counters are moved this way, you gain that much life and draw a card." A move is no placement: Doubling Season
//!   and the rest do not apply, and the life is the number moved. Wildwood
//!   Scourge sees the counters put on another creature of its controller. The AI uses it at an opponent's end step with the
//!   mana to spare and the best of its creatures as the target; a person may use it at any time.

use crate::engine::life::gain;
use crate::engine::mana::{can_pay, pay};
use crate::engine::repl;
use crate::engine::stack::{ability_window, trigger_window};
use crate::engine::values::pval;
use crate::engine::zones::{draw, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;

const PANTHER: &str = "Black Panther, Wakandan King";
const COST: u32 = 3;

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn human(g: &Game, p: PlayerId) -> bool {
    crate::human::is_human(g, p)
}

/// the lands p controls that Survey the Realm and Mine Vibranium may target
fn lands(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).lands.iter().copied().filter(|&l| live(g, l) && g.perm(l).owner == p).collect()
}

/// a land the AI would rather not keep counters on: it sacrifices itself
fn fetches(g: &Game, l: PermId) -> bool {
    matches!(&*g.perm(l).name, "Fabled Passage" | "Evolving Wilds")
}

/// the land the AI puts the counter on: the one with the most counters, a land that stays before one that fetches
fn best_land(g: &Game, p: PlayerId) -> Option<PermId> {
    let ls = lands(g, p);
    max_by(&ls, |l| g.perm(l).plus as f64 * 10.0 - if fetches(g, l) { 100.0 } else { 0.0 })
}

// ================================================================== Survey the Realm
fn survey_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if p != crate::engine::hooks::trigger_controller(g, src) || !g.is_creature(m) {
        return Ok(());
    }
    let cands = lands(g, p);
    if cands.is_empty() {
        return Ok(());
    }
    const NAME: &str = "a +1/+1 counter on target land you control";
    if g.trig_probe {
        // only whether the trigger goes on the stack: its target is chosen (and a person asked) once
        return trigger_window(g, p, Some(src), NAME, Some(2.0)).map(|_| ());
    }
    let land = if human(g, p) && cands.len() > 1 {
        let prompt = "Black Panther: put a +1/+1 counter on which land?";
        crate::human::cards::pick_perm(g, p, "target", prompt, &cands, None)?.unwrap_or(cands[0])
    } else {
        best_land(g, p).unwrap_or(cands[0])
    };
    if !trigger_window(g, p, Some(src), NAME, Some(2.0))? || !live(g, land) {
        return Ok(()); // (its only target is gone)
    }
    let k = repl::put_counters(g, p, land, 1);
    if k > 0 {
        crate::glog!(g, "    {}: {} +1/+1 counter(s) on {}", g.perm(src).name, k, g.perm(land).name);
    }
    g.bf_ver += 1;
    Ok(())
}

/// creature tokens entered under p's control (a run-now hook): one of the enters triggers for each token
fn survey_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != g.perm(src).owner {
        return Ok(());
    }
    let toks: Vec<PermId> = toks.iter().copied().filter(|&t| g.is_creature(t)).collect();
    crate::engine::hooks::queue_etb_per_token(g, src, p, &toks)
}

// ================================================================== Mine Vibranium
/// the lands of p with at least one counter
fn loaded(g: &Game, p: PlayerId) -> Vec<PermId> {
    lands(g, p).into_iter().filter(|&l| g.perm(l).plus > 0).collect()
}

/// the creatures `o` may target with Mine Vibranium: any creature on the battlefield, ours or an opponent's
fn creature_targets(g: &Game, o: PlayerId, src: PermId) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| live(g, m) && g.is_creature(m) && super::trostani_counters::targetable_by(g, o, src, m))
        .collect()
}

/// {3}: the AI uses it at an opponent's end step with a loaded land and the mana to spare; a person may use it any time
fn mine_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || !live(g, src) || g.perm(src).neutered || !can_pay(g, p, COST, "", false) {
        return Ok(vec![]);
    }
    let ls = loaded(g, p);
    if ls.is_empty() {
        return Ok(vec![]);
    }
    if !human(g, p) && !(post.is_none() && g.active != Some(p)) {
        return Ok(vec![]);
    }
    let n = ls.iter().map(|&l| g.perm(l).plus).max().unwrap_or(0);
    Ok(vec![Opt {
        utility: 1.0 + 0.35 * n as f64, // a card, and the life
        label: format!("{PANTHER}: Mine Vibranium (move {n} counters, gain {n}, draw a card)"),
        act: Some(Action::Ability { src, f: mine_go, arg: 0 }),
    }])
}

fn mine_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src)
        || g.perm(src).owner != p
        || g.perm(src).neutered
        || loaded(g, p).is_empty()
        || !can_pay(g, p, COST, "", false)
    {
        return Ok(false);
    }
    let from = loaded(g, p);
    let to = creature_targets(g, p, src);
    if to.is_empty() {
        return Ok(false);
    }
    let (land, target) = if human(g, p) {
        let l = if from.len() > 1 {
            crate::human::cards::pick_perm(
                g,
                p,
                "target",
                "Mine Vibranium: move the counters from which land?",
                &from,
                None,
            )?
            .unwrap_or(from[0])
        } else {
            from[0]
        };
        let t = if to.len() > 1 {
            crate::human::cards::pick_perm(
                g,
                p,
                "target",
                "Mine Vibranium: move the counters onto which creature?",
                &to,
                None,
            )?
            .unwrap_or(to[0])
        } else {
            to[0]
        };
        (l, t)
    } else {
        // the biggest pile onto our best creature (an opponent's creature only when we have none)
        let l = max_by(&from, |l| g.perm(l).plus as f64).unwrap_or(from[0]);
        let mine: Vec<PermId> = to.iter().copied().filter(|&m| g.perm(m).owner == p).collect();
        let pool = if mine.is_empty() { &to } else { &mine };
        (l, max_by(pool, |m| pval(g, m)).unwrap_or(pool[0]))
    };
    if !pay(g, p, COST, "", false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} activates {}: Mine Vibranium", g.player(p).name, PANTHER);
    if ability_window(g, p, Some(src), "move all +1/+1 counters from a land onto a creature", None, Some(target))? {
        mine_resolve(g, src, p, land, target)?;
    }
    Ok(true)
}

/// Mine Vibranium as it resolves. A target that is gone or illegal moves nothing (so no life and no card); the counters on
/// the land now are the ones moved. Not a placement: no doubler applies. Returns how many moved.
pub fn mine_resolve(g: &mut Game, src: PermId, p: PlayerId, land: PermId, target: PermId) -> Res<i32> {
    let ok_target = live(g, target)
        && g.is_creature(target)
        && super::trostani_counters::targetable_by(g, p, src, target)
        && (g.perm(target).owner == p || crate::engine::ward::pay_ward(g, p, target)?);
    if !live(g, land) || g.perm(land).owner != p || !ok_target {
        return Ok(0);
    }
    let n = g.perm(land).plus;
    if n <= 0 {
        return Ok(0);
    }
    repl::resolving_with(g, |g| {
        g.perm_mut(land).plus = 0;
        let plus = &mut g.perm_mut(target).plus;
        *plus = plus.saturating_add(n);
        repl::scourge_grows(g, target); // "whenever one or more +1/+1 counters are put on another creature"
        Ok(())
    })?;
    g.bf_ver += 1;
    crate::glog!(
        g,
        "    {} moves {} +1/+1 counters from {} onto {}",
        g.perm(src).name,
        n,
        g.perm(land).name,
        g.perm(target).name
    );
    gain(g, p, n)?;
    draw(g, p, 1, false)?;
    Ok(n)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &crate::cards::CardDb) -> Result<(), String> {
    let c = r.card(db, PANTHER)?;
    c.etb = Some(survey_etb);
    c.tokens_enter = Some(survey_tokens);
    *c = c.enter_queues(Event::TokensEnter);
    c.options = Some(mine_options);
    Ok(())
}
