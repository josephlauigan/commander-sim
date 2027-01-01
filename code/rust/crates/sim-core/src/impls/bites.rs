//! Bite and fight spells and the green creatures that go with them, keyed by card name so every deck that plays one
//! of these cards gets it (the Titania deck above all). There is no deck-specific AI here. The mechanics, once each:
//! - **bite** (`pick`, `deal`, `bite_resolve`): "target creature you control deals damage equal to its power to target
//!   creature or planeswalker you don't control". The biting creature is `Ctx::host`, the victim `Ctx::target`.
//!   Deathtouch makes any bite lethal. Bite Down, Hard-Hitting Question, Compel Brutality, Diplomatic Relations and
//!   Knockout Maneuver are bites; Chelonian Tackle is a fight (the victim hits back).
//!   The engine tracks no marked damage, so a bite that does not kill does nothing.
//! - **crime** (`crime`): targeting an opponent, their permanents or their graveyard cards (Hardbristle Bandit).
//! - **infusion** (`gained_life`): "if you gained life this turn" (`Player::gained_turn`).
//!
//! The bites hide themselves from the generic priorities (`zero_prio`) and are played by their `hand_options`: bite and
//! fight with the best deathtouch creature when one is out (any bite kills), otherwise the biggest creature, at the
//! biggest threat. The other cards: Track Down, Lashwhip Predator, Bugenhagen, Tenured Concocter. Paladin of Predation
//! has no code here: its toxic 6 is compiled, its evasion is `rules::evasion_blocked`.
//! Tests: tests/cards_bites.rs.

use super::partials::eot_kw;
use crate::cards::CardDb;
use crate::engine::cast::{castable, is_casts};
use crate::engine::mana::{can_pay_price, cost_of};
use crate::engine::removal::legal_targets;
use crate::engine::repl;
use crate::engine::stack::{may_window, trigger_window};
use crate::engine::values::{epow, etgh, once_per_turn, pval};
use crate::engine::zones::{draw, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};

// ------------------------------------------------------------------ helpers
fn name_of(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn human(g: &Game, p: PlayerId) -> bool {
    crate::human::is_human(g, p)
}

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn live_creature(g: &Game, m: PermId) -> bool {
    live(g, m) && g.is_creature(m)
}

fn deathtouch(g: &Game, m: PermId) -> bool {
    crate::engine::combat::deathtouch(g, m)
}

fn is_walker(g: &Game, m: PermId) -> bool {
    g.perm(m).loyalty.is_some()
}

/// infusion: p gained life this turn
pub fn gained_life(g: &Game, p: PlayerId) -> bool {
    g.player(p).gained_turn.is_some_and(|x| x.0 == g.turn_stamp() && x.1 > 0)
}

fn affordable(g: &Game, p: PlayerId, c: CardId) -> bool {
    let (cg, cp) = cost_of(g, p, c).parts();
    can_pay_price(g, p, c, cg, &cp, false) && castable(g, p, c, "hand")
}

fn zero_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

/// a pump until end of turn
fn pump(g: &mut Game, m: PermId, dp: i32, dt: i32) {
    let x = g.perm_mut(m);
    x.eot_pt.0 += dp;
    x.eot_pt.1 += dt;
}

fn plus_counter(g: &mut Game, m: PermId, n: i32) {
    repl::put_plus(g, m, n);
}

// ------------------------------------------------------------------ crime (Hardbristle Bandit)
/// p committed a crime: each Hardbristle Bandit of p's untaps (once each turn)
pub fn crime(g: &mut Game, p: PlayerId) -> Res {
    for m in g.player(p).perms.clone() {
        if live(g, m) && g.perm(m).cd.is_some_and(|c| name_of(g, c) == "Hardbristle Bandit") {
            bandit_untap(g, m)?;
        }
    }
    crate::impls::t45_urza_yawgmoth::miner_crime(g, p)?; // --- Tiers 4/5 (urza-yawgmoth): Forsaken Miner
    Ok(())
}

fn bandit_untap(g: &mut Game, m: PermId) -> Res {
    let p = owner(g, m);
    if once_per_turn(g, p, intern(&format!("crime_{}", m.0)))
        && trigger_window(g, p, Some(m), "a crime: untap Hardbristle Bandit", Some(2.0))?
        && live(g, m)
    {
        g.perm_mut(m).tapped = false;
    }
    Ok(())
}

/// does the spell being cast target an opponent, an opponent's permanent or a card in their graveyard?
fn spell_is_crime(g: &Game, p: PlayerId, ctx: &Ctx) -> bool {
    ctx.target.is_some_and(|t| owner(g, t) != p) || ctx.face.is_some_and(|q| q != p)
}

/// Hardbristle Bandit: whenever you commit a crime (a spell that targets an opponent or their things), untap it
fn bandit_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster != owner(g, src) || !live(g, src) {
        return Ok(());
    }
    let Some((cc, ctx, _)) = g.cur_cast.clone() else { return Ok(()) };
    if cc == c && spell_is_crime(g, caster, &ctx) {
        bandit_untap(g, src)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ bite and fight
type Pick2 = crate::impls::slotted::Pick;

#[derive(Clone, Copy)]
struct Pick {
    src: PermId,
    tgt: PermId,
    v: f64,
}

/// the damage `src` deals as the spell resolves (`bonus`: power the spell gives it first)
fn bite_power(g: &Game, src: PermId, bonus: i32, walker_src: bool) -> i32 {
    if walker_src { g.perm(src).loyalty.unwrap_or(0) } else { (epow(g, src) + bonus).max(0) }
}

fn kills(g: &Game, src: PermId, amount: i32, t: PermId, walker_src: bool) -> bool {
    if amount <= 0 {
        return false;
    }
    if is_walker(g, t) {
        return amount >= g.perm(t).loyalty.unwrap_or(0);
    }
    (deathtouch(g, src) && !walker_src) || amount >= etgh(g, t)
}

/// the best (creature, victim) for the bite spell c: the victim is the biggest threat that some creature kills; the
/// biter is a deathtouch creature if there is one, else the most powerful one. `bonus`: power the spell gives the biter
/// first; `fight`: the victim hits back (a victim with deathtouch is left alone); `walkers`: planeswalkers are legal
/// victims; `walker_src`: a planeswalker of mine may be the source (Compel Brutality's second mode).
fn pick(g: &Game, p: PlayerId, c: CardId, bonus: i32, fight: bool, walkers: bool, walker_src: bool) -> Option<Pick> {
    let tgts = legal_targets(g, p, "destroy", if walkers { "cp" } else { "c" }, false, Some(c));
    let srcs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            if walker_src { live(g, m) && is_walker(g, m) } else { live_creature(g, m) && !untargetable_by_me(g, m) }
        })
        .collect();
    let mut best: Option<Pick> = None;
    for &t in &tgts {
        if fight && deathtouch(g, t) && epow(g, t) > 0 {
            continue;
        }
        let ok: Vec<PermId> =
            srcs.iter().copied().filter(|&s| kills(g, s, bite_power(g, s, bonus, walker_src), t, walker_src)).collect();
        let s = ok.iter().copied().find(|&s| deathtouch(g, s)).or_else(|| {
            max_by(&ok, |s| (bite_power(g, s, bonus, walker_src), pval(g, s)).0 as f64 * 100.0 - pval(g, s))
        });
        let Some(s) = s else { continue };
        let v = pval(g, t);
        if best.is_none_or(|b| v > b.v) {
            best = Some(Pick { src: s, tgt: t, v });
        }
    }
    best
}

/// hexproof or shroud on my own creature does not stop me targeting it; this is only a hook for a future rule
fn untargetable_by_me(_g: &Game, _m: PermId) -> bool {
    false
}

/// `src` deals `amount` damage to t (a creature or planeswalker)
fn deal(g: &mut Game, p: PlayerId, src: PermId, t: PermId, amount: i32, spell: Option<CardId>) -> Res {
    if !live(g, t) || amount <= 0 {
        return Ok(());
    }
    if is_walker(g, t) {
        let ll = crate::engine::life::has_lifelink(g, src);
        let dealt = crate::engine::damage::planeswalker(g, p, Some(src), t, amount, spell)?;
        if dealt > 0 {
            let l = g.perm(t).loyalty.unwrap_or(0);
            crate::glog!(g, "    {} deals {} to {} (loyalty {})", g.perm(src).name, dealt, g.perm(t).name, l);
        }
        return crate::engine::life::lifelink(g, src, ll, dealt);
    }
    g.mark_damaged(t);
    let ll = crate::engine::life::has_lifelink(g, src);
    let dealt = crate::engine::life::aimed_damage(g, p, Some(src), t, amount, spell)?;
    crate::engine::life::lifelink(g, src, ll, dealt)
}

/// The AI's targets as it casts a bite or a fight: the biter and the victim (`impls::slotted`). A caller that aimed
/// it (`bite_plan`) named both; else the best pair, and the most powerful biter with no victim worth it
pub(crate) fn picks(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (Vec<usize>, Vec<Pick2>) {
    let (mut src, mut tgt, mut walker_src) = (ctx.host, ctx.target, ctx.mode == Some("walker"));
    if src.is_none() {
        let (bonus, fight, walkers) = bite_kind(g, p, c).unwrap_or((0, false, false));
        let mut found = pick(g, p, c, bonus, fight, walkers, false);
        if found.is_none() && name_of(g, c) == "Compel Brutality" {
            found = pick(g, p, c, 0, false, true, true);
            walker_src = found.is_some();
        }
        match found {
            Some(b) => (src, tgt) = (Some(b.src), Some(b.tgt)),
            None => {
                let mine = g.player(p).perms.iter().copied().filter(|&m| live_creature(g, m)).collect::<Vec<_>>();
                src = max_by(&mine, |m| epow(g, m) as f64);
            }
        }
    }
    let modes = if name_of(g, c) == "Compel Brutality" { vec![usize::from(walker_src)] } else { vec![] };
    (modes, vec![(src, None), (tgt, None)])
}

/// Bite Down, Hard-Hitting Question, Compel Brutality, Diplomatic Relations, Burrog Barrage, Knockout Maneuver and
/// Chelonian Tackle as they resolve: the spell's own effect on the biter, then the damage. The two targets are those of
/// the cast (`impls::slotted`): with no legal biter nothing happens, with no legal victim only the biter's part
fn bite_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let name = name_of(g, c).to_string();
    let walker_src = ctx.modes.as_deref() == Some(&[1]);
    let fight = name == "Chelonian Tackle";
    let slot = |i: usize| ctx.slots.get(i).and_then(|x| x.0);
    let (src, tgt) = (slot(0), slot(1));
    let Some(s) = src.filter(|&s| live(g, s) && owner(g, s) == p) else { return Ok("gy") };
    // one damage event, the spell's: ward is settled once, before anything happens (a countered spell pumps nothing
    // and neither creature deals damage)
    crate::engine::removal::at_once(g, |g| {
        if let Some(t) = tgt.filter(|&t| live(g, t) && owner(g, t) != p)
            && !crate::engine::damage::ward(g, p, t)?
        {
            return Ok(());
        }
        // the spell's effect on the creature
        match name.as_str() {
            "Diplomatic Relations" => {
                pump(g, s, 1, 0);
                eot_kw(g, s, "vigilance");
            }
            "Burrog Barrage" if is_casts(g, p) >= 2 => pump(g, s, 1, 0),
            "Knockout Maneuver" => plus_counter(g, s, 1),
            "Chelonian Tackle" => pump(g, s, 0, 10),
            _ => {}
        }
        let Some(t) = tgt.filter(|&t| live(g, t)) else { return Ok(()) };
        let amount = bite_power(g, s, 0, walker_src);
        if !fight {
            return deal(g, p, s, t, amount, Some(c));
        }
        // both deal their damage at once (CR 701.14): their power and keywords are read before either has died
        let back = epow(g, t).max(0);
        let q = owner(g, t);
        let ll = crate::engine::life::has_lifelink(g, t);
        let dealt = crate::engine::life::damage_creatures(g, q, Some(t), &[(s, back)])?;
        deal(g, p, s, t, amount, Some(c))?;
        crate::engine::life::lifelink(g, t, ll, dealt)
    })?;
    Ok("gy")
}

fn bite_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some((bonus, fight, walkers)) = bite_kind(g, p, c) else { return Ok(false) };
    let name = name_of(g, c).to_string();
    let (b, mode) = match pick(g, p, c, bonus, fight, walkers, false) {
        Some(b) => (b, None),
        None if name == "Compel Brutality" => match pick(g, p, c, 0, false, true, true) {
            Some(b) => (b, Some(intern("walker"))),
            None => return Ok(false),
        },
        None => return Ok(false),
    };
    crate::ai::brain::do_cast_with(
        g,
        p,
        c,
        None,
        Ctx { target: Some(b.tgt), host: Some(b.src), mode, ..Ctx::default() },
    )
}

/// (power the spell gives the biter, is it a fight, may it hit planeswalkers) for a bite card
fn bite_kind(g: &Game, p: PlayerId, c: CardId) -> Option<(i32, bool, bool)> {
    Some(match name_of(g, c) {
        "Bite Down" | "Hard-Hitting Question" | "Compel Brutality" => (0, false, true),
        "Diplomatic Relations" => (1, false, false),
        "Burrog Barrage" => (i32::from(is_casts(g, p) >= 1), false, false),
        "Knockout Maneuver" => (1, false, false),
        "Chelonian Tackle" => (0, true, false),
        _ => return None,
    })
}

/// the main-phase play of a bite card: at the biggest threat one of my creatures can kill
fn bite_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if human(g, p) || post.is_none() || g.active != Some(p) || !affordable(g, p, c) {
        return Ok(vec![]);
    }
    let Some((bonus, fight, walkers)) = bite_kind(g, p, c) else { return Ok(vec![]) };
    let mut found = pick(g, p, c, bonus, fight, walkers, false);
    if found.is_none() && name_of(g, c) == "Compel Brutality" {
        found = pick(g, p, c, 0, false, true, true);
    }
    let Some(b) = found else { return Ok(vec![]) };
    if b.v < 1.2 {
        return Ok(vec![]); // a spell is not spent on a trivial creature
    }
    let d = g.db.get(c);
    let mut u = b.v - 3.5;
    if d.instant && post == Some(false) {
        u -= 0.3; // an instant: slightly better held, but a bite before combat clears a blocker
    }
    if d.name.as_ref() == "Knockout Maneuver" {
        u += 0.4; // the counter stays
    }
    Ok(vec![Opt {
        utility: u,
        label: format!("{} -> {}", d.name, g.perm(b.tgt).name),
        act: Some(Action::Plan { f: bite_plan, arg: c.0 as i64 }),
    }])
}

// ------------------------------------------------------------------ Track Down
/// Track Down: scry 3, then reveal the top card; a creature or land card is drawn
fn track_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    crate::cardcode::scry(g, p, 3, false)?;
    if let Some(&top) = g.player(p).library.last() {
        let d = g.db.get(top);
        if d.creature || d.land {
            draw(g, p, 1, false)?;
        }
    }
    Ok("gy")
}

fn track_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if crate::ai::guards::may_draw_keeping(g, p, 1, 8) { 32 } else { 0 }
}

// ------------------------------------------------------------------ cost reductions
/// Lashwhip Predator costs {2} less if your opponents control three or more creatures
fn lashwhip_cost(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let n: usize = g.opps(p).map(|q| g.player(q).perms.iter().filter(|&&m| live_creature(g, m)).count()).sum();
    if n >= 3 { -2 } else { 0 }
}

// ------------------------------------------------------------------ Bugenhagen

/// Bugenhagen, Wise Elder: at the beginning of your upkeep, if you control a creature with power 7 or greater, draw
fn bugenhagen_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let big = g.player(p).perms.iter().any(|&m| live_creature(g, m) && epow(g, m) >= 7);
    if big && trigger_window(g, p, Some(src), "draw a card (a creature with power 7 or greater)", Some(4.0))? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

fn selfpt_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.selfpt = true; // the engine reads this creature's size from its own rule from here on
    }
    Ok(())
}

// ------------------------------------------------------------------ Tenured Concocter
fn concocter_pt(g: &Game, p: PlayerId, _m: PermId) -> (i32, i32) {
    if gained_life(g, p) { (2, 0) } else { (0, 0) }
}

/// m becomes the target of a spell or ability a player other than its controller controls (`engine::removal::apply_removal`)
pub fn becomes_target(g: &mut Game, m: PermId, _by: PlayerId) -> Res {
    if g.perm(m).cd.is_none_or(|c| name_of(g, c) != "Tenured Concocter") || !live(g, m) {
        return Ok(());
    }
    let o = owner(g, m);
    if !g.player(o).library.is_empty()
        && crate::ai::guards::may_draw_keeping(g, o, 1, 3)
        && may_window(g, o, Some(m), "you may draw a card", Some(3.0))?
    {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    // the bites and the fight: cast by their own options
    for name in [
        "Bite Down",
        "Hard-Hitting Question",
        "Compel Brutality",
        "Diplomatic Relations",
        "Knockout Maneuver",
        "Chelonian Tackle",
        "Burrog Barrage",
    ] {
        let c = r.card(db, name)?;
        c.resolve = Some(bite_resolve);
        c.hand_options = Some(bite_options);
        c.prio = Some(zero_prio);
    }
    let c = r.card(db, "Track Down")?;
    c.resolve = Some(track_resolve);
    c.prio = Some(track_prio);
    r.card(db, "Lashwhip Predator")?.self_cost = Some(lashwhip_cost);
    r.card(db, "Hardbristle Bandit")?.cast = Some(bandit_cast);
    r.card(db, "Bugenhagen, Wise Elder")?.upkeep = Some(bugenhagen_upkeep);
    let c = r.card(db, "Tenured Concocter")?;
    c.self_pt = Some(concocter_pt);
    c.etb = Some(selfpt_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // a state registration (its size rule)
    Ok(())
}
