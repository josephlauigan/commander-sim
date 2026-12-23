//! Damage dealt to players outside combat: "whenever a source you control deals noncombat damage to an opponent"
//! (Niv-Mizzet, Visionary; Thor; Virtue of Courage) and the noncombat half of "whenever this creature deals damage to
//! an opponent" (Curiosity, Ophidian Eye, Tandem Lookout; their combat half is `Event::CombatDamage`).
//!
//! `engine::life::lose_life_dealt` raises `Event::DamageOpp` once for each player dealt noncombat damage, with the
//! amount and the source. The source is a permanent only while its own ability resolves (`dealing`); a spell has none.
//! Life loss, prevented damage and damage redirected away from the player raise nothing.

use crate::engine::hooks::fire_trigger_where;
use crate::engine::repl;
use crate::flow::Res;
use crate::hooks::{Call, Damage, Event};
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Val};

/// The source of the damage being dealt now, and the damage triggers waiting for the ability that deals it. It belongs
/// to the call stack that is running: a copy of the game (every look-ahead) starts with a clean one, and so does a
/// response made while the ability waits on the stack (`outside`).
#[derive(Debug, Default)]
pub struct DamageState {
    /// the permanent whose ability is dealing damage (None: a spell, or nothing card code can watch)
    pub source: Option<PermId>,
    /// > 0 while such an ability resolves: the damage triggers wait until it has finished (CR 603.3)
    hold: u32,
    /// damage triggers are waiting on `hold`
    waiting: bool,
}

impl Clone for DamageState {
    /// a copied game runs on its own call stack: nothing there will end the holds of this one
    fn clone(&self) -> DamageState {
        DamageState::default()
    }
}

/// Run `f`, what a player does with priority: it is no part of the ability that waits below it, so what it deals has
/// its own source and what that triggers is not held back.
pub fn outside<T>(g: &mut Game, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    let mut held = std::mem::take(&mut g.dmg);
    let r = f(g);
    held.waiting |= g.dmg.waiting;
    g.dmg = held;
    r
}

/// does `m` have `keyword` (infect, lifelink) as the source of damage now, or did it as it last existed on the
/// battlefield, if it has left (CR 608.2h)?
pub fn source_has(g: &Game, m: PermId, keyword: &str) -> bool {
    if g.perm(m).on_bf {
        return crate::engine::chars::has_keyword(g, m, keyword) || (keyword == "lifelink" && g.perm(m).lifelink);
    }
    let bit = if keyword == "infect" { LKI_INFECT } else { LKI_LIFELINK };
    matches!(g.perm(m).data.get(DataKey::LkiSource), Some(Val::Int(k)) if k & bit != 0)
}

const LKI_INFECT: i64 = 1;
const LKI_LIFELINK: i64 = 2;

/// `zones::leave`, as `m` is about to leave the battlefield: what it was as a source of damage
pub fn note_leaving(g: &mut Game, m: PermId) {
    let mut k = 0;
    if g.is_creature(m) {
        if source_has(g, m, "infect") {
            k |= LKI_INFECT;
        }
        if source_has(g, m, "lifelink") {
            k |= LKI_LIFELINK;
        }
    }
    if k != 0 {
        g.perm_mut(m).data.set(DataKey::LkiSource, Val::Int(k));
    } else {
        g.perm_mut(m).data.remove(DataKey::LkiSource);
    }
}

/// Run `f`, an ability of the permanent `src` (None: no permanent). Damage it deals has `src` as its source, and what
/// that damage triggers waits until `f` has finished: several players are dealt their damage first, then state-based
/// actions (a player at 0 is gone before the draws), then the triggers.
pub fn dealing<T>(g: &mut Game, src: Option<PermId>, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    let prev = std::mem::replace(&mut g.dmg.source, src);
    g.dmg.hold += 1;
    let r = f(g);
    g.dmg.hold -= 1;
    g.dmg.source = prev;
    let v = r?;
    if g.dmg.hold == 0 && g.dmg.waiting && g.resolving == 0 {
        g.dmg.waiting = false;
        crate::engine::life::check_state(g)?;
        crate::engine::stack::flush_if_idle(g)?;
    }
    Ok(v)
}

/// `dealing` by `src` when it names a permanent; else the source already set stands
pub fn dealing_from<T>(g: &mut Game, src: Option<PermId>, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    let src = src.or(g.dmg.source);
    dealing(g, src, f)
}

fn sees(g: &Game, m: PermId, hit: &Damage) -> bool {
    g.perm(m).cd.and_then(|c| g.registry.get(c)).and_then(|i| i.damage_opp).is_some_and(|w| (w.sees)(g, m, hit))
}

/// player d was dealt n noncombat damage by a source `actor` controls (None: nobody's)
pub fn dealt(g: &mut Game, actor: Option<PlayerId>, d: PlayerId, n: i32) -> Res {
    if n <= 0 || g.hooks.is_empty() {
        return Ok(());
    }
    let hit = Damage { actor, source: g.dmg.source, d, n };
    let hold = g.dmg.hold > 0;
    if hold {
        g.resolving += 1; // queued, not put on the stack yet
        g.dmg.waiting = true;
    }
    let r = fire_trigger_where(g, Event::DamageOpp, Call::DamageOpp(hit), &|g, m| sees(g, m, &hit), false);
    if hold {
        g.resolving -= 1;
    }
    r
}

/// does the source of the damage being dealt have infect? (its noncombat damage to a player is poison counters: CR 120.3b)
pub fn infects(g: &Game) -> bool {
    g.dmg.source.is_some_and(|m| source_has(g, m, "infect"))
}

/// the poison counters an infect source's n noncombat damage gives d
pub fn infect(g: &mut Game, actor: Option<PlayerId>, d: PlayerId, n: i32) {
    let by = actor.or_else(|| g.dmg.source.map(|m| g.perm(m).owner)).unwrap_or(d);
    repl::give_poison(g, by, d, n, repl::Path::POISON);
    crate::glog!(g, "    {} gets {} poison counters (infect)", g.player(d).name, n);
}
