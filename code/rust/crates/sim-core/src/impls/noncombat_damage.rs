//! Damage dealt to players: "whenever a source you control deals noncombat damage to an opponent" (Niv-Mizzet,
//! Visionary; Thor; Virtue of Courage) and "whenever this creature deals damage to an opponent" (Curiosity, Ophidian
//! Eye, Tandem Lookout; `DamageWatch::combat`).
//!
//! `engine::life::lose_life_dealt` raises `Event::DamageOpp` once for each player dealt noncombat damage, with the
//! amount and the source; combat raises it for the watchers that count combat damage (`combat_dealt`). The source is a
//! permanent only while its own ability resolves (a spell has none). It is set where an ability is run: queued triggers
//! (`stack::call`, `hooks::run_hook`), activations (`ai::act::perform`, a person's permanent and land abilities), and
//! the triggers the engine runs on the spot (magecraft pings, Kaervek, Warleader's Call, Kuja's Wizards).
//! Life loss, prevented damage and damage redirected away from the player raise nothing.

use crate::engine::hooks::fire_trigger_where;
use crate::engine::repl;
use crate::flow::Res;
use crate::hooks::{Call, Damage, Event};
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Val};

/// The damage triggers waiting for the ability that deals the damage (its source is `Game::damage_src`). It belongs
/// to the call stack that is running: a copy of the game (every look-ahead) starts with a clean one, and so does a
/// response made while the ability waits on the stack (`outside`).
#[derive(Debug, Default)]
pub struct DamageState {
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
    let src = g.damage_src.take();
    let r = f(g);
    g.damage_src = src;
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
    let prev = std::mem::replace(&mut g.damage_src, src);
    g.dmg.hold += 1;
    let r = f(g);
    g.dmg.hold -= 1;
    g.damage_src = prev;
    let v = r?;
    if g.dmg.hold == 0 && g.dmg.waiting && g.resolving == 0 {
        g.dmg.waiting = false;
        crate::engine::life::check_state(g)?;
        crate::engine::stack::flush_if_idle(g)?;
    }
    Ok(v)
}

/// `dealing` for a trigger that the trigger loop is resolving: what its damage triggers stays queued for that loop
/// instead of going on the stack from in here, so a loop of triggers runs flat however long it lasts.
pub fn resolving<T>(g: &mut Game, src: Option<PermId>, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    let prev = std::mem::replace(&mut g.damage_src, src);
    g.dmg.hold += 1;
    let r = f(g);
    g.dmg.hold -= 1;
    g.damage_src = prev;
    let v = r?;
    if g.dmg.hold == 0 && g.dmg.waiting {
        g.dmg.waiting = false;
        crate::engine::life::check_state(g)?;
    }
    Ok(v)
}

/// p draws n for a "whenever ... deals damage, draw" ability. What the draws trigger (a Niv-Mizzet's ping, which
/// deals damage, which draws) is queued, not resolved from inside the draw.
pub fn draw(g: &mut Game, p: PlayerId, n: u32) -> Res {
    g.resolving += 1;
    let r = crate::engine::zones::draw(g, p, n, false);
    g.resolving -= 1;
    r?;
    // inside a trigger or an ability (`hold`), the loop that runs it takes them up
    if g.dmg.hold == 0 { crate::engine::stack::flush_if_idle(g) } else { Ok(()) }
}

/// `dealing` by `src` when it names a permanent; else the source already set stands
pub fn dealing_from<T>(g: &mut Game, src: Option<PermId>, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    let src = src.or(g.damage_src);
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
    let hit = Damage { actor, source: g.damage_src, d, n };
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

/// creature `a` dealt n combat damage to player d: the watchers of any damage hear it. Their condition is read now, as
/// the damage is dealt, so one that leaves before the trigger resolves (a creature dying in the same combat) has still
/// triggered.
pub fn combat_dealt(g: &mut Game, actor: PlayerId, a: PermId, d: PlayerId, n: i32) -> Res {
    if n <= 0 || g.hooks.is_empty() {
        return Ok(());
    }
    let hit = Damage { actor: Some(actor), source: Some(a), d, n };
    let combat = |g: &Game, m: PermId| {
        g.perm(m).cd.and_then(|c| g.registry.get(c)).and_then(|i| i.damage_opp).is_some_and(|w| w.combat)
    };
    fire_trigger_where(g, Event::DamageOpp, Call::DamageOpp(hit), &|g, m| combat(g, m) && sees(g, m, &hit), false)
}

/// does the source of the damage being dealt have infect? (its noncombat damage to a player is poison counters: CR 120.3b)
pub fn infects(g: &Game) -> bool {
    g.damage_src.is_some_and(|m| source_has(g, m, "infect"))
}

/// the poison counters an infect source's n noncombat damage gives d
pub fn infect(g: &mut Game, actor: Option<PlayerId>, d: PlayerId, n: i32) {
    let by = actor.or_else(|| g.damage_src.map(|m| g.perm(m).owner)).unwrap_or(d);
    repl::give_poison(g, by, d, n, repl::Path::POISON);
    let from = g.damage_src.map_or("a source with infect", |m| &*g.perm(m).name).to_string();
    let (name, total) = (g.player(d).name.to_string(), g.player(d).poison);
    crate::glog!(g, "    {from} deals {n} to {name}: {total} poison counters (infect)");
}
