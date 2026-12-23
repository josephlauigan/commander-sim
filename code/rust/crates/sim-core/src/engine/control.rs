//! Control change and goad as engine verbs (t6-e-control).
//!
//! `gain_control` moves a permanent between players' `perms` lists with a duration; `goad` marks a creature with the
//! goading player and a duration. Card code calls these (Dack's donation, Loki's Scepter, Volatile Stormdrake's
//! exchange, Sudden Substitution, Zealous Conscripts-style steals via `marchesa::steal`) instead of moving
//! permanents itself. The reading side of goad (`goaded_by`, `goad_attackers`) stays in `impls::t0_zurgo`.

use crate::ids::{PermId, PlayerId};
use crate::state::*;

/// how long a control-changing effect lasts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    /// until end of turn: the creature is untapped and hasty, and goes back at the end step (Threaten effects)
    EndOfTurn,
    /// for the rest of the game (gain control without a duration, a donation): summoning sick under the new controller
    Permanent,
    /// for as long as the gaining player controls this permanent
    WhileControls(PermId),
    /// for as long as this Aura is attached to it
    Attached(PermId),
    /// for as long as this player is the monarch
    Monarch(PlayerId),
}

/// how long a goad lasts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoadFor {
    /// until the goading player's next turn (the printed duration of most goad cards)
    NextTurn,
    /// for the rest of the game (Dack Fayden's creatures)
    Forever,
}

/// Which of its controller's lists the types of permanent m put it in: (`Player::perms`, `Player::lands`). A creature
/// token that is a land (Astral Dragon's copy) is in both; a creature standing in for an animated land is a permanent.
pub fn lists_of(g: &Game, m: PermId) -> (bool, bool) {
    let x = g.perm(m);
    let stand_in = matches!(x.data.get(DataKey::Land), Some(Val::Land(_)));
    if stand_in || !x.data.truthy(DataKey::LandFace) && !x.cd.is_some_and(|c| g.db.get(c).land) {
        return (true, false);
    }
    (x.token && g.is_creature(m), true)
}

/// List permanent m under its controller in exactly the lists its types say, and under nobody else. Every change of
/// controller or of card types goes through here.
pub fn relist(g: &mut Game, m: PermId) {
    let (perms, lands) = lists_of(g, m);
    let o = g.perm(m).owner;
    for q in &mut g.players {
        if !perms || q.id != o {
            q.perms.retain(|&x| x != m);
        }
        if !lands || q.id != o {
            q.lands.retain(|&x| x != m);
        }
    }
    if perms && !g.player(o).perms.contains(&m) {
        g.player_mut(o).perms.push(m);
    }
    g.land_creatures |= lands && g.perm(m).cd.is_some_and(|c| g.db.get(c).creature);
    if lands && !g.player(o).lands.contains(&m) {
        g.player_mut(o).lands.push(m);
    }
    g.bf_ver += 1;
}

/// A phased-out permanent phases in during the untap step of the player who controlled it when it phased out (CR 502.1).
/// Call this when m changes controller while phased out and nothing has recorded that player yet: `old` is the
/// controller it leaves. An earlier record (a Silumgar link, an earlier change of hands) is kept.
pub fn note_phase_holder(g: &mut Game, m: PermId, old: PlayerId) {
    crate::impls::kr_weaponry::control_changed(g, m); // Thran Weaponry: its echo is due again for the new controller
    if g.perm(m).phased && g.perm(m).data.get(DataKey::PhaseInWith).is_none() {
        g.perm_mut(m).data.set(DataKey::PhaseInWith, Val::Player(old));
    }
}

/// `gain_control`: `new` gains control of m with a new effect, the latest on it (613.7). Returns false if m is not on
/// the battlefield. A creature borrowed until end of turn is untapped and may attack. Attachments it carries stay; an
/// Aura or Equipment that itself changes hands is unattached.
pub fn gain_control(g: &mut Game, new: PlayerId, m: PermId, dur: Duration) -> bool {
    if !g.perm(m).on_bf {
        return false;
    }
    let old = g.perm(m).owner;
    let prev = g.control_links.iter().find(|l| l.stolen == m).map_or(old, |l| l.prev);
    let (anchor, until) = match dur {
        Duration::EndOfTurn => (m, Until::EndOfTurn),
        Duration::Permanent => (m, Until::Forever),
        Duration::WhileControls(a) => (a, Until::WhileControls),
        Duration::Attached(a) => (a, Until::Attached),
        Duration::Monarch(q) => (m, Until::Monarch(q)),
    };
    g.control_links.push(ControlLink { stolen: m, anchor, holder: new, prev, until });
    // (an Aura that makes its host a land stays on it when it changes hands)
    let stays = g.land_auras.iter().any(|e| e.0 == m);
    end_links(g);
    if dur == Duration::EndOfTurn && g.perm(m).on_bf {
        let x = g.perm_mut(m);
        x.tapped = false;
        x.sick = false;
    }
    if g.perm(m).owner != old {
        if !stays {
            g.perm_mut(m).attached = None;
        }
        crate::glog!(
            g,
            "    {} gains control of {} ({}){}",
            g.player(g.perm(m).owner).name,
            g.perm(m).name,
            g.player(old).name,
            if dur == Duration::EndOfTurn { " until end of turn" } else { "" }
        );
    }
    true
}

/// is this effect still in force? (An Aura's holder follows the Aura's controller.)
fn in_force(g: &Game, l: &mut ControlLink) -> bool {
    let a = g.perm(l.anchor);
    let lasts = match l.until {
        Until::EndOfTurn | Until::Forever => true,
        Until::WhileControls => {
            a.on_bf
                && !a.phased
                // (an Aura made a land is an Aura no longer: what it did ends)
                && !a.land_was.as_ref().is_some_and(|w| w.perm.cd.is_some_and(|c| g.db.get(c).has_subtype("aura")))
                && a.owner == l.holder
        }
        Until::Attached => {
            let on = a.on_bf && a.land_was.is_none() && a.attached == Some(l.stolen);
            if on {
                l.holder = a.owner;
            }
            on
        }
        Until::Monarch(q) => g.monarch == Some(q) && g.player(q).alive,
    };
    lasts && g.player(l.holder).alive // (800.4a: what gave a player who left control of something ends)
}

/// Give permanent m to the holder of its last effect in force, or back to `prev` (its owner if that player has left).
/// True if it changed hands. A permanent whose owner has left the game leaves with them.
fn settle(g: &mut Game, m: PermId, prev: PlayerId) -> bool {
    if !g.perm(m).on_bf {
        return false;
    }
    let (owner, orig) = (g.perm(m).owner, g.perm(m).orig);
    if !g.player(orig).alive {
        let q = owner;
        g.player_mut(q).perms.retain(|&x| x != m);
        g.player_mut(q).lands.retain(|&x| x != m);
        g.player_mut(q).borrowed.retain(|&x| x != m);
        g.control_links.retain(|l| l.stolen != m);
        g.perm_mut(m).on_bf = false;
        g.perm_mut(m).data.remove(DataKey::PhaseInWith);
        g.bf_ver += 1;
        return false;
    }
    let back = if g.player(prev).alive { prev } else { orig };
    let (mut to, mut lasting, mut eot) = (back, back, false);
    for l in g.control_links.iter().filter(|l| l.stolen == m) {
        to = l.holder;
        if l.until == Until::EndOfTurn {
            eot = true;
        } else {
            lasting = l.holder;
        }
    }
    let changed = to != owner;
    if changed {
        note_phase_holder(g, m, owner);
        let x = g.perm_mut(m);
        x.owner = to;
        x.sick = true; // it has not been under its new controller's control since that player's turn began
        g.unmark(m, DataKey::Kyodai); // Kyodai's "for as long as you control" grants end when he changes hands
        relist(g, m);
    }
    // `borrowed`: what its controller has only until the end of the turn
    let borrowed = eot && to != lasting && to != orig;
    for q in &mut g.players {
        if !borrowed || q.id != to {
            q.borrowed.retain(|&x| x != m);
        }
    }
    if borrowed && !g.player(to).borrowed.contains(&m) {
        g.player_mut(to).borrowed.push(m);
    }
    changed
}

/// Drop the effects `ends` names and those no longer in force, and settle every permanent that had one. Again while a
/// change of hands ends another effect ("for as long as you control" its source). Returns what changed hands.
fn update_control(g: &mut Game, ends: impl Fn(&ControlLink) -> bool) -> Vec<PermId> {
    let mut moved = vec![];
    for _ in 0..16 {
        let mut touched: Vec<(PermId, PlayerId)> = vec![];
        let mut keep = Vec::with_capacity(g.control_links.len());
        for mut l in std::mem::take(&mut g.control_links) {
            if !touched.iter().any(|t| t.0 == l.stolen) {
                touched.push((l.stolen, l.prev));
            }
            if g.perm(l.stolen).on_bf && !ends(&l) && in_force(g, &mut l) {
                keep.push(l);
            }
        }
        g.control_links = keep;
        let mut changed = false;
        for (m, prev) in touched {
            if settle(g, m, prev) {
                changed = true;
                moved.push(m);
            }
        }
        if !changed {
            break;
        }
    }
    moved
}

/// End the control effects whose duration is over, at once (the source left, phased out or changed hands, the Aura
/// came off, the crown moved, a player left).
pub fn end_links(g: &mut Game) {
    update_control(g, |_| false);
}

/// The effects of Aura `a` end: it is an Aura no longer (made a land), or is leaving.
pub fn end_aura_effects(g: &mut Game, a: PermId) {
    if !g.control_links.is_empty() {
        update_control(g, |l| l.anchor == a && l.until == Until::Attached);
    }
}

fn end_turn_effects(g: &mut Game, by: Option<PlayerId>) {
    if g.control_links.is_empty() {
        return;
    }
    for m in update_control(g, |l| l.until == Until::EndOfTurn && by.is_none_or(|p| l.holder == p)) {
        if g.unmark(m, DataKey::TapOnReturn).is_some_and(|v| v.truthy()) {
            g.perm_mut(m).tapped = true; // Ray of Command
        }
    }
}

/// the end step: every "until end of turn" control effect ends, whoever's it is
pub fn end_turn_control(g: &mut Game) {
    end_turn_effects(g, None);
}

/// the "until end of turn" control effects of p's end
pub fn return_borrowed(g: &mut Game, p: PlayerId) {
    end_turn_effects(g, Some(p));
}

/// `goad`: goader goads m. `GoadFor::NextTurn` lapses when the goader's turn count moves on; `Forever` never does
/// (while the goader is alive, as for any goad).
pub fn goad(g: &mut Game, goader: PlayerId, m: PermId, dur: GoadFor) {
    let stamp = match dur {
        GoadFor::NextTurn => g.player(goader).turns as i64,
        GoadFor::Forever => -1,
    };
    g.perm_mut(m).data.set(DataKey::Goaded, Val::List(vec![Val::Player(goader), Val::Int(stamp)]));
}

/// A targeted steal: `new` gains control of the opponent's permanent m with a spell or ability that targets it, so a ward
/// on m is paid first (`ward::pay_ward`; unpaid, the effect is countered). False if nothing changed hands.
pub fn steal(g: &mut Game, new: PlayerId, m: PermId, dur: Duration) -> crate::flow::Res<bool> {
    if !crate::engine::ward::pay_ward(g, new, m)? {
        return Ok(false);
    }
    Ok(gain_control(g, new, m, dur))
}
