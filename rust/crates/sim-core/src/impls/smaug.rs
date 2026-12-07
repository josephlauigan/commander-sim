//! Smaug the Magnificent ({2}{R}{R}, 4/3 flying, haste), tested in Kefka and Tymna/Kraum with `--swap`.
//!
//! - *At the beginning of your upkeep, create a Treasure token* is the compiled upkeep ability (dsl).
//! - *Whenever Smaug attacks, he deals damage equal to the number of Treasures you control to any target* is
//!   `smaug_attack`: X is counted as the trigger resolves (before blockers). The target: a player it kills (the one with
//!   the least life), else the most valuable creature or planeswalker X damage kills (an opposing flier or reach
//!   creature that could block Smaug counts extra), else the opponent with the least life. X = 0 does nothing.

use crate::cards::{CardDb, Types};
use crate::dsl::has_kw;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::{check_state, lose_life};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::{target_window, trigger_window};
use crate::engine::values::{etgh, indestructible, pval, untargetable};
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;

pub const SMAUG: &str = "Smaug the Magnificent";

/// the permanent Smaug's X damage should kill, if any, among those `ok` allows: (it, the damage that kills it)
pub fn smaug_target(g: &Game, p: PlayerId, x: i32, ok: &dyn Fn(PermId) -> bool) -> Option<(PermId, i32)> {
    let mut best: Option<(PermId, i32, f64)> = None;
    for q in g.opps(p) {
        for &m in &g.player(q).perms {
            let pm = g.perm(m);
            if !pm.on_bf || pm.phased || untargetable(g, m) || !ok(m) || repl::no_damage(g, m) || indestructible(g, m) {
                continue;
            }
            let walker = pm.cd.is_some_and(|c| g.db.get(c).types.has(Types::PLANESWALKER));
            let (cost, mut val) = if g.is_creature(m) {
                (etgh(g, m).max(1), pval(g, m))
            } else if walker {
                (pm.loyalty.unwrap_or(0).max(1), pval(g, m))
            } else {
                continue;
            };
            if cost > x {
                continue;
            }
            // a creature that can block a flier keeps Smaug home
            if g.is_creature(m) && (has_kw(g, m, "flying") || has_kw(g, m, "reach")) {
                val += 2.0;
            }
            if val >= 1.0 && best.is_none_or(|b| val > b.2) {
                best = Some((m, cost, val));
            }
        }
    }
    best.map(|(m, c, _)| (m, c))
}

/// Smaug's AI target for X damage: an opponent it kills (the one with the least life), else the permanent X kills
/// (`smaug_target`), else the opponent with the least life; only a legal target of Smaug's damage (`src`) is named. Pure.
fn smaug_pick(g: &Game, p: PlayerId, x: i32, src: PermId) -> Option<TrigChoice> {
    let legal = choice::any_target(g, p, Some(src));
    let opps: Vec<PlayerId> = g.opps(p).filter(|&q| legal.contains(&Tgt::Player(q))).collect();
    if let Some(q) = opps.iter().copied().filter(|&q| g.player(q).life <= x).min_by_key(|&q| g.player(q).life) {
        return Some(TrigChoice::of_player(q));
    }
    if let Some((m, _)) = smaug_target(g, p, x, &|m| legal.contains(&Tgt::Perm(m))) {
        return Some(TrigChoice::of_perm(m));
    }
    opps.iter().copied().min_by_key(|&q| g.player(q).life).map(TrigChoice::of_player).or_else(|| {
        // no opponent can be named: the legal creature or planeswalker worth most
        let ms: Vec<PermId> = legal.iter().filter_map(|t| if let Tgt::Perm(m) = *t { Some(m) } else { None }).collect();
        crate::engine::zones::max_by(&ms, |m| pval(g, m)).map(TrigChoice::of_perm)
    })
}

/// "Whenever Smaug attacks, he deals damage equal to the number of Treasures you control to any target." The target is
/// chosen as the trigger goes on the stack and checked again as it resolves (CR 601.2c, 608.2b); X is counted as it resolves.
fn smaug_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let o = crate::engine::hooks::trigger_controller(g, src);
    // the trigger on the stack exists without Smaug (CR 113.7a): only the attack declaration is read
    if o != p || !atk.contains(&src) {
        return Ok(vec![]);
    }
    // no intervening "if" (CR 603.4): with no Treasures now it still triggers, and counts those it has as it resolves
    if g.opps(p).next().is_none() {
        return Ok(vec![]);
    }
    let cands = |g: &Game| choice::any_target(g, o, Some(src));
    let legal = |g: &Game, t: Tgt| choice::any_target_legal(g, o, Some(src), t);
    let slot = Slot::one("Smaug: damage equal to your Treasures to which target?", &cands, &legal);
    let ai = |g: &Game| smaug_pick(g, o, g.player(o).treasures as i32, src);
    let Some(ch) =
        target_window(g, o, Some(src), "damage equal to your Treasures", Some(4.0), &Spec::single(&slot), &ai)?
    else {
        return Ok(vec![]);
    };
    // X is the Treasures you control as the trigger resolves
    let x = g.player(p).treasures as i32;
    if x == 0 {
        return Ok(vec![]);
    }
    if crate::human::is_human(g, p) {
        let t = match ch.slot(0).next() {
            Some(Tgt::Perm(m)) => crate::human::Target::Perm(m),
            Some(Tgt::Player(q)) => crate::human::Target::Player(q),
            _ => return Ok(vec![]),
        };
        crate::human::choices::apply_damage_by(g, p, t, x, "Smaug", "burn", None)?;
        return Ok(vec![]);
    }
    match ch.slot(0).next() {
        Some(Tgt::Player(q)) => {
            crate::glog!(g, "    Smaug deals {x} damage to {}", g.player(q).name);
            lose_life(g, q, x, Some(p), "burn", None)?;
        }
        Some(Tgt::Perm(m)) => {
            crate::glog!(g, "    Smaug deals {x} damage to {}", g.perm(m).name);
            if g.perm(m).loyalty.is_some() && !g.is_creature(m) {
                let l = g.perm(m).loyalty.unwrap_or(0) - x;
                g.perm_mut(m).loyalty = Some(l);
                if l <= 0 {
                    apply_removal(g, Some(p), m, &format!("dmg{x}"), None)?;
                }
            } else {
                // exactly X, counted as the trigger resolves: the target was chosen as it went on the stack, so X is
                // not raised to what kills it now. The creature dies only if X (with damage already marked) is lethal.
                let dealt = crate::engine::life::creature_damage(g, p, Some(src), m, x);
                if etgh(g, m) <= dealt + crate::human::combos::marked(g, m) {
                    apply_removal(g, Some(p), m, &format!("dmg{x}"), None)?;
                } else if g.perm(m).owner == p || crate::engine::ward::pay_ward(g, p, m)? {
                    crate::human::combos::mark(g, m, dealt);
                    crate::glog!(g, "    {} survives the damage", g.perm(m).name);
                }
            }
        }
        _ => {}
    }
    check_state(g).map(|_| vec![])
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, SMAUG)?.attack = Some(smaug_attack);
    Ok(())
}

/// Smaug the Impenetrable's noncombat-damage trigger. Called with damage actually dealt, including when
/// indestructible keeps it alive. This is not entering or token creation until the trigger resolves.
pub fn impenetrable_damaged(g: &mut Game, m: PermId, n: i32) -> Res {
    let x = g.perm(m);
    if n <= 0 || !x.on_bf || x.phased || x.neutered || x.name != "Smaug the Impenetrable" {
        return Ok(());
    }
    let p = x.owner;
    if trigger_window(g, p, Some(m), "create Treasures for noncombat damage", Some(4.0))? {
        crate::engine::zones::add_treasure(g, p, n)?;
    }
    Ok(())
}
