//! Practice mode: Commandeer and Misdirection, the spells that act on another spell without countering it. Cast in
//! response by a person (they resolved with no effect before): they pick the spell, how they pay, and every new target.
//! (The AI casts them in `impls::t6_counters`.)
//! - **Commandeer** ({5}{U}{U}, or exile two blue cards: gain control of target noncreature spell; you may choose new
//!   targets for it). A spell cast by its own card code gives its new controller what `cast::resolve` can carry out of
//!   it (`stack::counter_window_by`); a permanent spell of that kind is not offered.
//! - **Misdirection** ({3}{U}{U}, or exile a blue card: change the target of target spell with a single target),
//!   counterspells included: aimed back at Misdirection itself, which has left the stack, the counterspell does nothing.

use super::{Target, choices, legal, mana};
use crate::engine::life::lose_life;
use crate::engine::{self, stack};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, StackItem, StackKind};
use crate::tag::Tag;

pub const COMMANDEER: &str = "Commandeer";
pub const MISDIRECTION: &str = "Misdirection";
pub const IMPS: &str = "Imp's Mischief";
pub const REDIRECT_LIGHTNING: &str = "Redirect Lightning";
pub const BOLT_BEND: &str = "Bolt Bend";

/// a new target for a spell on the stack
#[derive(Clone, Copy, PartialEq)]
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

/// is the spell's permanents and players recorded by clause (`Ctx::slots`)
fn by_slot(c: &Ctx) -> bool {
    c.slots.iter().any(|&x| x != (None, None))
}

/// how many targets the spell has (CR 115.9a counts each instance of the word "target", the same object twice included;
/// without clauses a target recorded in `target` and in `perms` is one)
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
    let objects = match by_slot(c) {
        true => c.slots.iter().filter(|&&x| x != (None, None)).count(),
        false => distinct(c.target, &c.perms) + distinct(c.face, &c.faces),
    };
    objects + distinct(c.rean_target, &c.cards) + distinct(c.counter, &c.also)
}

/// the spell an item is: an adventure or a split card's half as it was cast (`impls::faces`, CR 709.3a, 715.3b)
fn spell_of_item(g: &Game, it: &StackItem) -> Option<CardId> {
    it.card.map(|c| crate::impls::faces::cast_as(g, c, &it.ctx))
}

/// a permanent spell has no targets, an Aura's (and a bestowed card's) and an adventure's aside (CR 115.1, 303.4a):
/// what one records is for its enters ability, which is not the spell's to change
fn no_targets(g: &Game, it: &StackItem) -> bool {
    let Some(c) = it.card.filter(|_| it.kind == crate::state::StackKind::Spell && it.ctx.mode != Some("adventure"))
    else {
        return false;
    };
    let d = g.db.get(c);
    d.perm && !d.has_subtype("aura") && stack::coded_targets(g, it.controller, c, &it.ctx).is_none()
}

/// the targets of the item `it` that something could change (an ability's by object: it has one restriction)
fn targets_of(g: &Game, it: &StackItem) -> Vec<Old> {
    if no_targets(g, it) {
        vec![]
    } else if it.kind == crate::state::StackKind::Ability {
        by_object(&it.ctx)
    } else {
        old_targets(&it.ctx)
    }
}

/// the spell or ability has exactly one target
pub fn single_target(g: &Game, it: &StackItem) -> bool {
    !no_targets(g, it) && target_count(&it.ctx) == 1
}

/// one of the things a spell targets now
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Old {
    Item(u32),
    Perm(PermId),
    Player(PlayerId),
    Grave(CardId),
    /// the permanent or player in clause i of the spell (`Ctx::slots`): each instance of the word "target" is a target of
    /// its own, whatever it is aimed at (CR 115.3)
    Slot(usize),
}

/// the permanent or player `old` stands for
pub(super) fn held(c: &Ctx, old: Old) -> Old {
    match old {
        Old::Slot(i) => match c.slots.get(i) {
            Some(&(Some(m), _)) => Old::Perm(m),
            Some(&(None, Some(q))) => Old::Player(q),
            _ => old,
        },
        o => o,
    }
}

/// everything the spell targets: spells first, then permanents and players (clause by clause where the spell records
/// them so), graveyard cards
pub(super) fn old_targets(c: &Ctx) -> Vec<Old> {
    if !by_slot(c) {
        return by_object(c);
    }
    let taken = (0..c.slots.len()).filter(|&i| c.slots[i] != (None, None)).map(Old::Slot);
    let rest = by_object(c);
    let spells = rest.iter().copied().filter(|o| matches!(o, Old::Item(_)));
    let cards = rest.iter().copied().filter(|o| matches!(o, Old::Grave(_)));
    spells.chain(taken).chain(cards).collect()
}

/// everything targeted, each object once
fn by_object(c: &Ctx) -> Vec<Old> {
    let mut out: Vec<Old> = vec![];
    let all = (c.counter.iter().chain(&c.also).map(|&x| Old::Item(x)))
        .chain(c.target.iter().chain(&c.perms).map(|&x| Old::Perm(x)))
        .chain(c.face.iter().chain(&c.faces).map(|&x| Old::Player(x)))
        .chain(c.rean_target.iter().chain(&c.cards).map(|&x| Old::Grave(x)));
    for o in all {
        if !out.contains(&o) {
            out.push(o);
        }
    }
    out
}

fn whose(g: &Game, q: PlayerId, it: &StackItem) -> String {
    let who = if it.controller == q { "your".to_string() } else { format!("{}'s", g.player(it.controller).name) };
    format!("{who} {}", it.name)
}

/// " (targeting X)" for the stack item, or nothing
pub(super) fn aimed_text(g: &Game, q: PlayerId, id: u32) -> String {
    match item(g, id).map_or_else(String::new, |it| aim(g, q, it)) {
        a if a.is_empty() => a,
        a => format!(" (targeting {a})"),
    }
}

/// what the spell targets now
fn aim(g: &Game, q: PlayerId, it: &StackItem) -> String {
    old_targets(&it.ctx).first().map_or_else(String::new, |&o| describe(g, q, held(&it.ctx, o)))
}

fn describe(g: &Game, q: PlayerId, old: Old) -> String {
    match old {
        Old::Slot(i) => format!("target {}", i + 1),
        Old::Perm(m) => legal::describe_target(g, q, Target::Perm(m)),
        Old::Player(p) => legal::describe_target(g, q, Target::Player(p)),
        Old::Item(n) => item(g, n).map_or_else(|| "a spell that is gone".into(), |x| x.name.clone()),
        Old::Grave(x) => cname(g, x),
    }
}

/// the other graveyard cards a spell that targets one (Reanimate, Raise Dead) could target instead
fn new_grave_targets(g: &Game, q: PlayerId, it: &StackItem, card: CardId) -> Vec<(String, New)> {
    let caster = it.controller;
    let cands = if it.ctx.rean_target.is_some() {
        let kind = g.db.get(card).tags.str(Tag::Rean).unwrap_or("animate");
        choices::rean_candidates(g, caster, kind)
    } else if let Some(cs) = crate::dsl::regrow_cands(g, caster, card) {
        cs.into_iter().map(|x| (x, caster)).collect()
    } else if let Some((_, cs)) = gy_choices(g, caster, card) {
        cs.into_iter().map(|x| (x, caster)).collect()
    } else {
        vec![]
    };
    let now = targets_of(g, it);
    let whose = |p: PlayerId| if p == q { "your".into() } else { format!("{}'s", g.player(p).name) };
    cands
        .into_iter()
        .filter(|x| !now.contains(&Old::Grave(x.0)))
        .map(|(x, p)| (format!("{} in {} graveyard", cname(g, x), whose(p)), New::Grave(x, p)))
        .collect()
}

/// has the spell `id` several targets (any of which may be changed alone), and can one of them be changed at all
pub(super) fn many_targets(g: &Game, q: PlayerId, id: u32) -> Option<bool> {
    let olds = item(g, id).map_or_else(Vec::new, |it| targets_of(g, it));
    (olds.len() > 1).then(|| olds.iter().any(|&o| !new_targets_for(g, q, id, None, o).is_empty()))
}

/// the other targets the spell's controller could have given it, described for q. `misdirection`: the Misdirection being
/// cast, which a counterspell may be turned on
pub(super) fn new_targets(g: &Game, q: PlayerId, id: u32, misdirection: Option<CardId>) -> Vec<(String, New)> {
    let first = item(g, id).and_then(|it| targets_of(g, it).first().copied());
    first.map_or_else(Vec::new, |old| new_targets_for(g, q, id, misdirection, old))
}

/// `new_targets` for the target `old` of the spell (never one it already has)
fn new_targets_for(g: &Game, q: PlayerId, id: u32, misdirection: Option<CardId>, old: Old) -> Vec<(String, New)> {
    let Some(it) = item(g, id) else { return vec![] };
    let slot_i = match old {
        Old::Slot(i) => Some(i),
        _ => None,
    };
    let old = held(&it.ctx, old);
    if it.kind == crate::state::StackKind::Ability {
        // an ability: the permanents its own restriction allows (the card's spell targeting is not the ability's)
        let mut slot = it.clone();
        match old {
            Old::Perm(m) => (slot.ctx.target, slot.ctx.face) = (Some(m), None),
            Old::Player(p) => (slot.ctx.target, slot.ctx.face) = (None, Some(p)),
            _ => return vec![],
        }
        let taken = by_object(&it.ctx);
        let tg = stack::ability_new_all(g, &slot).into_iter().filter(|t| match *t {
            Target::Perm(m) => !taken.contains(&Old::Perm(m)),
            Target::Player(p) => !taken.contains(&Old::Player(p)),
        });
        return tg.map(|t| (legal::describe_target(g, q, t), New::Target(t))).collect();
    }
    // (an adventure or a split card's half is the spell whose targets these are, `impls::faces`)
    let (caster, Some(card)) = (it.controller, it.card.map(|c| crate::impls::faces::cast_as(g, c, &it.ctx))) else {
        return vec![];
    };
    let now = old_targets(&it.ctx);
    if matches!(old, Old::Item(_)) {
        let mut out: Vec<(String, New)> = g
            .stack
            .iter()
            .rev()
            .filter(|x| {
                x.id != id
                    && !x.countered
                    && !now.contains(&Old::Item(x.id))
                    && stack::counter_ok_item(g, caster, card, x)
            })
            .map(|x| (whose(g, q, x), New::Item(x.id)))
            .collect();
        if misdirection.is_some_and(|m| stack::counter_ok_by(g, caster, card, m)) {
            out.push((format!("{MISDIRECTION} itself (the counterspell does nothing)"), New::Gone));
        }
        return out;
    }
    let old = match old {
        Old::Perm(m) => Target::Perm(m),
        Old::Player(p) => Target::Player(p),
        _ => return new_grave_targets(g, q, it, card),
    };
    // card code's spells with several targets or modes: what the slot that holds `old` says, as at announcement
    if crate::impls::slotted::has(g, card) {
        let held = |&(m, p): &(Option<PermId>, Option<PlayerId>)| match old {
            Target::Perm(x) => m == Some(x),
            Target::Player(x) => p == Some(x),
        };
        let Some(i) = slot_i.or_else(|| it.ctx.slots.iter().position(held)) else { return vec![] };
        let tg = crate::impls::slotted::may_take(g, caster, card, &it.ctx, i).into_iter();
        return tg.filter(|&t| t != old).map(|t| (legal::describe_target(g, q, t), New::Target(t))).collect();
    }
    // (at the spell's own X, and only what its chosen modes reach)
    let mut all = legal::new_targets(g, caster, card, &it.ctx).unwrap_or_default();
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
    // a spell of the ability language with modes or several targets: what the slot that holds `old` says, as at
    // announcement
    if it.ctx.modes.is_some() || it.ctx.slots.len() > 1 {
        use crate::impls::t6_redirects::command_targets;
        let holds = |&(m, q): &(Option<PermId>, Option<PlayerId>)| match old {
            Target::Perm(x) => m == Some(x),
            Target::Player(x) => q == Some(x),
        };
        let slots = crate::dsl::spell_slots(g, card, it.ctx.modes.as_deref());
        let at = slot_i.or_else(|| it.ctx.slots.iter().position(holds));
        // (a spell with one target records it in the target fields only)
        let slot = match at {
            Some(i) => slots.get(i),
            None => slots.first().filter(|_| slots.len() == 1 && it.ctx.slots.is_empty()),
        };
        if let Some(slot) = slot {
            all = crate::dsl::slot_targets(g, caster, slot, None, Some(card));
        }
        // (Kozilek's Command and Eldrazi Confluence: card code, by mode)
        let mode = at.and_then(|i| it.ctx.modes.as_ref()?.get(i).copied());
        if let Some(mode) = mode {
            let command = command_targets(g, caster, card, mode, it.ctx.x);
            if !command.is_empty() {
                all = command;
            }
        }
    }
    // a spell its own card code aims (not one a person cast through `cast_card`, whose targets are those above), or
    // one whose targets nothing above knows (a protection Aura)
    if (!it.generic || all.is_empty())
        && let Some((coded, _)) = stack::coded_targets(g, caster, card, &it.ctx)
    {
        all = coded;
    }
    if let Target::Perm(o) = old {
        all.retain(|t| !matches!(*t, Target::Perm(n) if !crate::engine::removal::keeps_mode(g, card, o, n)));
    }
    // (clauses of their own may hold the same object, CR 115.3)
    let apart = slot_i.is_some() && it.ctx.slots.len() > 1;
    let taken = |t: Target| match t {
        _ if apart => false,
        Target::Perm(m) => now.contains(&Old::Perm(m)),
        Target::Player(p) => now.contains(&Old::Player(p)),
    };
    all.into_iter()
        .filter(|&t| t != old && !taken(t))
        .filter(|&t| match t {
            Target::Player(p) => crate::engine::values::may_target_player(g, caster, p, g.db.get(card).colors),
            Target::Perm(m) => g.perm(m).on_bf,
        })
        .map(|t| (legal::describe_target(g, q, t), New::Target(t)))
        .collect()
}

/// may the target `old` of the spell or ability `id` be changed to permanent `n`: its own words, as at announcement
pub(super) fn may_change_to(g: &Game, id: u32, old: Old, n: PermId) -> bool {
    let Some(q) = item(g, id).map(|it| it.controller) else { return false };
    let to = new_targets_for(g, q, id, None, old);
    to.iter().any(|(_, t)| matches!(t, New::Target(Target::Perm(m)) if *m == n))
}

/// the one target of the spell `id` is changed to `t` (the AI's redirects), wherever the spell records it
pub(crate) fn move_single(g: &mut Game, id: u32, t: Target) {
    retarget(g, id, New::Target(t));
}

pub(super) fn retarget(g: &mut Game, id: u32, new: New) {
    let first = item(g, id).and_then(|it| targets_of(g, it).first().copied());
    if let Some(old) = first {
        retarget_from(g, id, old, new);
    }
}

/// the target `old` of the spell becomes `new`, wherever it is recorded
pub(super) fn retarget_from(g: &mut Game, id: u32, old: Old, new: New) {
    if let (Old::Slot(i), New::Target(t)) = (old, new) {
        return retarget_slot(g, id, i, t);
    }
    let Some(it) = g.stack.iter_mut().find(|x| x.id == id) else { return };
    let c = &mut it.ctx;
    // (a spell that records its only target in a list alone gets it in the single field too)
    let only = old_targets(c).len() == 1;
    for s in &mut c.slots {
        match (old, new) {
            (Old::Perm(o), New::Target(Target::Perm(m))) if s.0 == Some(o) => *s = (Some(m), None),
            (Old::Perm(o), New::Target(Target::Player(q))) if s.0 == Some(o) => *s = (None, Some(q)),
            (Old::Player(o), New::Target(Target::Perm(m))) if s.1 == Some(o) => *s = (Some(m), None),
            (Old::Player(o), New::Target(Target::Player(q))) if s.1 == Some(o) => *s = (None, Some(q)),
            _ => {}
        }
    }
    match (old, new) {
        (Old::Perm(o), New::Target(Target::Perm(m))) => {
            c.perms.iter_mut().filter(|x| **x == o).for_each(|x| *x = m);
            if c.target == Some(o) || (c.target.is_none() && only) {
                c.target = Some(m);
            }
        }
        (Old::Perm(o), New::Target(Target::Player(p))) => {
            c.perms.retain(|&x| x != o);
            if c.target == Some(o) || only {
                (c.target, c.face) = (None, Some(p));
            } else {
                c.faces.push(p);
            }
        }
        (Old::Player(o), New::Target(Target::Player(p))) => {
            c.faces.iter_mut().filter(|x| **x == o).for_each(|x| *x = p);
            if c.face == Some(o) || (c.face.is_none() && only) {
                c.face = Some(p);
            }
        }
        (Old::Player(o), New::Target(Target::Perm(m))) => {
            c.faces.retain(|&x| x != o);
            if c.face == Some(o) || only {
                (c.target, c.face) = (Some(m), None);
            } else {
                c.perms.push(m);
            }
        }
        (Old::Grave(o), New::Grave(x, p)) => {
            if c.rean_target == Some(o) {
                (c.rean_target, c.rean_src) = (Some(x), Some(p));
            }
            c.cards.iter_mut().filter(|y| **y == o).for_each(|y| *y = x);
        }
        (Old::Item(o), New::Item(_) | New::Gone) => {
            // no item has id 0: a counterspell aimed at it resolves with no target
            let n = if let New::Item(n) = new { n } else { 0 };
            if c.counter == Some(o) {
                c.counter = Some(n);
            }
            c.also.iter_mut().filter(|x| **x == o).for_each(|x| *x = n);
        }
        _ => {}
    }
}

/// clause i of the spell `id` is aimed at `t`; the other clauses keep theirs, and the fields card code reads follow
fn retarget_slot(g: &mut Game, id: u32, i: usize, t: Target) {
    let Some(it) = item(g, id) else { return };
    let (caster, card, mut ctx) = (it.controller, it.card, it.ctx.clone());
    let pick = match t {
        Target::Perm(m) => (Some(m), None),
        Target::Player(q) => (None, Some(q)),
    };
    if !card.is_some_and(|c| crate::impls::slotted::change_slot(g, caster, c, &mut ctx, i, pick)) {
        let mut picks = ctx.slots.clone();
        let Some(slot) = picks.get_mut(i) else { return };
        *slot = pick;
        crate::engine::cast::set_targets(&mut ctx, picks);
    }
    if let Some(it) = g.stack.iter_mut().find(|x| x.id == id) {
        it.ctx = ctx;
    }
}

/// a spell that targets cards in "your graveyard": how many it may take at most, and which of holder's they may be
/// (`specs::gy_spec`, a regrowth of the ability language, Faith & Grief)
fn gy_choices(g: &Game, holder: PlayerId, c: CardId) -> Option<(usize, Vec<CardId>)> {
    let name = cname(g, c);
    if let Some((n, max_cmc, pw)) = super::specs::gy_spec(&name) {
        return Some((n, super::specs::gy_cands(g, holder, max_cmc, pw)));
    }
    if name == super::cards::FAITH_AND_GRIEF || name == "Faith & Grief" {
        let kinds = crate::cards::Types::union(crate::cards::Types::ARTIFACT, crate::cards::Types::ENCHANTMENT);
        let gy = g.player(holder).gy.iter().copied();
        return Some((2, gy.filter(|&x| g.db.get(x).types.has(kinds)).collect()));
    }
    // (Pull from the Grave: up to two)
    let n = if name == "Pull from the Grave" { 2 } else { 1 };
    crate::dsl::regrow_cands(g, holder, c).map(|cs| (n, cs))
}

/// The targets of a spell that targets cards in "your graveyard" (`specs::gy_spec`: Victimize, Helping Hand, Rewrite
/// Regrets, Raise Dead), chosen by `q` for `holder`, who now controls the spell or the copy: as it is taken, copied or
/// redirected (CR 115.7, 707.10c). A target q keeps that holder may not have stays, and is illegal as it resolves.
/// `ctx.rean_src` records whose graveyard the targets were chosen in
pub fn own_gy_targets(g: &Game, q: PlayerId, holder: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    let name = cname(g, c);
    let Some((max, legal)) = gy_choices(g, holder, c) else { return Ok(()) };
    let what = if super::specs::gy_spec(&name).is_some() { "creature card" } else { "card" };
    let old = ctx.cards.clone();
    // a copy, or a spell changing hands, never has more targets than it had (CR 707.10c)
    let n = if old.is_empty() && !ctx.announced { max } else { old.len().min(max) };
    let mut chosen: Vec<CardId> = vec![];
    for k in 0..n {
        let had = old.get(k).copied();
        let kept = had.filter(|x| legal.contains(x) && !chosen.contains(x));
        let mut left: Vec<CardId> = legal.iter().copied().filter(|x| !chosen.contains(x) && !old.contains(x)).collect();
        let pick = if crate::human::is_human(g, q) && !left.is_empty() {
            let labels: Vec<String> = left.iter().map(|&x| cname(g, x)).collect();
            let prompt = format!("{name}: return which {what} from your graveyard?");
            let none = had.map_or("no more".into(), |x| format!("keep the target: {}", cname(g, x)));
            choices::choose(g, q, "target", &prompt, &labels, Some(&none), None)?.map(|i| left[i])
        } else if kept.is_none() {
            left.sort_by_key(|&x| std::cmp::Reverse((g.db.get(x).cmc, x.0)));
            left.first().copied()
        } else {
            None
        };
        if let Some(x) = pick.or(kept).or(had) {
            chosen.push(x);
        }
    }
    ctx.cards = chosen;
    ctx.rean_src = Some(holder);
    Ok(())
}

/// "you may choose new targets": q goes through the targets of the spell `id`, keeping or changing each (`skip`: one
/// they have just chosen)
pub(super) fn choose_new_targets(g: &mut Game, q: PlayerId, id: u32, what: &str, skip: Option<Old>) -> Res {
    let olds = item(g, id).map_or_else(Vec::new, |it| targets_of(g, it));
    // (cards in "your graveyard" are asked for together, below)
    let card = item(g, id)
        .and_then(|it| Some((it.controller, crate::impls::faces::cast_as(g, it.card?, &it.ctx), it.ctx.clone())));
    let own_gy = card.as_ref().is_some_and(|x| gy_choices(g, x.0, x.1).is_some());
    for old in olds.into_iter().filter(|&o| Some(o) != skip && !(own_gy && matches!(o, Old::Grave(_)))) {
        let news = new_targets_for(g, q, id, None, old);
        let Some(spell) = item(g, id).map(|it| it.name.clone()).filter(|_| !news.is_empty()) else { continue };
        let was = item(g, id).map_or(old, |it| held(&it.ctx, old));
        let mut labels = vec![format!("keep the target: {}", describe(g, q, was))];
        labels.extend(news.iter().map(|n| n.0.clone()));
        let prompt = format!("{what}: you may choose a new target for {spell}");
        let k = choices::choose_one(g, q, "target", &prompt, &labels)?;
        if k > 0 {
            retarget_from(g, id, old, news[k - 1].1);
            crate::glog!(g, "    {spell} now targets {}", news[k - 1].0);
        }
    }
    if let Some((holder, c, mut ctx)) = card.filter(|_| own_gy) {
        own_gy_targets(g, q, holder, c, &mut ctx)?;
        if let Some(it) = g.stack.iter_mut().find(|x| x.id == id) {
            (it.ctx.cards, it.ctx.rean_src) = (ctx.cards, ctx.rean_src);
        }
    }
    Ok(())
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
    let cost = legal::base_cost(g, q, c);
    let can_mana = mana::card_cost_problem(g, q, c, &cost);
    let alt = legal::spell_alt_label(g, q, c);
    let use_alt = match (&alt, &can_mana) {
        (Some(a), None) => {
            let labels = vec![format!("pay {}", mana::cost_text(cost.generic(), cost.pips())), a.clone()];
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
    } else if let Some(why) = mana::pay_card_from_pool(g, q, c, &cost) {
        return Ok(Err(why));
    }
    let pl = g.player_mut(q);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(Err(format!("{name} left your hand."))) };
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    let Some((owner, imp, what)) = item(g, id).map(|x| (x.controller, x.imp, x.name.clone())) else {
        // what it was aimed at has left the stack: still a cast, which may be countered
        if stack::cast_window(g, q, c, "hand", Ctx::default(), 0.0, vec![])?.is_some() {
            g.player_mut(q).gy.push(c);
        }
        return Ok(Ok(None));
    };
    crate::glog!(g, "  {} casts {name} at {what}", g.player(q).name);
    let aff = if owner == q { vec![] } else { vec![(owner, imp.max(4.0))] };
    let Some((who, _)) = stack::cast_window(g, q, c, "hand", Ctx::default(), imp.max(4.0), aff)? else {
        return Ok(Ok(None));
    };
    g.player_mut(q).gy.push(c);
    Ok(Ok(item(g, id).is_some_and(|x| !x.countered).then_some(who)))
}

/// Hydroelectric Specimen entered under a person: "you may change the target of target instant or sorcery spell with a
/// single target to this creature"
pub fn specimen(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let spells: Vec<u32> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.kind == StackKind::Spell && !it.countered && single_target(g, it))
        .filter(|it| spell_of_item(g, it).is_some_and(|x| g.db.get(x).instant || g.db.get(x).sorcery))
        .map(|it| it.id)
        .filter(|&id| new_targets(g, p, id, None).iter().any(|n| n.1 == New::Target(Target::Perm(m))))
        .collect();
    if spells.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = spells.iter().filter_map(|&id| item(g, id)).map(|it| whose(g, p, it)).collect();
    let prompt = "Hydroelectric Specimen: change which spell's target to it?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("leave them"), None)? else { return Ok(()) };
    let id = spells[k];
    let src = Some(m);
    // the target is named on the stack, so the table can answer
    let what = format!("change the target of {} to the Specimen", labels[k]);
    if !stack::trigger_window(g, p, src, &what, Some(4.0))? {
        return Ok(());
    }
    if g.perm(m).on_bf && g.stack.iter().any(|x| x.id == id && !x.countered) {
        retarget(g, id, New::Target(Target::Perm(m)));
        crate::glog!(g, "    Hydroelectric Specimen: {} now targets the Specimen", labels[k]);
    }
    Ok(())
}

/// Misdirection or Imp's Mischief ("you lose life equal to that spell's mana value" besides), cast by q in response:
/// None, or why not
pub fn misdirection(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let name = cname(g, c);
    let imps = name == IMPS;
    let spells: Vec<u32> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.kind == StackKind::Spell && !it.countered && it.card.is_some() && single_target(g, it))
        .map(|it| it.id)
        .collect();
    if spells.is_empty() {
        return Ok(Some(format!("{name} changes the target of a spell with a single target: there is none.")));
    }
    let Some(id) = pick_spell(g, q, &name, &spells)? else { return Ok(Some("Cancelled.".into())) };
    let spell = item(g, id).map_or_else(String::new, |x| x.name.clone());
    // what Imp's Mischief costs whoever controls it as it resolves
    let mv = item(g, id).and_then(|x| Some(stack::spell_mv(g, x.card?, x.ctx.x))).unwrap_or(0) as i32;
    let lose = |g: &mut Game, who: PlayerId| -> Res {
        if imps {
            lose_life(g, who, mv, Some(who), "other", None)?;
        }
        Ok(())
    };
    // (legal with no other target to move it to: it then does nothing)
    match cast_at(g, q, c, id)? {
        Err(why) => return Ok(Some(why)),
        Ok(None) => return Ok(None),
        Ok(Some(who)) if who != q => {
            retarget_by(g, who, id)?; // taken: its new controller redirects
            lose(g, who)?;
            return Ok(None);
        }
        Ok(Some(_)) => {}
    }
    // the new target, chosen as Misdirection resolves (the spell has one target, so it must change if it can)
    let news = new_targets(g, q, id, Some(c));
    if news.is_empty() {
        // (a legal cast that resolved all the same: not a refusal)
        crate::glog!(g, "    {spell} has no other legal target, so it keeps its own");
        lose(g, q)?;
        return Ok(None);
    }
    let labels: Vec<String> = news.iter().map(|n| n.0.clone()).collect();
    let prompt = format!("{name}: choose a new target for {spell}");
    let k = choices::choose_one(g, q, "target", &prompt, &labels)?;
    crate::glog!(g, "    {spell} now targets {}", news[k].0);
    retarget(g, id, news[k].1);
    lose(g, q)?;
    Ok(None)
}

/// Redirect Lightning ({R}, and pay 5 life or {2}) and Bolt Bend ({3}{R}, less with a creature of power 4): change the
/// target of target spell or ability with a single target, cast by q in response: None, or why not
pub fn bend(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let name = cname(g, c);
    if let Some(why) = super::modes::may_cast(g, q, c) {
        return Ok(Some(why)); // timing and locks
    }
    let items = bend_items(g);
    if items.is_empty() {
        return Ok(Some(format!(
            "{name} changes the target of a spell or ability with a single target: there is none."
        )));
    }
    let Some(id) = pick_spell(g, q, &name, &items)? else { return Ok(Some("Cancelled.".into())) };
    let what = item(g, id).map_or_else(String::new, |x| x.name.clone());
    let mut cost = legal::base_cost(g, q, c);
    let mut life = false;
    if name == REDIRECT_LIGHTNING {
        // the additional cost
        let paying_two = legal::base_cost_with(g, q, c, 2, "");
        let mana_way = mana::card_cost_problem(g, q, c, &paying_two).is_none();
        // (CR 119.4, 119.8: not with a life total that can't change)
        let life_way = crate::engine::mana::can_pay_life(g, q, 5) && mana::card_cost_problem(g, q, c, &cost).is_none();
        life = match (mana_way, life_way) {
            (true, true) => {
                let labels = vec!["pay {2} more".to_string(), "pay 5 life".to_string()];
                let prompt = format!("{name}: the additional cost?");
                let Some(k) = choices::choose(g, q, "choose", &prompt, &labels, Some("cancel"), None)? else {
                    return Ok(Some("Cancelled.".into()));
                };
                k == 1
            }
            (_, way) => way,
        };
        if !life {
            cost = paying_two;
        }
    }
    if let Some(why) = mana::card_cost_problem(g, q, c, &cost) {
        return Ok(Some(format!("Can't cast {name}. {why}")));
    }
    if let Some(why) = mana::pay_card_from_pool(g, q, c, &cost) {
        return Ok(Some(format!("Can't cast {name}. {why}")));
    }
    if life {
        lose_life(g, q, 5, Some(q), "other", None)?;
    }
    let pl = g.player_mut(q);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(Some(format!("{name} left your hand."))) };
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts {name} at {what}", g.player(q).name);
    let Some((who, _)) = stack::cast_window(g, q, c, "hand", Ctx::default(), 4.0, vec![])? else { return Ok(None) };
    g.player_mut(q).gy.push(c);
    if !g.stack.iter().any(|x| x.id == id && !x.countered) {
        return Ok(None);
    }
    if who != q {
        retarget_by(g, who, id)?; // taken: its new controller redirects
        return Ok(None);
    }
    let news = new_targets(g, q, id, None);
    if news.is_empty() {
        crate::glog!(g, "    {what} has no other legal target, so it keeps its own");
        return Ok(None);
    }
    let labels: Vec<String> = news.iter().map(|n| n.0.clone()).collect();
    let prompt = format!("{name}: choose a new target for {what}");
    let k = choices::choose_one(g, q, "target", &prompt, &labels)?;
    crate::glog!(g, "    {what} now targets {}", news[k].0);
    retarget(g, id, news[k].1);
    Ok(None)
}

/// the spells and abilities with a single target (`bend`)
pub(super) fn bend_items(g: &Game) -> Vec<u32> {
    g.stack.iter().rev().filter(|it| !it.countered && single_target(g, it)).map(|it| it.id).collect()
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
        .filter(|it| spell_of_item(g, it).is_some_and(|x| !g.db.get(x).creature))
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
    choose_new_targets(g, q, id, COMMANDEER, None)?; // "you may choose new targets"
    Ok(None)
}
