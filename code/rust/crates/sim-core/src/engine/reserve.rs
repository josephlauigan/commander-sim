//! Mana paid in parts. A plan (a combo line's casts and abilities, a protection spell cast before it, the rituals that
//! make its mana) is checked as one sum and paid one cost at a time: each payment here is picked so that what is still to
//! come can be paid afterwards (CR 601.2g-h: the player chooses which mana abilities to activate).
//!
//! The costs still to come are held in `Game::later` (`keeping`); `mana::pay` asks `choose` which sources to use while
//! there are any. `pay_part` is the same with the rest given, and pays nothing when the rest could not be paid after.
//! The plan is read again at every payment from what is there then, so an answer that changed the board between two parts
//! is taken into account.
//!
//! The search uses the engine's own payment planner (`mana::plan_pay`): first its own pick, then the part of the plan
//! for all the costs together that belongs to this one, then its pick with one or two sources held back. Each candidate
//! is kept only when the rest can be paid from what it leaves, the unused mana of a source floating (CR 500.4).

use crate::cards::Colors;
use crate::engine::cost::{Cost, Paid};
use crate::engine::mana::{self, Source, Unit};
use crate::engine::pool::{Keep, Key, Kind};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

/// one cost of a plan still to be paid, in the order it will be paid
#[derive(Clone, Debug, PartialEq)]
pub enum Later {
    /// a spell (`card`) or an ability or another cost (None): the final generic mana and symbols
    Cost { card: Option<CardId>, generic: u32, pips: String, convoke: bool },
    /// mana that will be added to the pool by then (a ritual that resolves between two payments)
    Gain(Vec<(Kind, u32)>),
}

impl Later {
    /// the cost of casting spell `c`
    pub fn spell(c: CardId, cost: &Cost) -> Later {
        Later::Cost { card: Some(c), generic: cost.generic(), pips: cost.pips().to_string(), convoke: false }
    }

    /// the mana of an ability, or of another cost that is no spell
    pub fn ability(generic: u32, pips: &str) -> Later {
        Later::Cost { card: None, generic, pips: pips.to_string(), convoke: false }
    }

    fn card(&self) -> Option<CardId> {
        match self {
            Later::Cost { card, .. } => *card,
            Later::Gain(_) => None,
        }
    }
}

/// which sources pay the current cost: how much of each unit, the coloured symbols it pays, and the colours of its
/// leftover that the rest of the plan needs
pub(crate) struct Choice {
    pub used: Vec<u32>,
    pub col: Vec<String>,
    pub keep: Vec<Colors>,
}

impl Choice {
    fn plain(used: Vec<u32>, col: Vec<String>, keep: Colors) -> Choice {
        let n = used.len();
        Choice { used, col, keep: vec![keep; n] }
    }
}

/// the most runs of the payment planner one search makes (a plan that can't be paid is given up after this many)
const BUDGET: u32 = 4000;

/// what a source is used up by: a permanent or card is used once; Treasures and floating mana are counted
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ident {
    Land(PermId),
    Perm(PermId),
    SacLand(PermId),
    Card(CardId),
    Helper(PermId),
    Treasure,
    Pool(Key),
}

fn ident(src: Source) -> Ident {
    match src {
        Source::Land(l) | Source::RestrLand(l) => Ident::Land(l),
        Source::Perm(m) | Source::Scion(m) | Source::Priest(m, _) => Ident::Perm(m),
        Source::SacLand(l) => Ident::SacLand(l),
        Source::HandCard(c) => Ident::Card(c),
        Source::Quirion(q, _) | Source::Symbiote(q, ..) => Ident::Helper(q),
        Source::Treasure => Ident::Treasure,
        Source::Pool(k) => Ident::Pool(k),
    }
}

fn floats(u: &mut Vec<Unit>, ident: Colors, key: Key, n: u32) {
    u.extend((0..n.min(1000)).map(|_| Unit::free(Source::Pool(key), key.kind.cols(ident), 1)));
}

struct Search<'a> {
    g: &'a Game,
    p: PlayerId,
    budget: u32,
}

impl Search<'_> {
    fn plan(&mut self, u: &[Unit], generic: u32, pips: &str) -> Option<(Vec<u32>, Vec<String>)> {
        if self.budget == 0 {
            return None;
        }
        self.budget -= 1;
        mana::plan_pay(self.g, u, generic, pips)
    }

    /// what the sources of the later costs are once `ch` has been paid from `u`: the used ones are gone, and what a
    /// source made beyond the payment floats for the costs that mana may pay for
    fn after(&self, u: &[Unit], ch: &Choice, parts: &[Later], lists: &[Vec<Unit>]) -> Vec<Vec<Unit>> {
        let colors = self.g.player(self.p).ident;
        let mut out = lists.to_vec();
        for (part, list) in parts.iter().zip(out.iter_mut()) {
            for (i, w) in u.iter().enumerate() {
                if ch.used[i] == 0 {
                    continue;
                }
                let id = ident(w.src);
                if matches!(id, Ident::Treasure | Ident::Pool(_)) {
                    if let Some(k) = list.iter().position(|x| ident(x.src) == id) {
                        list.remove(k);
                    }
                } else {
                    list.retain(|x| ident(x.src) != id);
                }
            }
            for i in 0..u.len() {
                for (key, n) in mana::leftover_floats(self.g, self.p, u, &ch.used, i, &ch.col[i], ch.keep[i]) {
                    if mana::restr_ok_for(self.g, self.p, part.card(), key.restr) {
                        floats(list, colors, key, n);
                    }
                }
            }
        }
        out
    }

    /// can `parts` be paid one after another from `lists` (the sources of each)? The payment of the first
    fn solve(&mut self, parts: &[Later], lists: &[Vec<Unit>]) -> Option<Choice> {
        let Some(first) = parts.first() else { return Some(Choice::plain(vec![], vec![], Colors::NONE)) };
        let (generic, pips) = match first {
            Later::Gain(made) => {
                let colors = self.g.player(self.p).ident;
                let mut rest = lists[1..].to_vec();
                for list in &mut rest {
                    for &(kind, n) in made {
                        floats(list, colors, Key { restr: Default::default(), kind, keep: Keep::Step }, n);
                    }
                }
                return self.solve(&parts[1..], &rest);
            }
            Later::Cost { generic, pips, .. } => (*generic, pips.as_str()),
        };
        let u = &lists[0];
        let default = self.plan(u, generic, pips);
        if parts.len() == 1 {
            return default.map(|(used, col)| Choice::plain(used, col, Colors::NONE));
        }
        let later: String = parts[1..]
            .iter()
            .filter_map(|x| match x {
                Later::Cost { pips, .. } => Some(pips.as_str()),
                Later::Gain(_) => None,
            })
            .collect();
        let later = Colors::from_letters(&later.replace('C', ""));
        let mut used_somewhere = vec![false; u.len()];
        if let Some((used, col)) = default {
            used.iter().enumerate().for_each(|(i, &n)| used_somewhere[i] |= n > 0);
            if let Some(ch) = self.check(u, Choice::plain(used, col, later), parts, lists) {
                return Some(ch);
            }
        }
        if let Some(split) = self.split(parts, u) {
            split.used.iter().enumerate().for_each(|(i, &n)| used_somewhere[i] |= n > 0);
            if let Some(ch) = self.check(u, split, parts, lists) {
                return Some(ch);
            }
        }
        // one source held back, then two (of those the picks so far wanted; identical sources are tried once)
        for size in 1..3 {
            let held: Vec<usize> =
                (0..u.len()).filter(|&i| used_somewhere[i] && !u[..i].iter().any(|x| *x == u[i])).collect();
            for (a, &i) in held.iter().enumerate() {
                let seconds: &[usize] = if size == 1 { &held[a..a + 1] } else { &held[a + 1..] };
                for &j in seconds {
                    if self.budget == 0 {
                        return None;
                    }
                    let mut kept = u.clone();
                    kept[i].amt = 0;
                    kept[j].amt = 0;
                    if let Some((used, col)) = self.plan(&kept, generic, pips) {
                        used.iter().enumerate().for_each(|(i, &n)| used_somewhere[i] |= n > 0);
                        if let Some(ch) = self.check(u, Choice::plain(used, col, later), parts, lists) {
                            return Some(ch);
                        }
                    }
                }
            }
        }
        None
    }

    fn check(&mut self, u: &[Unit], ch: Choice, parts: &[Later], lists: &[Vec<Unit>]) -> Option<Choice> {
        let rest = self.after(u, &ch, &parts[1..], &lists[1..]);
        self.solve(&parts[1..], &rest).map(|_| ch)
    }

    /// this cost's share of one plan for all the costs together
    fn split(&mut self, parts: &[Later], u: &[Unit]) -> Option<Choice> {
        let colors = self.g.player(self.p).ident;
        let (mut sum, mut all) = (0, String::new());
        let mut whole = u.to_vec();
        for part in parts {
            match part {
                Later::Cost { generic, pips, .. } => {
                    sum += generic;
                    all.push_str(pips);
                }
                Later::Gain(made) => {
                    for &(kind, n) in made {
                        floats(&mut whole, colors, Key { restr: Default::default(), kind, keep: Keep::Step }, n);
                    }
                }
            }
        }
        let Some(Later::Cost { generic, pips, .. }) = parts.first() else { return None };
        let (used, mut col) = self.plan(&whole, sum, &all)?;
        let mut free: Vec<u32> = used.iter().zip(&col).map(|(&n, c)| n - c.chars().count() as u32).collect();
        let mut take = vec![0; u.len()];
        let mut mine = vec![String::new(); u.len()];
        for c in pips.chars() {
            let i = (0..u.len()).find(|&i| col[i].contains(c))?;
            col[i] = col[i].replacen(c, "", 1);
            take[i] += 1;
            mine[i].push(c);
        }
        let mut need = *generic;
        // first what the whole plan paid generic mana with, then what it did not use
        for i in 0..u.len() {
            let n = free[i].min(need);
            (take[i], free[i], need) = (take[i] + n, free[i] - n, need - n);
        }
        for i in 0..u.len() {
            let n = u[i].amt.saturating_sub(used[i]).min(need);
            (take[i], need) = (take[i] + n, need - n);
        }
        for i in 0..u.len() {
            // (a symbol the later costs no longer need from this source)
            while need > 0 && !col[i].is_empty() {
                col[i].pop();
                (take[i], need) = (take[i] + 1, need - 1);
            }
        }
        if need > 0 {
            return None;
        }
        let keep = (0..u.len()).map(|i| Colors::from_letters(&col[i].replace('C', ""))).collect();
        Some(Choice { used: take, col: mine, keep })
    }
}

/// what a payment leaves alone because another cost of the same cast takes it: cards in hand, permanents, Treasures
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub cards: Vec<CardId>,
    pub perms: Vec<PermId>,
    pub treasures: u32,
}

/// runs `f` with `held` kept out of p's mana, besides what is held already
pub fn holding<R>(g: &mut Game, p: PlayerId, mut held: Held, f: impl FnOnce(&mut Game) -> R) -> R {
    if held == Held::default() {
        return f(g);
    }
    if let Some(h) = g.held.as_deref().filter(|h| h.0 == p) {
        held.cards.extend_from_slice(&h.1.cards);
        held.perms.extend_from_slice(&h.1.perms);
        held.treasures += h.1.treasures;
    }
    let prev = g.held.replace(Box::new((p, held)));
    let r = f(g);
    g.held = prev;
    r
}

/// What p's mana must leave alone so that, once `cost` for `c` is paid, what `left` asks still holds (the cast's other
/// cost can still be paid). Nothing is held when it holds anyway; else one source that the cost could do without. None:
/// the mana cannot be paid with what the other cost takes left over, and the spell is not cast
pub fn hold_for(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    cost: &Cost,
    convoke: bool,
    left: impl Fn(&mut Game) -> Res<bool>,
) -> Res<Option<Held>> {
    let mut ways = vec![Held::default()];
    for w in mana::units_for(g, p, Some(c), convoke) {
        match w.src {
            Source::HandCard(x) => ways.push(Held { cards: vec![x], ..Held::default() }),
            Source::Perm(m) | Source::Scion(m) => ways.push(Held { perms: vec![m], ..Held::default() }),
            _ => {}
        }
    }
    if g.player(p).live_treasures() > 0 {
        ways.push(Held { treasures: 1, ..Held::default() });
    }
    for held in ways {
        let ok = holding(g, p, held.clone(), |g| -> Res<bool> {
            if !mana::can_pay_spell(g, p, c, cost, convoke) {
                return Ok(false);
            }
            let mut after = g.clone();
            after.log = None;
            Ok(mana::pay_spell(&mut after, p, c, cost, convoke)?.ok() && left(&mut after)?)
        })?;
        if ok {
            return Ok(Some(held));
        }
    }
    Ok(None)
}

/// What p's mana must leave alone while it pays an ability, so that what the rest of the cost takes (a permanent it
/// sacrifices, a card it discards) is still there once it is paid (CR 602.2b, 601.2g-h). Nothing when the planner's own
/// pick leaves it (a creature may be tapped for mana and sacrificed after); else all of `takes`; else one source the
/// mana can do without. `left` is what must hold after the payment. None: every way of paying takes it
pub fn hold_taken(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    takes: Held,
    left: impl Fn(&Game) -> bool,
) -> Res<Option<Held>> {
    if generic == 0 && pips.is_empty() {
        return Ok(Some(Held::default()));
    }
    let mut ways = vec![Held::default()];
    if takes != Held::default() {
        ways.push(takes);
    }
    for w in mana::units_for(g, p, None, false) {
        match w.src {
            Source::HandCard(x) => ways.push(Held { cards: vec![x], ..Held::default() }),
            Source::Perm(m)
            | Source::Scion(m)
            | Source::Priest(_, crate::impls::mikaeus_cards::Sac::Perm(m))
            | Source::SacLand(m) => ways.push(Held { perms: vec![m], ..Held::default() }),
            _ => {}
        }
    }
    for held in ways {
        let ok = holding(g, p, held.clone(), |g| -> Res<bool> {
            if !mana::can_pay(g, p, generic, pips, false) {
                return Ok(false);
            }
            let mut after = g.clone();
            after.log = None;
            Ok(mana::pay(&mut after, p, generic, pips, false)?.ok() && left(&after))
        })?;
        if ok {
            return Ok(Some(held));
        }
    }
    Ok(None)
}

/// is there a way to pay {generic} + `pips` that leaves `perms` to be sacrificed?
pub fn can_pay_sparing(g: &mut Game, p: PlayerId, generic: u32, pips: &str, perms: &[PermId]) -> Res<bool> {
    let takes = Held { perms: perms.to_vec(), ..Held::default() };
    if holding(g, p, takes.clone(), |g| mana::can_pay(g, p, generic, pips, false)) {
        return Ok(true);
    }
    Ok(hold_taken(g, p, generic, pips, takes, |g| perms.iter().all(|&m| g.perm(m).on_bf))?.is_some())
}

/// pays the mana of an ability that taps `perms` as part of its cost ({T}): none of them pays it (CR 602.2b, 601.2g-h).
/// False, nothing paid, when the rest can't
pub fn pay_tapping(g: &mut Game, p: PlayerId, perms: &[PermId], generic: u32, pips: &str) -> Res<bool> {
    let held = Held { perms: perms.to_vec(), ..Held::default() };
    Ok(holding(g, p, held, |g| mana::pay(g, p, generic, pips, false))?.ok())
}

/// pays an ability's mana and leaves what `takes` names (`hold_taken`); false, nothing paid, when it cannot be both
pub fn pay_taking(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    takes: Held,
    left: impl Fn(&Game) -> bool,
) -> Res<bool> {
    let Some(held) = hold_taken(g, p, generic, pips, takes, left)? else { return Ok(false) };
    Ok(holding(g, p, held, |g| mana::pay(g, p, generic, pips, false))?.ok())
}

/// the mana of an ability that then sacrifices `perms`: what is sacrificed is not used up by paying it
pub fn pay_sparing(g: &mut Game, p: PlayerId, generic: u32, pips: &str, perms: &[PermId]) -> Res<bool> {
    let takes = Held { perms: perms.to_vec(), ..Held::default() };
    pay_taking(g, p, generic, pips, takes, |g| perms.iter().all(|&m| g.perm(m).on_bf))
}

/// the mana of an ability that then discards `cards`: a card exiled for mana is not one of them
pub fn pay_keeping_cards(g: &mut Game, p: PlayerId, generic: u32, pips: &str, cards: &[CardId]) -> Res<bool> {
    let takes = Held { cards: cards.to_vec(), ..Held::default() };
    pay_taking(g, p, generic, pips, takes, |g| cards.iter().all(|c| g.player(p).hand.contains(c)))
}

/// the mana of an ability that then discards a card of the player's choice: one is left to discard
pub fn pay_leaving_a_card(g: &mut Game, p: PlayerId, generic: u32, pips: &str) -> Res<bool> {
    pay_taking(g, p, generic, pips, Held::default(), |g| crate::engine::values::hand_count(g, p) > 0)
}

/// the sources of each cost of a plan: what may pay for it, without the cards the plan casts (a Spirit Guide that is
/// cast later is not exiled for mana now). `first` is the sources of the first, already read
fn sources(g: &Game, p: PlayerId, parts: &[Later], first: Option<Vec<Unit>>) -> Vec<Vec<Unit>> {
    let cards: Vec<CardId> = parts.iter().filter_map(Later::card).collect();
    let mut first = first;
    parts
        .iter()
        .map(|part| {
            let Later::Cost { card, convoke, .. } = part else { return vec![] };
            let mut u = first.take().unwrap_or_else(|| mana::units_for(g, p, *card, *convoke));
            u.retain(|w| !matches!(w.src, Source::HandCard(c) if cards.contains(&c)));
            u
        })
        .collect()
}

/// can `parts` be paid, one after another, from what p has now?
pub fn payable(g: &Game, p: PlayerId, parts: &[Later]) -> bool {
    if crate::human::is_human(g, p) {
        let (mut gn, mut pips) = (0, String::new());
        for part in parts {
            if let Later::Cost { generic, pips: x, .. } = part {
                gn += generic;
                pips.push_str(x);
            }
        }
        return mana::can_pay(g, p, gn, &pips, false);
    }
    let lists = sources(g, p, parts, None);
    Search { g, p, budget: BUDGET }.solve(parts, &lists).is_some()
}

/// whether p can pay an optional {generic} (a tax an opponent's permanent asks for) and still pay what is held for later
/// (`keeping`). True when nothing is held, or what is held can't be paid anyway
pub fn spares(g: &Game, p: PlayerId, generic: u32) -> bool {
    let Some((_, rest)) = g.later.as_deref().filter(|x| x.0 == p && !x.1.is_empty()) else { return true };
    if !payable(g, p, rest) {
        return true;
    }
    let parts: Vec<Later> = std::iter::once(Later::ability(generic, "")).chain(rest.iter().cloned()).collect();
    payable(g, p, &parts)
}

/// which sources of `u` pay {generic} + `pips` now so that what `Game::later` holds for p can still be paid. None: no
/// such payment (or nothing is held): the planner's own pick is made
pub(crate) fn choose(g: &Game, p: PlayerId, u: &[Unit], generic: u32, pips: &str, convoke: bool) -> Option<Choice> {
    let rest = &g.later.as_ref().filter(|x| x.0 == p && !x.1.is_empty())?.1;
    let now = Later::Cost { card: mana::paying(g), generic, pips: pips.to_string(), convoke };
    let parts: Vec<Later> = std::iter::once(now).chain(rest.iter().cloned()).collect();
    let lists = sources(g, p, &parts, Some(u.to_vec()));
    // (the first list was read without the later cards' Spirit Guides: its indices are those of `u`)
    let mut found = Search { g, p, budget: BUDGET }.solve(&parts, &lists);
    // the whole plan is not payable (a later cost counts on mana not made yet): as much of its start as is
    for n in (2..parts.len()).rev() {
        if found.is_some() {
            break;
        }
        found = Search { g, p, budget: BUDGET }.solve(&parts[..n], &lists[..n]);
    }
    let mut ch = found?;
    let mut it = 0;
    let (mut used, mut col, mut keep) = (vec![0; u.len()], vec![String::new(); u.len()], vec![Colors::NONE; u.len()]);
    for (i, w) in u.iter().enumerate() {
        if lists[0].get(it) == Some(w) {
            used[i] = ch.used[it];
            col[i] = std::mem::take(&mut ch.col[it]);
            keep[i] = ch.keep[it];
            it += 1;
        }
    }
    Some(Choice { used, col, keep })
}

/// run `f` with `rest` held for p: every payment p makes in it keeps `rest` payable where it can. What was held before
/// is still to be paid after `rest`
pub fn keeping<T>(g: &mut Game, p: PlayerId, rest: Vec<Later>, f: impl FnOnce(&mut Game) -> T) -> T {
    let prev = g.later.take();
    let mut held = rest;
    if let Some(prev) = &prev
        && prev.0 == p
    {
        held.extend(prev.1.iter().cloned());
    }
    g.later = Some(Box::new((p, held)));
    let out = f(g);
    g.later = prev;
    out
}

/// Pay `now`, one cost of a plan whose later costs are `rest`: a payment after which the rest can still be paid. Nothing
/// is paid when there is none.
pub fn pay_part(g: &mut Game, p: PlayerId, now: &Later, rest: &[Later]) -> Res<Paid> {
    let Later::Cost { card, generic, pips, convoke } = now else { return Ok(Paid(true)) };
    let parts: Vec<Later> = std::iter::once(now.clone()).chain(rest.iter().cloned()).collect();
    if !payable(g, p, &parts) {
        return Ok(Paid(false));
    }
    keeping(g, p, rest.to_vec(), |g| match card {
        Some(c) => mana::pay_spell(g, p, *c, &Cost::new(*generic, pips.clone()), *convoke),
        None => mana::pay(g, p, *generic, pips, *convoke),
    })
}

/// What is held while ritual `r` is cast toward the plan `rest`: the mana it makes, then as many of the rituals `more`
/// (cast after it, in this order) as `rest` needs, each with its mana, then `rest`. Its own payment is to leave all of
/// that payable.
pub fn ritual_rest(g: &Game, p: PlayerId, r: CardId, more: &[CardId], rest: &[Later]) -> Vec<Later> {
    let gain = |c: CardId| mana::ritual_mana(g, p, c).map(Later::Gain);
    let own = Later::spell(r, &mana::cost_of(g, p, r));
    let mut head: Vec<Later> = gain(r).into_iter().collect();
    for n in 0..=more.len() {
        let mut held = head.clone();
        held.extend(rest.iter().cloned());
        let all: Vec<Later> = std::iter::once(own.clone()).chain(held.iter().cloned()).collect();
        if n == more.len() || payable(g, p, &all) {
            return held;
        }
        head.push(Later::spell(more[n], &mana::cost_of(g, p, more[n])));
        head.extend(gain(more[n]));
    }
    rest.to_vec()
}
