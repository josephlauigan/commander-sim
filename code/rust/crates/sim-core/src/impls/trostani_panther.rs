//! Black Panther, Wakandan King ({G}{W}, 2/2 first strike; registered with the Trostani deck, 2026-11-28).
//!
//! - **Survey the Realm**: "Whenever Black Panther or another creature you control enters, put a +1/+1 counter on target
//!   land you control." One trigger for each creature, and for each creature token (`queue_etb_per_token`, as Trostani's).
//!   The counter is placed through every counter effect: Doubling Season and Innkeeper's Talent level 3 double it,
//!   Branching Evolution and Hardened Scales do not (the land is no creature, unless it is animated). The AI puts it on the
//!   land with the most counters (they must be on one land to move together), never on a land that sacrifices itself
//!   (Fabled Passage, Evolving Wilds) while another land can take it; a person picks the land.
//! - **Mine Vibranium**: "{3}: Move all +1/+1 counters from target land you control onto target creature. If one or more
//!   +1/+1 counters are moved this way, you gain that much life and draw a card." To move a counter is to remove it and put
//!   it onto the second object (CR 122.5; the Bioshift ruling of 2013-01-24: "any abilities that care about a counter being
//!   removed or placed will apply"), so the counters go onto the creature through every counter effect (Doubling Season,
//!   Hardened Scales, Branching Evolution, Conclave Mentor ...), and nothing moves where they cannot be put (Solemnity). The
//!   life is the number removed from the land, whatever a replacement then made of the placement. Wildwood Scourge sees the
//!   counters put on another creature of its controller. The AI uses it at an opponent's end step with the mana to spare
//!   and a loaded land, onto the best of its creatures; a person may use it at any time, on any land.
//!
//! A land is a legal target when it is on the battlefield under its controller's control, not phased out, and neither
//! shrouded nor protected from the Panther's colours. A land that is animated (`impls::lands::animate` parks it, a creature
//! stands in for it in `Player.perms`) is still a land.

use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::gain;
use crate::engine::mana::{can_pay, pay};
use crate::engine::repl;
use crate::engine::stack::target_window;
use crate::engine::values::{colors_of, has_type, pval, untargetable_by_its_controller};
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

/// the lands p controls that `src`'s abilities may target: on the battlefield, not phased out, not shrouded and not
/// protected from `src`'s colours (an animated land stands in `Player.perms`: it is a land and a creature)
fn lands(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let shades = colors_of(g, src);
    let animated = g.player(p).perms.iter().copied().filter(|&m| has_type(g, m, "land"));
    let mut out: Vec<PermId> = vec![];
    for l in g.player(p).lands.iter().copied().chain(animated) {
        if live(g, l) && g.perm(l).owner == p && !untargetable_by_its_controller(g, l, shades) && !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

/// a land the AI would rather not keep counters on: it sacrifices itself
fn fetches(g: &Game, l: PermId) -> bool {
    matches!(&*g.perm(l).name, "Fabled Passage" | "Evolving Wilds")
}

/// the land the AI puts the counter on: the one with the most counters; a land that fetches only when it has no other
fn best_land(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    let ls = lands(g, p, src);
    let stay: Vec<PermId> = ls.iter().copied().filter(|&l| !fetches(g, l)).collect();
    let pool = if stay.is_empty() { &ls } else { &stay };
    max_by(pool, |l| g.perm(l).plus as f64)
}

// ================================================================== Survey the Realm
fn survey_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if p != crate::engine::hooks::trigger_controller(g, src) || !g.is_creature(m) {
        return Ok(());
    }
    let cands = |g: &Game| lands(g, p, src).into_iter().map(Tgt::Perm).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("Black Panther: put a +1/+1 counter on which land?", &cands, &legal);
    let ai = |g: &Game| best_land(g, p, src).map(|l| TrigChoice::of(Tgt::Perm(l)));
    const NAME: &str = "a +1/+1 counter on target land you control";
    let Some(ch) = target_window(g, p, Some(src), NAME, Some(2.0), &Spec::single(&slot), &ai)? else {
        return Ok(()); // no target, countered, or the land gone
    };
    let Some(land) = ch.perm(0) else { return Ok(()) };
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
/// the lands of p with at least one +1/+1 counter that `src` may target
fn loaded(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    lands(g, p, src).into_iter().filter(|&l| g.perm(l).plus > 0).collect()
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

/// is there a counter on one of p's lands to move, and a creature to take it? (without one no card is drawn)
pub(crate) fn can_move(g: &Game, p: PlayerId, src: PermId) -> bool {
    !loaded(g, p, src).is_empty() && !creature_targets(g, p, src).is_empty()
}

/// {3}: a person may use it at any time, on any land (the ability needs no counter on it: it then moves none); the AI
/// uses it at an opponent's end step with a loaded land and the mana to spare
fn mine_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || !live(g, src) || g.perm(src).neutered || !can_pay(g, p, COST, "", false) {
        return Ok(vec![]);
    }
    let person = human(g, p);
    let ls = if person { lands(g, p, src) } else { loaded(g, p, src) };
    if ls.is_empty() || creature_targets(g, p, src).is_empty() {
        return Ok(vec![]);
    }
    if !person && !(post.is_none() && g.active != Some(p)) {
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
    if !live(g, src) || g.perm(src).owner != p || g.perm(src).neutered || !can_pay(g, p, COST, "", false) {
        return Ok(false);
    }
    let person = human(g, p);
    let from = if person { lands(g, p, src) } else { loaded(g, p, src) };
    let to = creature_targets(g, p, src);
    if from.is_empty() || to.is_empty() {
        return Ok(false);
    }
    let (land, target) = if person {
        let l = if from.len() > 1 {
            let prompt = "Mine Vibranium: move the counters from which land?";
            crate::human::cards::pick_perm(g, p, "target", prompt, &from, None)?.unwrap_or(from[0])
        } else {
            from[0]
        };
        let t = if to.len() > 1 {
            let prompt = "Mine Vibranium: move the counters onto which creature?";
            crate::human::cards::pick_perm(g, p, "target", prompt, &to, None)?.unwrap_or(to[0])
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
    if !pay(g, p, COST, "", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} activates {}: Mine Vibranium", g.player(p).name, PANTHER);
    let rule = crate::state::AimRule {
        ok: std::sync::Arc::new(crate::engine::stack::rule::creature),
        more: false,
        each: false,
        any: false,
        numbered: None,
    };
    let name = "move all +1/+1 counters from a land onto a creature";
    let aimed = [crate::human::Target::Perm(target)];
    crate::engine::stack::ability_run_at(g, p, Some(src), None, name, None, &aimed, rule, |g, ts, is_copy| {
        let Some(&crate::human::Target::Perm(target)) = ts.first() else { return Ok(()) };
        let (mut l, mut t) = (land, target);
        // a copy may take new targets: the person's choice
        if is_copy && person {
            let (from, to) = (lands(g, p, src), creature_targets(g, p, src));
            let prompt = "The copy of Mine Vibranium: move the counters from which land?";
            let keep = Some("keep the targets");
            if let Some(x) = crate::human::cards::pick_perm(g, p, "target", prompt, &from, keep)? {
                let prompt = "The copy of Mine Vibranium: move the counters onto which creature?";
                if let Some(y) = crate::human::cards::pick_perm(g, p, "target", prompt, &to, keep)? {
                    (l, t) = (x, y);
                }
            }
        }
        mine_resolve(g, src, p, l, t).map(drop)
    })?;

    Ok(true)
}

/// Mine Vibranium as it resolves. A target that is gone or illegal moves nothing (so no life and no card); the counters on
/// the land now are the ones moved. A move is a removal and a placement: the counters go onto the creature through every
/// counter effect, and where none can be put (Solemnity) nothing is removed (CR 122.5). It gains the number removed and
/// draws, all before the triggers of the placement (a Wildwood Scourge) go on the stack. Returns how many were removed.
pub fn mine_resolve(g: &mut Game, src: PermId, p: PlayerId, land: PermId, target: PermId) -> Res<i32> {
    if !lands(g, p, src).contains(&land) {
        return Ok(0);
    }
    let ok_target = live(g, target)
        && g.is_creature(target)
        && super::trostani_counters::targetable_by(g, p, src, target)
        && (g.perm(target).owner == p || crate::engine::ward::pay_ward(g, p, target)?);
    let n = g.perm(land).plus;
    // (only whether counters can be put at all: Solemnity. The full step would ask a person to order the effects twice)
    if !ok_target || n <= 0 || repl::counters(g, p, repl::On::Perm(target), repl::Ctr::Plus, n, repl::Path::SOLEMN) <= 0
    {
        return Ok(0);
    }
    let mut landed = 0;
    repl::resolving_with(g, |g| {
        g.perm_mut(land).plus = 0;
        landed = repl::put_counters(g, p, target, n);
        gain(g, p, n)?;
        draw(g, p, 1, false)
    })?;
    g.bf_ver += 1;
    crate::glog!(
        g,
        "    {} moves {} +1/+1 counters from {} onto {} ({} land)",
        g.perm(src).name,
        n,
        g.perm(land).name,
        g.perm(target).name,
        landed
    );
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
