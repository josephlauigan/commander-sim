//! A permanent that stops being one record and goes on as another (an animated land's creature stand-in and its land,
//! `impls::lands`) is the same object in the rules, so everything that names the old record must name the new one. This
//! is the one place that knows where a `PermId` is kept.
//!
//! What moves: the control effects and `borrowed`; the ring-bearer, per-permanent activation counts, Sagas, Insight,
//! the turn's attackers; the engine's side lists (Auras, flutes, imprints, Karn animations, damage marks, Garland,
//! jailed cards, "entered this turn", batch lists, the transient "what is leaving / being cast" slots); "exiled until it
//! leaves" links; the marks on other permanents that point at it (soulbond, Kyodai, Thran Weaponry, Roil Elemental,
//! Tombstone Stairwell ...); and the triggers that are waiting or on the stack (their source and the object they are
//! about). Attachments (Auras and Equipment) move only when asked: they stay on a parked land while it is animated.
//!
//! What does not move: the chosen targets of a spell or ability on the stack and of a waiting trigger. An object that
//! stopped being a creature is an illegal target of "target creature", and the engine does not test a target's type again
//! as it resolves, so the old id (off the battlefield by then) is what makes it fizzle. Combat lists are the caller's
//! business: a permanent that stops or starts being a creature is removed from combat (506.4).

use crate::hooks::{Call, Sacrificed, TrigAct, Trigger};
use crate::ids::PermId;
use crate::state::{Ctx, Game, Val};

fn one(x: &mut PermId, from: PermId, to: PermId) {
    if *x == from {
        *x = to;
    }
}

fn opt(x: &mut Option<PermId>, from: PermId, to: PermId) {
    if *x == Some(from) {
        *x = Some(to);
    }
}

fn many(v: &mut [PermId], from: PermId, to: PermId) {
    for x in v {
        one(x, from, to);
    }
}

fn val(v: &mut Val, from: PermId, to: PermId) {
    match v {
        Val::Perm(x) => one(x, from, to),
        Val::List(l) => {
            for x in l {
                val(x, from, to);
            }
        }
        _ => {}
    }
}

fn ctx(c: &mut Ctx, from: PermId, to: PermId) {
    opt(&mut c.source, from, to);
    opt(&mut c.host, from, to);
    opt(&mut c.rivaz_permission, from, to);
    opt(&mut c.gy_once, from, to);
    many(&mut c.perms, from, to);
    if let Some(t) = c.trigger.as_deref_mut() {
        trigger(t, from, to);
    }
}

fn trigger(t: &mut Trigger, from: PermId, to: PermId) {
    opt(&mut t.src, from, to);
    match &mut t.act {
        TrigAct::RivazExile { m } | TrigAct::WarpExile { m, .. } | TrigAct::EtbOnce { m, .. } => one(m, from, to),
        TrigAct::Scourge { y, m } => {
            one(y, from, to);
            one(m, from, to);
        }
        TrigAct::Dsl { src, ctx, .. } => {
            one(src, from, to);
            opt(&mut ctx.event_perm, from, to);
        }
        TrigAct::Hook { call, .. } => match call {
            Call::Etb { m, .. } | Call::Leaves { m } | Call::Dies { m, .. } => one(m, from, to),
            Call::CombatDamage { a, .. } => one(a, from, to),
            Call::Tokens { toks: v, .. } | Call::Attack { atk: v, .. } => many(v, from, to),
            Call::Sacrifice { what: Sacrificed::Perm(m), .. } => one(m, from, to),
            _ => {}
        },
        TrigAct::Madness { .. } | TrigAct::GyShuffle { .. } => {}
    }
}

/// every reference to `from` names `to`; with `attached`, what is attached to `from` is attached to `to` as well
pub fn move_refs(g: &mut Game, from: PermId, to: PermId, attached: bool) {
    for p in &mut g.players {
        many(&mut p.borrowed, from, to);
        opt(&mut p.ring_bearer, from, to);
        many(&mut p.attackers, from, to);
        for s in &mut p.sagas {
            one(&mut s.0, from, to);
        }
        if let Some(i) = p.insight.as_mut() {
            one(&mut i.1, from, to);
        }
        if p.act_uses.keys().any(|k| k.0 == from) {
            p.act_uses = p.act_uses.drain(..).map(|((m, i), v)| ((if m == from { to } else { m }, i), v)).collect();
        }
        for i in 0..p.exile.len() {
            opt(&mut p.exile.obj_mut(i).until, from, to);
        }
    }
    for k in &mut g.control_links {
        one(&mut k.stolen, from, to);
        one(&mut k.anchor, from, to);
    }
    for x in &mut g.garland_list {
        one(&mut x.1, from, to);
    }
    many(&mut g.auras, from, to);
    for x in &mut g.flutes {
        one(&mut x.0, from, to);
    }
    for x in &mut g.imprint {
        one(&mut x.0, from, to);
    }
    if let Some(x) = g.gy_now.as_mut() {
        opt(&mut x.2, from, to);
    }
    many(&mut g.keep_untapped, from, to);
    opt(&mut g.sac_reserved, from, to);
    opt(&mut g.rem_src, from, to);
    many(&mut g.thief_chain, from, to);
    if let Some(x) = g.cur_cast.as_mut() {
        ctx(&mut x.1, from, to);
    }
    opt(&mut g.line_copy, from, to);
    opt(&mut g.attach_to, from, to);
    opt(&mut g.dying, from, to);
    opt(&mut g.exiling, from, to);
    opt(&mut g.leaving, from, to);
    many(&mut g.left_copiers, from, to);
    for x in g.entered.iter_mut().chain(g.lands_in.iter_mut()) {
        one(&mut x.1, from, to);
    }
    opt(&mut g.t12_valg, from, to);
    for x in g.batch_dead_listeners.iter_mut().chain(g.batch_entered.iter_mut()) {
        one(&mut x.1, from, to);
    }
    for s in &mut g.stack {
        ctx(&mut s.ctx, from, to);
    }
    for t in &mut g.trig_queue {
        trigger(t, from, to);
    }
    if let Some(x) = g.trig_ctl.as_mut() {
        one(&mut x.0, from, to);
    }
    if let Some(x) = g.confluence.as_mut() {
        many(&mut x.1, from, to);
    }
    for x in &mut g.dmg_marks {
        one(&mut x.0, from, to);
    }
    for x in &mut g.land_auras {
        one(&mut x.0, from, to);
        one(&mut x.1, from, to);
    }
    for x in &mut g.karn_anim {
        one(&mut x.1, from, to);
    }
    opt(&mut g.resto_target, from, to);
    for x in &mut g.jailed {
        val(&mut x.1, from, to);
    }
    for i in 0..g.perms.len() {
        let x = &mut g.perms[i];
        if attached {
            opt(&mut x.attached, from, to);
        }
        for v in x.data.values_mut() {
            val(v, from, to);
        }
        if let Some(was) = x.land_was.as_deref_mut() {
            if attached {
                opt(&mut was.perm.attached, from, to);
            }
            for v in was.perm.data.values_mut() {
                val(v, from, to);
            }
        }
    }
    g.bf_ver += 1;
}
