//! Practice mode: Commandeer and Misdirection, the spells that act on another spell without countering it. Cast in
//! response by a person (they resolved with no effect before): they pick the spell, how they pay, and every new target.
//! (The AI casts them in `impls::t6_counters`.)
//! - **Commandeer** ({5}{U}{U}, or exile two blue cards: gain control of target noncreature spell; you may choose new
//!   targets for it). A spell cast by its own card code gives its new controller what `cast::resolve` can carry out of
//!   it (`stack::counter_window_by`); a permanent spell of that kind is not offered.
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
pub(super) enum New {
    Target(Target),
    Item(u32),
    /// a creature card in that player's graveyard (Reanimate, Raise Dead)
    Grave(CardId, PlayerId),
    /// no stack item: a counterspell aimed at Misdirection, which has left the stack when it resolves
    Gone,
}

fn cname(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

fn item(g: &Game, id: u32) -> Option<&StackItem> {
    g.stack.iter().find(|x| x.id == id)
}

/// how many different things the spell targets (a target recorded twice, in `target` and in `perms`, is one)
fn target_count(c: &Ctx) -> usize {
    fn distinct<T: PartialEq>(one: Option<T>, more: &[T]) -> usize {
        let mut all: Vec<&T> = one.iter().collect();
        for x in more {
            if !all.contains(&x) {
                all.push(x);
            }
        }
        all.len()
    }
    distinct(c.target, &c.perms)
        + distinct(c.face, &c.faces)
        + distinct(c.rean_target, &c.cards)
        + distinct(c.counter, &c.also)
}

/// the spell has exactly one target
pub fn single_target(it: &StackItem) -> bool {
    target_count(&it.ctx) == 1
}

/// the permanent or player the spell targets
fn old_target(c: &Ctx) -> Option<Target> {
    (c.target.or(c.perms.first().copied()).map(Target::Perm))
        .or(c.face.or(c.faces.first().copied()).map(Target::Player))
}

fn whose(g: &Game, q: PlayerId, it: &StackItem) -> String {
    let who = if it.controller == q { "your".to_string() } else { format!("{}'s", g.player(it.controller).name) };
    format!("{who} {}", it.name)
}

/// what the spell targets now
fn aim(g: &Game, q: PlayerId, it: &StackItem) -> String {
    let c = &it.ctx;
    if let Some(t) = old_target(c) {
        legal::describe_target(g, q, t)
    } else if let Some(t) = c.counter {
        item(g, t).map_or_else(|| "a spell that is gone".into(), |x| x.name.clone())
    } else {
        c.rean_target.or(c.cards.first().copied()).map_or_else(String::new, |x| cname(g, x))
    }
}

/// the other graveyard cards a spell that targets one (Reanimate, Raise Dead) could target instead
fn new_grave_targets(g: &Game, q: PlayerId, it: &StackItem, card: CardId) -> Vec<(String, New)> {
    let caster = it.controller;
    let cands = if it.ctx.rean_target.is_some() {
        let kind = g.db.get(card).tags.str(Tag::Rean).unwrap_or("animate");
        choices::rean_candidates(g, caster, kind)
    } else if matches!(super::specs::spec(&cname(g, card)), Some([super::specs::Ask::GyTarget])) {
        g.player(caster).gy.iter().filter(|&&x| g.db.get(x).creature).map(|&x| (x, caster)).collect()
    } else {
        vec![]
    };
    let old = it.ctx.rean_target.or(it.ctx.cards.first().copied());
    let whose = |p: PlayerId| if p == q { "your".into() } else { format!("{}'s", g.player(p).name) };
    cands
        .into_iter()
        .filter(|x| Some(x.0) != old)
        .map(|(x, p)| (format!("{} in {} graveyard", cname(g, x), whose(p)), New::Grave(x, p)))
        .collect()
}

/// the other targets the spell's controller could have given it, described for q. `misdirection`: the Misdirection being
/// cast, which a counterspell may be turned on
pub(super) fn new_targets(g: &Game, q: PlayerId, id: u32, misdirection: Option<CardId>) -> Vec<(String, New)> {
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
    let Some(old) = old_target(&it.ctx) else { return new_grave_targets(g, q, it, card) };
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
    // a modal card a person cast: what its mode may target (`human::modes`)
    if let Some(ms) = super::modes::targets_of(g, caster, card) {
        all = ms.into_iter().map(Target::Perm).collect();
    }
    // "target player" with no removal tag: any player
    if matches!(old, Target::Player(_)) && !g.db.get(card).tag(Tag::Rem) {
        all = g.players.iter().filter(|p| p.alive).map(|p| Target::Player(p.id)).collect();
    }
    // a spell its own card code aims (not one a person cast through `cast_card`, whose targets are those above)
    if !it.generic
        && let Some((coded, _)) = stack::coded_targets(g, caster, card, &it.ctx)
    {
        all = coded;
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

pub(super) fn retarget(g: &mut Game, id: u32, new: New) {
    let Some(it) = g.stack.iter_mut().find(|x| x.id == id) else { return };
    let c = &mut it.ctx;
    match new {
        New::Target(t) => {
            // the old target wherever it is recorded
            match (old_target(c), t) {
                (Some(Target::Perm(o)), Target::Perm(m)) => {
                    c.perms.iter_mut().filter(|x| **x == o).for_each(|x| *x = m);
                }
                (Some(Target::Player(o)), Target::Player(p)) => {
                    c.faces.iter_mut().filter(|x| **x == o).for_each(|x| *x = p);
                }
                _ => {}
            }
            match t {
                Target::Perm(m) => (c.target, c.face) = (Some(m), None),
                Target::Player(p) => (c.target, c.face) = (None, Some(p)),
            }
        }
        New::Grave(x, p) => {
            if c.rean_target.is_some() {
                (c.rean_target, c.rean_src) = (Some(x), Some(p));
            } else {
                c.cards = vec![x];
            }
        }
        New::Item(n) => c.counter = Some(n),
        New::Gone => c.counter = Some(0), // no item has id 0: it resolves with no target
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
/// resolves and `id` is still there, who controls it as it does (q, or whoever took it). Err: why it couldn't be cast
fn cast_at(g: &mut Game, q: PlayerId, c: CardId, id: u32) -> Res<Result<Option<PlayerId>, String>> {
    let name = cname(g, c);
    if let Some(why) = super::modes::may_cast(g, q, c) {
        return Ok(Err(why)); // timing and locks
    }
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
    let Some((owner, imp, what)) = item(g, id).map(|x| (x.controller, x.imp, x.name.clone())) else {
        engine::cast::on_cast(g, q, c)?;
        g.player_mut(q).gy.push(c);
        return Ok(Ok(None));
    };
    crate::glog!(g, "  {} casts {name} at {what}", g.player(q).name);
    let aff = if owner == q { vec![] } else { vec![(owner, imp.max(4.0))] };
    match stack::cast_window(g, q, c, Ctx::default(), imp.max(4.0), aff)? {
        Err(by) => {
            engine::cast::countered_to_zone(g, q, c, "hand", &Ctx::default(), by)?;
            Ok(Ok(None))
        }
        Ok((who, _)) => {
            g.player_mut(q).gy.push(c);
            Ok(Ok(item(g, id).is_some_and(|x| !x.countered).then_some(who)))
        }
    }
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
    // (legal with no other target to move it to: it then does nothing)
    match cast_at(g, q, c, id)? {
        Err(why) => return Ok(Some(why)),
        Ok(None) => return Ok(None),
        Ok(Some(who)) if who != q => {
            retarget_by(g, who, id)?; // taken: its new controller redirects
            return Ok(None);
        }
        Ok(Some(_)) => {}
    }
    // the new target, chosen as Misdirection resolves (the spell has one target, so it must change if it can)
    let news = new_targets(g, q, id, Some(c));
    if news.is_empty() {
        // (a legal cast that resolved all the same: not a refusal)
        crate::glog!(g, "    {spell} has no other legal target, so it keeps its own");
        return Ok(None);
    }
    let labels: Vec<String> = news.iter().map(|n| n.0.clone()).collect();
    let prompt = format!("{MISDIRECTION}: choose a new target for {spell}");
    let k = choices::choose_one(g, q, "target", &prompt, &labels)?;
    crate::glog!(g, "    {spell} now targets {}", news[k].0);
    retarget(g, id, news[k].1);
    Ok(None)
}

/// A "change the target" effect that `who` controls because they took the spell that has it: they pick the new target of
/// stack item `id` (a person from every legal one; the AI as with Misdirection)
pub fn retarget_by(g: &mut Game, who: PlayerId, id: u32) -> Res {
    if !crate::human::is_human(g, who) {
        crate::impls::t6_counters::misdirect(g, who, id)?;
        return Ok(());
    }
    let news = new_targets(g, who, id, None);
    if news.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = news.iter().map(|n| n.0.clone()).collect();
    let k = choices::choose_one(g, who, "target", "Choose a new target", &labels)?;
    retarget(g, id, news[k].1);
    Ok(())
}

/// Commandeer, cast by q in response: None, or why not
pub fn commandeer(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let spells: Vec<u32> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.kind == StackKind::Spell && !it.countered)
        .filter(|it| {
            it.card.is_some_and(|x| {
                let d = g.db.get(x);
                // (a permanent spell cast by its own card code: that code alone puts it on the battlefield)
                !d.creature && (it.generic || it.ctx.counter.is_some() || d.instant || d.sorcery)
            })
        })
        .map(|it| it.id)
        .collect();
    if spells.is_empty() {
        return Ok(Some(format!("{COMMANDEER} takes a noncreature spell on the stack: there is none it can take.")));
    }
    let Some(id) = pick_spell(g, q, COMMANDEER, &spells)? else { return Ok(Some("Cancelled.".into())) };
    let q = match cast_at(g, q, c, id)? {
        Err(why) => return Ok(Some(why)),
        Ok(None) => return Ok(None),
        // taken itself: whoever took it gains control of the spell
        Ok(Some(who)) if !crate::human::is_human(g, who) => {
            crate::impls::t6_counters::commandeer(g, who, id)?;
            return Ok(None);
        }
        Ok(Some(who)) => who,
    };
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
