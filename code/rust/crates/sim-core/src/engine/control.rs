//! Control change and goad as engine verbs (t6-e-control).
//!
//! `gain_control` moves a permanent between players' `perms` lists with a duration; `goad` marks a creature with the
//! goading player and a duration. Card code calls these (Dack's donation, Loki's Scepter, Volatile Stormdrake's
//! exchange, Sudden Substitution, Zealous Conscripts-style steals via `marchesa::steal`) instead of moving
//! permanents itself. The reading side of goad (`goaded_by`, `goad_attackers`) stays in `impls::t0_zurgo`.

use crate::flow::Res;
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
}

/// how long a goad lasts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoadFor {
    /// until the goading player's next turn (the printed duration of most goad cards)
    NextTurn,
    /// for the rest of the game (Dack Fayden's creatures)
    Forever,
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

/// `gain_control`: `new` gains control of m. Returns false if m is not on the battlefield. Control that was borrowed
/// until end of turn is forgotten when a permanent change follows (the later effect wins); a creature already under
/// `new`'s control only gets the longer duration. Attachments the creature carries stay attached, and so does an Aura
/// that changes hands (control of an Aura doesn't move it, CR 303.4e); an Equipment that changes hands is unattached.
pub fn gain_control(g: &mut Game, new: PlayerId, m: PermId, dur: Duration) -> bool {
    if !g.perm(m).on_bf {
        return false;
    }
    let old = g.perm(m).owner;
    if old != new {
        note_phase_holder(g, m, old);
        let perm = g.player(old).perms.contains(&m);
        g.player_mut(old).perms.retain(|&x| x != m);
        let land = g.player(old).lands.contains(&m); // (a creature token land: Astral Dragon's copy)
        g.player_mut(old).lands.retain(|&x| x != m);
        g.player_mut(old).borrowed.retain(|&x| x != m);
        let aura = g.perm(m).cd.is_some_and(|c| g.db.get(c).has_subtype("aura"));
        let x = g.perm_mut(m);
        x.owner = new;
        if !aura {
            x.attached = None;
        }
        x.data.remove(DataKey::Kyodai); // Kyodai's "for as long as you control" grants end when he changes hands
        x.data.remove(DataKey::Soulbond); // a new controller unpairs it, for good (CR 702.95e)
        // a land that is no creature token is listed in `lands` alone
        if perm || !land {
            g.player_mut(new).perms.push(m);
        }
        if land {
            g.player_mut(new).lands.push(m);
        }
        g.bf_ver += 1;
    }
    match dur {
        Duration::EndOfTurn => {
            let x = g.perm_mut(m);
            x.tapped = false;
            x.sick = false;
            if !g.player(new).borrowed.contains(&m) && g.perm(m).orig != new {
                g.player_mut(new).borrowed.push(m);
            }
        }
        Duration::Permanent | Duration::WhileControls(_) => {
            g.player_mut(new).borrowed.retain(|&x| x != m);
            if old != new {
                g.perm_mut(m).sick = true;
            }
        }
    }
    if let Duration::WhileControls(anchor) = dur {
        g.control_links.push(ControlLink { stolen: m, anchor, holder: new, prev: old });
    }
    if old != new {
        crate::glog!(
            g,
            "    {} gains control of {} ({}){}",
            g.player(new).name,
            g.perm(m).name,
            g.player(old).name,
            if dur == Duration::EndOfTurn { " until end of turn" } else { "" }
        );
    }
    if !g.control_links.is_empty() {
        end_links(g);
    }
    true
}

/// End linked control effects immediately when the anchor leaves, phases out, or changes controller.
pub fn end_links(g: &mut Game) {
    let mut ended = vec![];
    for link in std::mem::take(&mut g.control_links) {
        let x = g.perm(link.stolen);
        if !x.on_bf || x.owner != link.holder {
            continue;
        }
        if !g.player(x.orig).alive {
            let q = x.owner;
            g.player_mut(q).perms.retain(|&m| m != link.stolen);
            g.player_mut(q).lands.retain(|&m| m != link.stolen);
            g.perm_mut(link.stolen).on_bf = false;
            g.perm_mut(link.stolen).data.remove(DataKey::PhaseInWith);
            g.bf_ver += 1;
        } else if !g.perm(link.anchor).on_bf
            || g.perm(link.anchor).phased
            || g.perm(link.anchor).owner != link.holder
            || !g.player(link.holder).alive
        {
            ended.push(link);
        } else {
            g.control_links.push(link);
        }
    }
    for link in ended {
        if g.perm(link.stolen).owner != link.holder {
            continue;
        }
        if let Some(live) = g.control_links.iter_mut().find(|x| x.stolen == link.stolen && x.holder == link.holder) {
            // The later effect still holds it. Remember where to return it when that effect ends too.
            if live.prev == link.holder {
                live.prev = link.prev;
            }
            continue;
        }
        let orig = g.perm(link.stolen).orig;
        let to = if g.player(link.prev).alive { link.prev } else { orig };
        note_phase_holder(g, link.stolen, link.holder);
        gain_control(g, to, link.stolen, Duration::Permanent);
    }
}

/// thief gains control of the Treasures, Food, Clues and Blood victim controls (permanents kept as counts). They stay
/// their owners': the loan is kept so they go home, or leave with their owner, when a player leaves (CR 800.4a), also
/// after a second theft.
pub fn steal_token_artifacts(g: &mut Game, thief: PlayerId, victim: PlayerId) {
    let v = g.player_mut(victim);
    let got = [v.treasures, v.clues, v.foods, v.bloods]; // the order `token_loans` keeps
    let tapped = v.tapped_treasures;
    if thief == victim || got == [0; 4] {
        return;
    }
    (v.treasures, v.tapped_treasures, v.clues, v.foods, v.bloods) = (0, 0, 0, 0, 0);
    let t = g.player_mut(thief);
    t.treasures = t.treasures.saturating_add(got[0]);
    t.tapped_treasures = t.tapped_treasures.saturating_add(tapped);
    t.clues = t.clues.saturating_add(got[1]);
    t.foods = t.foods.saturating_add(got[2]);
    t.bloods = t.bloods.saturating_add(got[3]);
    // what victim had borrowed passes on with its owner; the rest is victim's own
    let mut own = got;
    let mut passed = vec![];
    for l in g.token_loans.iter_mut().filter(|l| l.0 == victim) {
        let n: [u32; 4] = std::array::from_fn(|i| own[i].min(l.2[i]));
        for i in 0..4 {
            own[i] -= n[i];
            l.2[i] -= n[i];
        }
        if l.1 != thief && n != [0; 4] {
            passed.push((thief, l.1, n));
        }
    }
    g.token_loans.retain(|l| l.2 != [0; 4]);
    g.token_loans.extend(passed);
    if own != [0; 4] {
        g.token_loans.push((thief, victim, own));
    }
}

/// A loan of artifacts the lender had itself borrowed, and holds no more, is the first owner's: two loans in a chain
/// become one
fn pass_on_loans(g: &mut Game) {
    'again: loop {
        for i in 0..g.token_loans.len() {
            let (holder, lender, n) = g.token_loans[i];
            for j in 0..g.token_loans.len() {
                let (mid, owner, m) = g.token_loans[j];
                if mid != lender || owner == lender {
                    continue;
                }
                let x = g.player(mid);
                let held = [x.treasures, x.clues, x.foods, x.bloods];
                let k: [u32; 4] = std::array::from_fn(|t| n[t].min(m[t].saturating_sub(held[t])));
                if k == [0; 4] {
                    continue;
                }
                for (t, &n) in k.iter().enumerate() {
                    g.token_loans[i].2[t] -= n;
                    g.token_loans[j].2[t] -= n;
                }
                if holder != owner {
                    g.token_loans.push((holder, owner, k));
                }
                g.token_loans.retain(|l| l.2 != [0; 4]);
                continue 'again;
            }
        }
        return;
    }
}

/// CR 800.4a, as p leaves the game (the linked control effects have ended: `end_links`): every object p owns leaves
/// with them, whoever controls it; the other control effects that gave p control end; what p still controls after that
/// (it entered under p's control) is exiled. Spells and abilities of p's on the stack cease to exist. An Aura left on
/// nothing goes to its owner's graveyard (CR 704.5m), and one that left ends what it did.
pub fn leave_game(g: &mut Game, p: PlayerId) {
    let gone = |g: &mut Game, m: PermId| {
        g.perm_mut(m).on_bf = false;
        g.perm_mut(m).data.remove(DataKey::PhaseInWith);
        g.left_game.push(m); // its "until this leaves the battlefield" effects end (`drop_orphans`)
    };
    // p's objects that others control
    for q in 0..g.players.len() {
        let q = PlayerId(q as u8);
        if q == p {
            continue;
        }
        let owned: Vec<PermId> =
            g.player(q).perms.iter().chain(&g.player(q).lands).copied().filter(|&m| g.perm(m).orig == p).collect();
        if owned.is_empty() {
            continue;
        }
        let pl = g.player_mut(q);
        pl.perms.retain(|m| !owned.contains(m));
        pl.lands.retain(|m| !owned.contains(m));
        pl.borrowed.retain(|m| !owned.contains(m));
        for m in owned {
            gone(g, m);
        }
    }
    // what p controls: another player's objects go back or are exiled, p's own leave
    let others: Vec<PermId> =
        g.player(p).lands.iter().copied().filter(|&l| g.perm(l).orig != p && !g.player(p).perms.contains(&l)).collect();
    g.player_mut(p).lands.retain(|l| !others.contains(l));
    for m in std::mem::take(&mut g.player_mut(p).perms).into_iter().chain(others) {
        let orig = g.perm(m).orig;
        if orig == p || !g.player(orig).alive || !g.perm(m).on_bf {
            gone(g, m);
            continue;
        }
        let land = g.player(p).lands.contains(&m);
        g.player_mut(p).lands.retain(|&x| x != m);
        let under = match g.perm(m).data.get(DataKey::EnteredUnder) {
            Some(&Val::Player(q)) => Some(q),
            _ => None,
        };
        if under == Some(p) {
            // no control effect to end: it is exiled (a copy as its own card; a commander may go to the command zone)
            gone(g, m);
            crate::engine::zones::to_zone_card(g, m, crate::engine::zones::Zone::Exile);
            continue;
        }
        let to = under.filter(|&q| g.player(q).alive).unwrap_or(orig);
        let x = g.perm_mut(m);
        x.owner = to;
        x.sick = true;
        x.data.remove(DataKey::Kyodai);
        // a land that is no creature token is listed in `lands` alone
        let creature_token = land && g.perm(m).token && g.is_creature(m);
        if !land || creature_token {
            g.player_mut(to).perms.push(m);
        }
        if land {
            g.player_mut(to).lands.push(m);
        }
        crate::glog!(g, "    {} returns to {}", g.perm(m).name, g.player(to).name);
    }
    // token artifacts kept as counts: those p owns leave with p, those p held go back
    pass_on_loans(g);
    for (holder, owner, n) in std::mem::take(&mut g.token_loans) {
        if holder != p && owner != p {
            g.token_loans.push((holder, owner, n));
            continue;
        }
        let h = g.player_mut(holder);
        let take = [n[0].min(h.treasures), n[1].min(h.clues), n[2].min(h.foods), n[3].min(h.bloods)];
        h.treasures -= take[0];
        h.clues -= take[1];
        h.foods -= take[2];
        h.bloods -= take[3];
        h.tapped_treasures = h.tapped_treasures.min(h.treasures);
        if holder == p && g.player(owner).alive {
            let o = g.player_mut(owner);
            o.treasures += take[0];
            o.clues += take[1];
            o.foods += take[2];
            o.bloods += take[3];
        }
    }
    for it in g.stack.iter_mut() {
        if it.controller == p || it.ctx.owner == Some(p) {
            it.countered = true;
        }
    }
    g.bf_ver += 1;
}

/// What left with a player is no longer there: an Aura that left ends what it did, one left on nothing goes to its
/// owner's graveyard (CR 704.5m), Equipment on it comes off
pub fn drop_orphans(g: &mut Game) -> Res {
    // an effect that lasts "until this leaves the battlefield" ends with the permanent that left with its owner; that is
    // no trigger (a "when this leaves" ability of a player who has left does nothing, CR 800.4a)
    for m in std::mem::take(&mut g.left_game) {
        let imp = g.perm(m).cd.and_then(|c| g.registry.get(c).copied());
        if let Some(imp) = imp
            && let Some(f) = imp.leaves
            && !crate::engine::hooks::leave_hook_is_trigger(&imp, crate::hooks::Event::Leaves)
        {
            f(g, m, m)?;
        }
        crate::impls::t0_anikthea::calix_link_left(g, m)?;
    }
    for a in g.auras.clone() {
        if !g.auras.contains(&a) {
            continue;
        }
        if !g.perm(a).on_bf {
            crate::cardcode::aura_fall(g, a)?;
        } else if let Some(m) = g.perm(a).attached
            && !g.perm(m).on_bf
        {
            crate::cardcode::aura_fall(g, m)?;
        }
    }
    for q in 0..g.players.len() {
        for e in g.players[q].perms.clone() {
            if g.perm(e).attached.is_some_and(|m| !g.perm(m).on_bf) {
                g.perm_mut(e).attached = None;
            }
        }
    }
    Ok(())
}

/// the end-step return of creatures borrowed until end of turn by p (control goes back to the owner)
pub fn return_borrowed(g: &mut Game, p: PlayerId) {
    for m in std::mem::take(&mut g.player_mut(p).borrowed) {
        let orig = g.perm(m).orig;
        if g.perm(m).on_bf && g.perm(m).owner == p && g.player(orig).alive {
            note_phase_holder(g, m, p);
            let perm = g.player(p).perms.contains(&m);
            g.player_mut(p).perms.retain(|&x| x != m);
            let land = g.player(p).lands.contains(&m);
            g.player_mut(p).lands.retain(|&x| x != m);
            g.perm_mut(m).owner = orig;
            g.perm_mut(m).data.remove(DataKey::Kyodai); // Kyodai's grants end when he changes hands
            g.perm_mut(m).data.remove(DataKey::Soulbond);
            if perm || !land {
                g.player_mut(orig).perms.push(m);
            }
            if land {
                g.player_mut(orig).lands.push(m);
            }
            g.bf_ver += 1;
            if g.perm_mut(m).data.remove(DataKey::TapOnReturn).is_some_and(|v| v.truthy()) {
                g.perm_mut(m).tapped = true; // Ray of Command
            }
        }
    }
    if !g.control_links.is_empty() {
        end_links(g);
    }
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
