//! Practice mode: Commandeer and Misdirection, the spells that act on another spell without countering it. Cast in
//! response by a person (they resolved with no effect before): they pick the spell, how they pay, and every new target.
//! (The AI casts them in `impls::t6_counters`.)
//! - **Commandeer** ({5}{U}{U}, or exile two blue cards: gain control of target noncreature spell; you may choose new
//!   targets for it). A spell the engine resolves from the stack, or a counterspell: a spell cast by its own card code
//!   records nothing to hand over and is not offered.
//! - **Misdirection** ({3}{U}{U}, or exile a blue card: change the target of target spell with a single target),
//!   counterspells included: aimed back at Misdirection itself, which has left the stack, the counterspell does nothing.

use super::{Target, choices, legal, mana};
use crate::engine::{self, stack};
use crate::flow::Res;
use crate::ids::{CardId, PlayerId};
use crate::state::{Ctx, Game, StackItem, StackKind};
use crate::tag::Tag;

pub const COMMANDEER: &str = "Commandeer";
pub const MISDIRECTION: &str = "Misdirection";

/// a new target for a spell on the stack
#[derive(Clone, Copy)]
enum New {
    Target(Target),
    Item(u32),
    /// no stack item: a counterspell aimed at Misdirection, which has left the stack when it resolves
    Gone,
}

fn cname(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

fn item(g: &Game, id: u32) -> Option<&StackItem> {
    g.stack.iter().find(|x| x.id == id)
}

/// the spell has exactly one target
fn single_target(it: &StackItem) -> bool {
    let c = &it.ctx;
    let n = [c.target.is_some(), c.face.is_some(), c.counter.is_some(), c.rean_target.is_some()];
    n.into_iter().filter(|&x| x).count() == 1 && c.perms.is_empty() && c.faces.is_empty() && c.cards.is_empty()
}

fn whose(g: &Game, q: PlayerId, it: &StackItem) -> String {
    let who = if it.controller == q { "your".to_string() } else { format!("{}'s", g.player(it.controller).name) };
    format!("{who} {}", it.name)
}

/// what the spell targets now
fn aim(g: &Game, q: PlayerId, it: &StackItem) -> String {
    let c = &it.ctx;
    if let Some(m) = c.target {
        legal::describe_target(g, q, Target::Perm(m))
    } else if let Some(p) = c.face {
        legal::describe_target(g, q, Target::Player(p))
    } else if let Some(t) = c.counter {
        item(g, t).map_or_else(|| "a spell that is gone".into(), |x| x.name.clone())
    } else {
        c.rean_target.map_or_else(String::new, |x| cname(g, x))
    }
}

/// the other targets the spell's controller could have given it, described for q. `misdirection`: the Misdirection being
/// cast, which a counterspell may be turned on
fn new_targets(g: &Game, q: PlayerId, id: u32, misdirection: Option<CardId>) -> Vec<(String, New)> {
    let Some(it) = item(g, id) else { return vec![] };
    let (caster, Some(card)) = (it.controller, it.card) else { return vec![] };
    if let Some(old) = it.ctx.counter {
        let mut out: Vec<(String, New)> = g
            .stack
            .iter()
            .rev()
            .filter(|x| x.id != id && x.id != old && !x.countered && stack::counter_ok_item(g, caster, card, x))
            .map(|x| (whose(g, q, x), New::Item(x.id)))
            .collect();
        if misdirection.is_some_and(|m| stack::counter_ok_by(g, caster, card, m)) {
            out.push((format!("{MISDIRECTION} itself (the counterspell does nothing)"), New::Gone));
        }
        return out;
    }
    let old: Option<Target> = it.ctx.target.map(Target::Perm).or(it.ctx.face.map(Target::Player));
    let Some(old) = old else { return vec![] };
    let mut all = legal::spell_targets(g, caster, card).unwrap_or_default();
    if let Some(spec) = crate::impls::common::cast_target_spec(g, card) {
        all = g
            .players
            .iter()
            .flat_map(|p| p.perms.iter().copied())
            .filter(|&m| crate::impls::common::cast_target_legal(g, caster, card, spec, Some(m)))
            .map(Target::Perm)
            .collect();
    }
    // "target player" with no removal tag: any player
    if matches!(old, Target::Player(_)) && !g.db.get(card).tag(Tag::Rem) {
        all = g.players.iter().filter(|p| p.alive).map(|p| Target::Player(p.id)).collect();
    }
    all.into_iter()
        .filter(|&t| t != old)
        .filter(|&t| match t {
            Target::Player(p) => p == caster || legal::player_targetable(g, p),
            Target::Perm(m) => g.perm(m).on_bf,
        })
        .map(|t| (legal::describe_target(g, q, t), New::Target(t)))
        .collect()
}

fn retarget(g: &mut Game, id: u32, new: New) {
    let Some(it) = g.stack.iter_mut().find(|x| x.id == id) else { return };
    match new {
        New::Target(Target::Perm(m)) => (it.ctx.target, it.ctx.face) = (Some(m), None),
        New::Target(Target::Player(p)) => (it.ctx.target, it.ctx.face) = (None, Some(p)),
        New::Item(n) => it.ctx.counter = Some(n),
        New::Gone => it.ctx.counter = Some(0), // no item has id 0: it resolves with no target
    }
}

/// the spell of `items` the person picks (the only one without asking)
fn pick_spell(g: &Game, q: PlayerId, what: &str, items: &[u32]) -> Res<Option<u32>> {
    if let [id] = items {
        return Ok(Some(*id));
    }
    let labels: Vec<String> = items
        .iter()
        .filter_map(|&id| item(g, id))
        .map(|it| match aim(g, q, it) {
            a if a.is_empty() => whose(g, q, it),
            a => format!("{} (targeting {a})", whose(g, q, it)),
        })
        .collect();
    let prompt = format!("{what}: which spell?");
    Ok(choices::choose(g, q, "target", &prompt, &labels, Some("cancel"), None)?.map(|i| items[i]))
}

/// q casts c at the spell `id`: they choose how to pay, the spell goes on the stack (it can be countered), and if it
/// resolves and `id` is still there, true. Err: why it couldn't be cast
fn cast_at(g: &mut Game, q: PlayerId, c: CardId, id: u32) -> Res<Result<bool, String>> {
    let name = cname(g, c);
    let (gn, pips) = legal::base_cost(g, q, c);
    let can_mana = mana::card_cost_problem(g, q, c, gn, &pips);
    let alt = legal::spell_alt_label(g, q, c);
    let use_alt = match (&alt, &can_mana) {
        (Some(a), None) => {
            let labels = vec![format!("pay {}", mana::cost_text(gn, &pips)), a.clone()];
            let prompt = format!("{name}: how do you pay?");
            let Some(k) = choices::choose(g, q, "choose", &prompt, &labels, Some("cancel"), None)? else {
                return Ok(Err("Cancelled.".into()));
            };
            k == 1
        }
        (Some(_), Some(_)) => true,
        (None, None) => false,
        (None, Some(why)) => return Ok(Err(format!("Can't cast {name}. {why}"))),
    };
    if use_alt {
        if !super::human::pay_spell_alt(g, q, c)? {
            return Ok(Err(format!("Can't pay {name}'s alternative cost.")));
        }
    } else if let Some(why) = mana::pay_card_from_pool(g, q, c, gn, &pips) {
        return Ok(Err(why));
    }
    let pl = g.player_mut(q);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(Err(format!("{name} left your hand."))) };
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    engine::cast::on_cast(g, q, c)?;
    let Some((owner, imp, what)) = item(g, id).map(|x| (x.controller, x.imp, x.name.clone())) else {
        g.player_mut(q).gy.push(c);
        return Ok(Ok(false));
    };
    crate::glog!(g, "  {} casts {name} at {what}", g.player(q).name);
    let aff = if owner == q { vec![] } else { vec![(owner, imp.max(4.0))] };
    let (ok, by) = stack::counter_window_by(g, q, c, imp.max(4.0), aff)?;
    if !ok {
        engine::cast::countered_to_zone(g, q, c, "hand", &Ctx::default(), by)?;
        return Ok(Ok(false));
    }
    g.player_mut(q).gy.push(c);
    Ok(Ok(item(g, id).is_some_and(|x| !x.countered)))
}

/// Misdirection, cast by q in response: None, or why not
pub fn misdirection(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let spells: Vec<u32> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.kind == StackKind::Spell && !it.countered && it.card.is_some() && single_target(it))
        .map(|it| it.id)
        .collect();
    if spells.is_empty() {
        return Ok(Some(format!("{MISDIRECTION} changes the target of a spell with a single target: there is none.")));
    }
    let Some(id) = pick_spell(g, q, MISDIRECTION, &spells)? else { return Ok(Some("Cancelled.".into())) };
    let spell = item(g, id).map_or_else(String::new, |x| x.name.clone());
    if new_targets(g, q, id, Some(c)).is_empty() {
        return Ok(Some(format!("{spell} has no other legal target.")));
    }
    match cast_at(g, q, c, id)? {
        Err(why) => return Ok(Some(why)),
        Ok(false) => return Ok(None),
        Ok(true) => {}
    }
    // the new target, chosen as Misdirection resolves (the spell has one target, so it must change if it can)
    let news = new_targets(g, q, id, Some(c));
    if news.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = news.iter().map(|n| n.0.clone()).collect();
    let prompt = format!("{MISDIRECTION}: choose a new target for {spell}");
    let k = choices::choose_one(g, q, "target", &prompt, &labels)?;
    crate::glog!(g, "    {spell} now targets {}", news[k].0);
    retarget(g, id, news[k].1);
    Ok(None)
}

/// Commandeer, cast by q in response: None, or why not
pub fn commandeer(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let spells: Vec<u32> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.kind == StackKind::Spell && !it.countered && (it.generic || it.ctx.counter.is_some()))
        .filter(|it| it.card.is_some_and(|x| !g.db.get(x).creature))
        .map(|it| it.id)
        .collect();
    if spells.is_empty() {
        return Ok(Some(format!("{COMMANDEER} takes a noncreature spell on the stack: there is none it can take.")));
    }
    let Some(id) = pick_spell(g, q, COMMANDEER, &spells)? else { return Ok(Some("Cancelled.".into())) };
    match cast_at(g, q, c, id)? {
        Err(why) => return Ok(Some(why)),
        Ok(false) => return Ok(None),
        Ok(true) => {}
    }
    let Some(it) = g.stack.iter_mut().find(|x| x.id == id) else { return Ok(None) };
    if it.controller != q {
        it.ctx.owner.get_or_insert(it.controller);
        it.controller = q;
    }
    let spell = it.name.clone();
    crate::glog!(g, "    {} gains control of {spell}", g.player(q).name);
    // "you may choose new targets"
    let news = new_targets(g, q, id, None);
    let Some(it) = item(g, id).filter(|_| !news.is_empty()) else { return Ok(None) };
    let mut labels = vec![format!("keep the target: {}", aim(g, q, it))];
    labels.extend(news.iter().map(|n| n.0.clone()));
    let prompt = format!("{COMMANDEER}: you may choose a new target for {spell}");
    let k = choices::choose_one(g, q, "target", &prompt, &labels)?;
    if k > 0 {
        retarget(g, id, news[k - 1].1);
    }
    Ok(None)
}
