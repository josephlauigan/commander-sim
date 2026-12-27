//! Lands and double-faced cards of the Vivi Ornitier cEDH benchmark list (part A).
//!
//! - **Sandstone Needle**, **Saprazzan Skerry**: two depletion counters, then sacrificed.
//! - **Hydroelectric Specimen**: the enters trigger that takes a single-target instant or sorcery, for the AI and a person.
//! - **Shatterskull Smashing**: a person chooses X, up to two targets and the division (the AI's cast is in `t6_lands`,
//!   which also offers every modal card's land face).
//! - **Pinnacle Monk // Mystic Peak**: the land face (the creature face is the compiled ability).

use crate::cards::{CardDb, Colors};
use crate::engine::stack::trigger_window;
use crate::engine::values::{protected_from, pval, untargetable, untargetable_by_its_controller};
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::human::{Target, choices, is_human, legal};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, StackItem, StackKind, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

const NEEDLE: &str = "Sandstone Needle";
const SKERRY: &str = "Saprazzan Skerry";
const MONK: &str = "Pinnacle Monk // Mystic Peak";
const PEAK_SPLIT: &str = "smash:";

// ================================================================== depletion lands
/// "{T}, Remove a depletion counter from this land: Add two mana. If there are no depletion counters on this land,
/// sacrifice it." It enters with two; the counters are kept as the uses made (`Used`), as Gemstone Mine's are.
fn depletion_tap(g: &mut Game, p: PlayerId, l: PermId, _n: u32) -> Res {
    let used = g.perm(l).data.int(DataKey::Used) + 1;
    g.perm_mut(l).data.set(DataKey::Used, Val::Int(used));
    if used >= 2 {
        crate::glog!(g, "    {} has no depletion counters left: sacrificed", g.perm(l).name);
        crate::impls::lands::sac_land(g, p, l)?;
    }
    Ok(())
}

fn peak_cols(_g: &Game, _p: PlayerId, _l: PermId) -> Colors {
    Colors::from_letters("R")
}

fn peak_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<crate::hooks::Opt>> {
    Ok(crate::impls::t6_lands::mdfc_land_opt(g, c, p, post).into_iter().collect())
}

// ================================================================== Hydroelectric Specimen
/// "When this creature enters, you may change the target of target instant or sorcery spell with a single target to
/// Hydroelectric Specimen." The spells it may take: one target, and the Specimen is a legal target for them.
fn takes(g: &Game, p: PlayerId, it: &StackItem, m: PermId) -> bool {
    let Some(c) = it.card else { return false };
    let d = g.db.get(c);
    let more =
        !(it.ctx.perms.is_empty() && it.ctx.faces.is_empty() && it.ctx.cards.is_empty() && it.ctx.spells.is_empty());
    if it.kind != StackKind::Spell || it.countered || !(d.instant || d.sorcery) || more {
        return false;
    }
    if it.ctx.target.is_some() == it.ctx.face.is_some() || it.ctx.target == Some(m) {
        return false;
    }
    // a player target can move to a creature only for "any target"; a permanent only if a creature is as legal
    let removal = d.tags.has(Tag::Rem);
    let fits = match it.ctx.target {
        Some(t) => removal || g.is_creature(t) || d.tags.str(Tag::Tgt) == Some("nl"),
        None => d.tags.has(Tag::Face),
    };
    // a removal spell's own limits (nonblack, toughness 4 or greater, mana value 4 or less ...)
    let limits = !removal || legal::perm_allowed(g, it.controller, c, m);
    // "target creature you control": only the caster's own creatures
    let own_only = crate::human::specs::spec(&d.name).is_some_and(|a| {
        a.iter().any(|k| matches!(k, crate::human::specs::Ask::Target(crate::human::specs::Tk::OwnCreature)))
    });
    let hidden = if it.controller == p { untargetable_by_its_controller(g, m, d.colors) } else { untargetable(g, m) };
    fits && limits && (!own_only || it.controller == p) && !hidden && !protected_from(g, m, d.colors)
}

/// the AI takes an opponent's removal or burn aimed at its controller or at a permanent worth more than the Specimen
fn ai_wants(g: &Game, p: PlayerId, it: &StackItem, m: PermId) -> Option<f64> {
    let d = g.db.get(it.card?);
    if it.controller == p || d.tags.str(Tag::Rem).is_none() {
        return None;
    }
    match it.ctx.target {
        Some(t) if g.perm(t).owner == p && (g.perm(t).is_cmd || pval(g, t) >= pval(g, m).max(4.0)) => Some(pval(g, t)),
        None if it.ctx.face == Some(p) => Some(1.0),
        _ => None,
    }
}

fn specimen_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || g.perm(m).owner != p {
        return Ok(());
    }
    let ids: Vec<u32> = g.stack.iter().filter(|it| takes(g, p, it, m)).map(|it| it.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let item = |g: &Game, id: u32| g.stack.iter().position(|x| x.id == id);
    let pick: Option<u32> = if is_human(g, p) {
        let labels: Vec<String> = ids
            .iter()
            .filter_map(|&id| item(g, id).map(|i| &g.stack[i]))
            .map(|it| {
                let at = match (it.ctx.target, it.ctx.face) {
                    (Some(t), _) => legal::describe_target(g, p, Target::Perm(t)),
                    (_, Some(q)) => legal::describe_target(g, p, Target::Player(q)),
                    _ => String::new(),
                };
                format!("{} (now aimed at {at})", it.name)
            })
            .collect();
        let prompt = "Hydroelectric Specimen: change the target of which spell to it?";
        choices::choose(g, p, "target", prompt, &labels, Some("none"), None)?.map(|k| ids[k])
    } else {
        ids.iter()
            .filter_map(|&id| {
                let it = &g.stack[item(g, id)?];
                ai_wants(g, p, it, m).map(|v| (id, v))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    };
    let Some(id) = pick else { return Ok(()) };
    if !trigger_window(g, p, Some(m), "change a spell's target to the Specimen", Some(3.0))? {
        return Ok(());
    }
    if g.perm(m).on_bf
        && let Some(j) = item(g, id)
        && takes(g, p, &g.stack[j], m)
    {
        g.stack[j].ctx.target = Some(m);
        g.stack[j].ctx.face = None;
        crate::glog!(g, "    Hydroelectric Specimen: {} now targets the Specimen", g.stack[j].name);
    }
    Ok(())
}

// ================================================================== Shatterskull Smashing, a person's targets
pub fn is_smashing(name: &str) -> bool {
    name.starts_with("Shatterskull Smashing")
}

fn smash_cands(g: &Game, p: PlayerId) -> Vec<PermId> {
    choices::damage_targets(g, p, Colors::from_letters("R"))
        .into_iter()
        .filter_map(|t| match t {
            Target::Perm(m) => Some(m),
            _ => None,
        })
        .collect()
}

/// the damage X deals: twice X from 6 up
fn smash_damage(x: i32) -> i32 {
    if x >= 6 { 2 * x } else { x }
}

/// Up to two target creatures and/or planeswalkers and how the damage is divided (each gets at least 1), chosen as the
/// spell is cast: the targets in `ctx.perms`, the first one's share in `ctx.mode`.
pub fn smash_pick(g: &mut Game, p: PlayerId, x: i32, ctx: &mut Ctx) -> Res {
    let dmg = smash_damage(x);
    let mut cands = smash_cands(g, p);
    let mut picked: Vec<PermId> = vec![];
    for (i, none) in ["no target", "no second target"].into_iter().enumerate() {
        // each target takes at least 1 damage
        if dmg <= i as i32 || cands.is_empty() {
            break;
        }
        let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        let which = if i == 0 { "first" } else { "second" };
        let prompt = format!("Shatterskull Smashing ({dmg} damage): choose the {which} target (up to two)");
        let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some(none), None)? else { break };
        picked.push(cands.remove(k));
    }
    let mut first = dmg;
    if picked.len() == 2 {
        let shares: Vec<i32> = choices::amount_choices(dmg as u32 - 1)
            .into_iter()
            .map(|v| v as i32)
            .filter(|&v| v >= 1 && v < dmg)
            .collect();
        let names: Vec<String> = picked.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        let labels: Vec<String> =
            shares.iter().map(|&a| format!("{a} to {}, {} to {}", names[0], dmg - a, names[1])).collect();
        let prompt = "Shatterskull Smashing: divide the damage";
        first = shares[choices::choose(g, p, "choose", prompt, &labels, None, None)?.unwrap_or(0)];
    }
    ctx.perms = picked;
    ctx.mode = Some(intern(&format!("{PEAK_SPLIT}{first}")));
    Ok(())
}

/// a person's Smashing resolves with what was chosen; false: not one (the AI's targets are picked as it resolves)
pub fn smash_person_resolve(g: &mut Game, p: PlayerId, ctx: &Ctx) -> Res<bool> {
    let Some(first) = ctx.mode.and_then(|m: Sym| m.strip_prefix(PEAK_SPLIT)).and_then(|n| n.parse::<i32>().ok()) else {
        return Ok(false);
    };
    let dmg = smash_damage(ctx.x.max(0));
    let shares = [first, dmg - first];
    let legal_now = smash_cands(g, p);
    for (&m, n) in ctx.perms.iter().zip(shares) {
        if n > 0 && legal_now.contains(&m) && g.perm(m).on_bf {
            choices::apply_damage(g, p, Target::Perm(m), n, "Shatterskull Smashing", "burn")?;
        }
    }
    crate::engine::life::check_state(g)?;
    Ok(true)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for name in [NEEDLE, SKERRY] {
        r.card(db, name)?.on_tap_land = Some(depletion_tap);
    }
    let c = r.card(db, MONK)?;
    c.land_cols = Some(peak_cols);
    c.hand_options = Some(peak_options);
    r.card(db, crate::impls::t45_yuriko::SPECIMEN)?.etb = Some(specimen_etb);
    Ok(())
}
