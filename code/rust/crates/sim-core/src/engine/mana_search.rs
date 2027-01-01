//! Every way to pay a cost (`exact`), for when the quick plan (`mana::plan_pay`) fails or loses life, and the most
//! mana the life total allows (`most`).
//!
//! A payment is a number of mana and a set of pips for each unit: a unit is tapped once, for one of its abilities
//! (`mana::cheapest` says which, and what it costs). `exact` places the coloured pips one at a time on every unit that
//! can take them (units alike in all that matters are tried once, and equal pips in one order), then pays the generic
//! mana with what costs no life, buying the rest at the least life (`Spare`). It keeps the plan that uses up the
//! fewest last resorts (Treasures and other sacrifices) and then loses the least life, or the other way round where
//! that leaves the payer at low life (`cost_key`); among equals the first one met, with units taken in the order the
//! quick plan prefers them, so the answer does not depend on the order the lands came in.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::engine::mana::*;
use crate::ids::PlayerId;
use crate::state::Game;

/// The most placements one search tries. Past it, the best payment found so far stands (none: the cost is refused).
pub const NODE_LIMIT: u32 = 200_000;

// The limits of `engine::reserve` (mana paid in parts): counted, never timed, so that a game is reproducible. At any of
// them the planner's own answer stands

/// the most runs of the payment planner one search makes
pub(crate) const BUDGET: u32 = 4000;
/// the most ways of giving the mana of one cost to the sources that one search looks at
pub(crate) const WAYS: u32 = 20_000;
/// the most steps of work one question takes: a payment planned or a way looked at is one, a copy of the game made to
/// read a position is `COPY_STEPS`
pub(crate) const STEPS: u32 = 10_000;
/// the most steps all the questions of one line's trial take together
pub(crate) const TRIAL_STEPS: u32 = 40_000;
pub(crate) const COPY_STEPS: u32 = 25;
/// the most search nodes (`nodes_visited`) the planner's runs for one question take
pub(crate) const QUESTION_NODES: u64 = 2 * NODE_LIMIT as u64;
/// the most costs (and ways of one cost) nested: recursion must fit even the default test-thread stack
pub(crate) const MAX_DEPTH: usize = 32;
/// the most taps ahead one search looks at, and the most of them in a row
pub(crate) const AHEAD_TRIES: u32 = 200;
pub(crate) const AHEAD_DEPTH: usize = 3;

/// searches made, and searches cut off at `NODE_LIMIT` (for tests and reports; no game reads them)
pub static SEARCHES: AtomicU64 = AtomicU64::new(0);
pub static LIMIT_HITS: AtomicU64 = AtomicU64::new(0);
thread_local! {
    /// search nodes visited on this thread, ever: a caller that plans again and again bounds its work by it
    pub(crate) static NODES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// `NODES` of this thread: what searching has cost, whatever the machine (for tests; no game reads it)
pub fn nodes_visited() -> u64 {
    NODES.with(std::cell::Cell::get)
}

/// the most mana a tap of unit w can make, by either ability
fn most_of(w: &Unit) -> u32 {
    w.amt.max(w.lent_n)
}

/// the most mana of the pip colours in `set` (bits in `PIPS` order) one tap of w makes
pub(crate) fn toward(g: &Game, w: &Unit, set: u8) -> u32 {
    let in_set = |k: usize| set & (1 << k) != 0;
    // the mana that pays another source's activation cost (bit 6): any mana of a source that needs none itself
    if in_set(6) && seeds(g, w) {
        return most_of(w);
    }
    let fixed: u32 = (0..5).filter(|&k| in_set(k)).map(|k| u32::from(w.extra.col[k])).sum();
    let mut best = 0;
    for second in [false, true] {
        let Some((cols, cap, shape)) = ability(w, second) else { continue };
        let base = cap.saturating_sub(w.extra.total());
        if cap == 0 {
            continue;
        }
        let same = u32::from(w.extra.same);
        let mut made = 0;
        if base > 0 {
            if in_set(5) && fits(g, w, second, 1, counts("C")) {
                made = if matches!(shape, Shape::OrC { .. }) { 2 + same } else { base + same };
            }
            let want = (0..5).filter(|&k| in_set(k) && cols.has(PIPS[k])).count() as u32;
            if want > 0 {
                let colours = match shape {
                    Shape::Each | Shape::OrC { each: true } => {
                        let sets = base / cols.count().max(1);
                        want * sets + (base - sets * cols.count()) + same
                    }
                    _ => base + same,
                };
                made = made.max(colours);
            }
        }
        best = best.max((made + fixed).min(cap));
    }
    best
}

/// Could the units pay this at all, life and what one tap makes together aside? Necessary, and cheap: mana enough in
/// all, and for every set of the colours asked, mana enough that can be one of them
pub(crate) fn possible(g: &Game, u: &[Unit], generic: u32, pips: &str) -> bool {
    let need = counts(pips);
    let total = u64::from(generic) + pips.chars().count() as u64;
    if u.iter().map(|w| u64::from(most_of(w))).sum::<u64>() < total {
        return false;
    }
    let asked: u8 = (0..7).filter(|&k| need[k] > 0).fold(0, |a, k| a | (1 << k));
    let mut set = asked;
    while set > 0 {
        let pips_in: u64 = (0..7).filter(|&k| set & (1 << k) != 0).map(|k| u64::from(need[k])).sum();
        let mut have = 0;
        for w in u {
            have += u64::from(toward(g, w, set));
            if have >= pips_in {
                break;
            }
        }
        if have < pips_in {
            return false;
        }
        set = (set - 1) & asked;
    }
    true
}

/// some mana of one tap: what the unit itself makes and, with its land's Auras, all of it
#[derive(Clone, Copy, Default)]
struct Level {
    own: u32,
    all: u32,
}

/// what is left of one unit for generic mana: `free` costs nothing more in life, and each of `buy` is a larger tap at a
/// price, of which one at most is taken
struct Spare {
    unit: usize,
    free: Level,
    buy: Vec<(Price, Level)>,
    /// a last resort not tapped yet: taking even its free mana uses it up
    last: bool,
}

/// a price, and of which spare units which tap it buys
type Bought = (Price, Vec<(usize, Level)>);

/// the best buy so far: what it costs, the last resorts it uses up, its price, and the taps
type Best = (CostKey, usize, Price, Vec<(usize, Level)>);

/// the generic mana paid: the price, the taps bought, and the last resorts used up
struct Generic {
    price: Price,
    bought: Vec<(usize, Level)>,
    lasts: Vec<usize>,
}

struct Search<'a> {
    g: &'a Game,
    u: &'a [Unit],
    who: Option<PlayerId>,
    host: Vec<Option<usize>>,
    /// a creature's other unit (`rivals`)
    rival: Vec<Option<usize>>,
    /// units in the order they are tried, and which of them are alike
    order: Vec<usize>,
    class: Vec<usize>,
    pips: Vec<char>,
    generic: u32,
    used: Vec<u32>,
    col: Vec<String>,
    price: Vec<Price>,
    total: Price,
    /// last resorts the pips have used up
    lr: u32,
    /// mana the units can still give
    room_left: u64,
    best: Option<Plan>,
    /// no payment can be better than this (`cost_key`)
    floor: CostKey,
    /// any payment will do
    first_only: bool,
    nodes: u32,
}

/// The order units are tried in: the quick plan's preferences, then everything that tells two units apart
fn rank(g: &Game, w: &Unit, pool_first: bool) -> Vec<i64> {
    let bits = |c: crate::cards::Colors| (0..5).fold(0i64, |a, k| a | (i64::from(c.has(PIPS[k])) << k));
    let (kind, restr) = match w.src {
        Source::Land(_) => (0, 0),
        Source::RestrLand(_) => (1, 0),
        Source::Perm(_) => (2, 0),
        Source::Treasure => (3, 0),
        Source::Pool(k) => (4, i64::from(k.restr != crate::engine::pool::Restr::None)),
        Source::Scion(_) => (5, 0),
        Source::HandCard(_) => (6, 0),
        Source::Quirion(..) => (7, 0),
        Source::Symbiote(..) => (8, 0),
        Source::SacLand(_) => (9, 0),
        Source::Priest(..) => (10, 0),
        Source::LandAura(_) => (11, 0),
    };
    let shape = match w.shape {
        Shape::Free => 0,
        Shape::One => 1,
        Shape::Each => 2,
        Shape::OrC { each: false } => 3,
        Shape::OrC { each: true } => 4,
        Shape::Lent => 5,
        Shape::Filter => 6,
        Shape::Convoke => 7,
    };
    let granted = matches!(w.src, Source::Land(l) if exigent_grant(g, l));
    let mut k = vec![i64::from(!pool_first || kind != 4), -restr, i64::from(w.last)];
    if let Some(a) = w.act {
        k.extend([i64::from(a.generic), bits(a.cols), i64::from(a.amt), bits(a.hybrid)]);
        k.extend(a.pips.iter().chain(&a.per).map(|&n| i64::from(n)));
    }
    // what a tap for one mana of each pip costs, and for all its mana as generic
    let cost = |n: u32, col: &str| cheapest(g, w, n, col).map_or(-1, |x| i64::from(x.0.loss));
    k.push(cost(most_of(w), ""));
    k.push(i64::from(unit_attack(g, w)));
    k.push(i64::from(bits(w.colours()).count_ones()));
    k.extend(["W", "U", "B", "R", "G", "C"].iter().map(|c| cost(1, c)));
    k.extend([bits(w.cols), bits(w.lent), i64::from(w.amt), i64::from(w.lent_n), shape, kind, i64::from(granted)]);
    k.extend(w.extra.col.iter().map(|&n| i64::from(n)));
    k.push(i64::from(w.extra.same));
    k
}

impl<'a> Search<'a> {
    fn new(g: &'a Game, u: &'a [Unit], generic: u32, pips: &str, pool_first: bool) -> Search<'a> {
        let auras = u.iter().any(|w| matches!(w.src, Source::LandAura(_)));
        let host = if auras { hosts(g, u) } else { vec![None; u.len()] };
        let ranks: Vec<Vec<i64>> = u.iter().map(|w| rank(g, w, pool_first)).collect();
        let mut order: Vec<usize> = (0..u.len()).collect();
        order.sort_by(|&a, &b| ranks[a].cmp(&ranks[b])); // stable
        let mut class: Vec<usize> = (0..u.len()).collect();
        let rival = rivals(u);
        let rivalled = |i: usize| rival.get(i).copied().flatten().is_some();
        let tied = |i: usize| host[i].is_some() || host.contains(&Some(i));
        for w in order.windows(2) {
            let (a, b) = (w[0], w[1]);
            if ranks[a] == ranks[b] && !tied(a) && !tied(b) && rivalled(a) == rivalled(b) {
                class[b] = class[a];
            }
        }
        // the colour fewest units can make first; equal pips side by side
        let can = |c: char| {
            let Some(k) = PIPS.iter().position(|&x| x == c.to_ascii_uppercase()) else { return u32::MAX };
            let set = 1 << k;
            u.iter().filter(|w| toward(g, w, set) > 0).map(most_of).sum::<u32>()
        };
        let mut pips: Vec<char> = pips.chars().collect();
        pips.sort_by_cached_key(|&c| (can(c), c));
        let n = u.len();
        Search {
            g,
            u,
            who: u.iter().find_map(|w| payer(g, w.src)),
            host,
            rival,
            order,
            class,
            pips,
            generic,
            used: vec![0; n],
            col: vec![String::new(); n],
            price: vec![Price::default(); n],
            total: Price::default(),
            lr: 0,
            room_left: u.iter().map(|w| u64::from(most_of(w))).sum(),
            best: None,
            floor: CostKey::default(),
            first_only: false,
            nodes: 0,
        }
    }

    fn ok(&self, c: Price) -> bool {
        self.who.is_none_or(|p| within(self.g, p, c))
    }

    /// the abilities of unit i that can still make its pips: the most mana of one of them
    fn cap(&self, i: usize) -> u32 {
        let w = &self.u[i];
        if self.used[i] == 0 {
            return most_of(w);
        }
        let r = counts(&self.col[i]);
        [false, true]
            .into_iter()
            .filter_map(|s| ability(w, s).filter(|a| fits(self.g, w, s, a.1, r)).map(|a| a.1))
            .max()
            .unwrap_or(self.used[i])
    }

    fn room(&self, i: usize) -> u64 {
        u64::from(self.cap(i).saturating_sub(self.used[i]))
    }

    fn key(&self, lr: u32, c: Price) -> CostKey {
        cost_key(self.g, self.who, lr, c)
    }

    /// is a payment with `lr` last resorts and this price better than the best so far?
    fn better(&self, lr: u32, c: Price) -> bool {
        self.best.as_ref().is_none_or(|b| self.key(lr, c) < self.key(b.lr, b.price))
    }

    fn done(&self) -> bool {
        self.nodes >= NODE_LIMIT
            || self.best.as_ref().is_some_and(|b| self.first_only || self.key(b.lr, b.price) <= self.floor)
    }

    fn place(&mut self, j: usize, start: usize) {
        if self.done() {
            return;
        }
        self.nodes += 1;
        NODES.with(|n| n.set(n.get() + 1));
        if j == self.pips.len() {
            self.finish();
            return;
        }
        if self.room_left < (self.pips.len() - j) as u64 + u64::from(self.generic) {
            return;
        }
        let c = self.pips[j];
        let next_same = self.pips.get(j + 1) == Some(&c);
        // (the classes of untapped units tried at this pip, as bits; past 128 classes, a list)
        let (mut tried, mut more): (u128, Vec<usize>) = (0, vec![]);
        for pos in start..self.order.len() {
            let i = self.order[pos];
            // (before the class is marked as tried: another of it may still be free)
            if rival_used(&self.rival, &self.used, i) {
                continue;
            }
            if self.used[i] == 0 {
                let k = self.class[i];
                if if k < 128 { tried & (1 << k) != 0 } else { more.contains(&k) } {
                    continue;
                }
                if k < 128 {
                    tried |= 1 << k;
                } else {
                    more.push(k);
                }
                // (a unit alike that is tapped already and takes this pip at no more cost: two such units are
                // interchangeable, so the pip moved to the tapped one costs nothing and leaves this one free)
                // (not between activated ones: which of them a pip pays for decides the order they can be activated in)
                if self.u[i].shape != Shape::Filter
                    && self.order[start..pos].iter().any(|&k| {
                        self.class[k] == self.class[i] && self.used[k] > 0 && {
                            self.col[k].push(c);
                            let at = cheapest(self.g, &self.u[k], self.used[k] + 1, &self.col[k]);
                            self.col[k].pop();
                            at.is_some_and(|x| x.0 == self.price[k])
                        }
                    })
                {
                    continue;
                }
            }
            // (the pip is put on the unit's own list and taken off again: no copy for each node)
            self.col[i].push(c);
            let Some((price, _)) = cheapest(self.g, &self.u[i], self.used[i] + 1, &self.col[i]) else {
                self.col[i].pop();
                continue;
            };
            self.col[i].pop();
            let total = self.total - self.price[i] + price + host_price(self.g, self.u, &self.host, &self.used, i);
            let lr = self.lr + u32::from(self.used[i] == 0 && self.u[i].last);
            if !self.ok(total) || !self.better(lr, total) {
                continue;
            }
            // (the room it had is read with the pips it had)
            let was = self.room(i);
            let (old_price, old_total, old_room) = (self.price[i], self.total, self.room_left);
            self.col[i].push(c);
            self.used[i] += 1;
            let old_lr = std::mem::replace(&mut self.lr, lr);
            (self.price[i], self.total) = (price, total);
            self.room_left = self.room_left - was + self.room(i);
            self.place(j + 1, if next_same { pos } else { 0 });
            self.lr = old_lr;
            self.used[i] -= 1;
            self.col[i].pop();
            (self.price[i], self.total, self.room_left) = (old_price, old_total, old_room);
        }
    }

    /// what each unit has left for generic mana
    fn spare(&self) -> Vec<Spare> {
        let mut out = vec![];
        let charged = |h: usize| (0..self.u.len()).any(|j| self.host[j] == Some(h) && self.used[j] > 0);
        for &i in &self.order {
            let w = &self.u[i];
            if let Some(h) = self.host[i]
                && self.used[i] == 0
                && self.used[h] == 0
                && !charged(h)
            {
                continue; // an Aura on a land not tapped yet comes with the land, below
            }
            // (a creature pays once: used the other way it gives nothing, and unused it is offered as its mana ability)
            if rival_used(&self.rival, &self.used, i)
                || w.shape == Shape::Convoke
                    && self.used[i] == 0
                    && self.rival.get(i).copied().flatten().is_some_and(|j| self.used[j] == 0)
            {
                continue;
            }
            let used = self.used[i];
            // the price so far of this tap: its own, or the land's tap an Aura on it already asked for
            let paid = if used > 0 {
                self.price[i]
            } else if charged(i) {
                tap_price(self.g, w)
            } else {
                Price::default()
            };
            // the Auras that make mana once this land is tapped
            let auras: u32 = if used == 0 && !charged(i) {
                (0..self.u.len()).filter(|&j| self.host[j] == Some(i)).map(|j| most_of(&self.u[j])).sum()
            } else {
                0
            };
            let tap = if auras > 0 { tap_price(self.g, w) } else { Price::default() };
            let mut free = Level { own: 0, all: if auras > 0 && tap.loss == 0 { auras } else { 0 } };
            let mut levels: Vec<(Price, Level)> = vec![];
            for n in used + 1..=self.cap(i) {
                let Some((price, _)) = cheapest(self.g, w, n, &self.col[i]) else { continue };
                let more = price - paid;
                let mana = Level { own: n - used, all: n - used + auras };
                if more.loss <= 0 && more.paid <= 0 {
                    if mana.all >= free.all {
                        free = mana;
                    }
                } else if let Some(last) = levels.last_mut()
                    && last.0 == more
                {
                    last.1 = mana;
                } else {
                    levels.push((more, mana));
                }
            }
            if auras > 0 && tap.loss > 0 {
                levels.push((tap, Level { own: 0, all: auras })); // the land tapped for its Aura's mana alone
            }
            let buy = levels.into_iter().filter(|l| l.1.all > free.all).collect::<Vec<_>>();
            if free.all > 0 || !buy.is_empty() {
                out.push(Spare { unit: i, free, buy, last: used == 0 && w.last });
            }
        }
        out
    }

    /// the cheapest way to make `need` more mana of the spares that are no last resort: the price, and the tap bought of
    /// each unit that sells one
    fn buy_life(&self, spare: &[Spare], need: u32) -> Option<Bought> {
        let normal = || spare.iter().enumerate().filter(|(_, s)| !s.last);
        let free: u64 = normal().map(|(_, s)| u64::from(s.free.all)).sum();
        let short = u64::from(need).saturating_sub(free);
        if short == 0 {
            return Some((Price::default(), vec![]));
        }
        let more = |s: &Spare, l: Level| l.all - s.free.all;
        let all: u64 = normal().map(|(_, s)| u64::from(s.buy.iter().map(|b| more(s, b.1)).max().unwrap_or(0))).sum();
        if all < short {
            return None;
        }
        let short = short as usize;
        let mut dp: Vec<Option<Bought>> = vec![None; short + 1];
        dp[0] = Some((Price::default(), vec![]));
        for (s, x) in normal() {
            if x.buy.is_empty() {
                continue;
            }
            let mut next = dp.clone();
            for (m, have) in dp.iter().enumerate() {
                let Some((price, taken)) = have else { continue };
                for &(cost, level) in &x.buy {
                    let to = short.min(m + more(x, level) as usize);
                    let sum = *price + cost;
                    if next[to].as_ref().is_none_or(|b| sum.loss < b.0.loss) {
                        let mut t = taken.clone();
                        t.push((s, level));
                        next[to] = Some((sum, t));
                    }
                }
            }
            dp = next;
        }
        dp.pop().flatten()
    }

    /// the best way to make `need` more mana of `spare` (`cost_key`, on top of `lr` last resorts and `paid`): none, one,
    /// two ... last resorts, the largest first, and the rest bought at the least life
    fn buy(&self, spare: &[Spare], need: u32, lr: u32, paid: Price) -> Option<Generic> {
        let mut lasts: Vec<usize> = (0..spare.len()).filter(|&s| spare[s].last).collect();
        lasts.sort_by_key(|&s| std::cmp::Reverse(spare[s].free.all)); // stable
        let mut best: Option<Best> = None;
        let mut got = 0u32;
        for k in 0..=lasts.len() {
            if k > 0 {
                got = got.saturating_add(spare[lasts[k - 1]].free.all);
            }
            if let Some((price, bought)) = self.buy_life(spare, need.saturating_sub(got)) {
                let key = self.key(lr + k as u32, paid + price);
                let painless = price == Price::default();
                if best.as_ref().is_none_or(|b| key < b.0) {
                    best = Some((key, k, price, bought));
                }
                if painless {
                    break; // more last resorts can't lower the price
                }
            }
            if got >= need {
                break;
            }
        }
        best.map(|(_, k, price, bought)| Generic { price, bought, lasts: lasts[..k].to_vec() })
    }

    /// the pips are placed: pay the generic mana
    fn finish(&mut self) {
        let spare = self.spare();
        let Some(Generic { price, bought, lasts }) = self.buy(&spare, self.generic, self.lr, self.total) else {
            return;
        };
        let total = self.total + price;
        if !self.ok(total) || !self.better(self.lr + lasts.len() as u32, total) {
            return;
        }
        let mut used = self.used.clone();
        let mut need = self.generic;
        // the mana of `level` of unit i's tap: what it makes itself, then what its land's Auras add
        let take = |used: &mut Vec<u32>, need: &mut u32, i: usize, level: Level| {
            let own = level.own.min(*need).min(self.cap(i).saturating_sub(used[i]));
            used[i] += own;
            *need -= own;
            let mut left = (level.all - level.own).min(*need);
            for (j, taken) in used.iter_mut().enumerate() {
                if left == 0 {
                    break;
                }
                if self.host[j] == Some(i) && *taken == 0 {
                    let k = left.min(most_of(&self.u[j]));
                    *taken += k;
                    left -= k;
                    *need -= k;
                }
            }
        };
        for &(s, level) in &bought {
            take(&mut used, &mut need, spare[s].unit, level);
        }
        for &s in &lasts {
            take(&mut used, &mut need, spare[s].unit, spare[s].free);
        }
        let bought_units: Vec<usize> = bought.iter().map(|b| b.0).collect();
        // tapped sources first, then the others in the order they are preferred, wasting least
        let mut left: Vec<usize> = (0..spare.len())
            .filter(|&s| spare[s].free.all > 0 && !spare[s].last && !bought_units.contains(&s))
            .collect();
        while need > 0 && !left.is_empty() {
            let key = |&(at, s): &(usize, usize)| {
                let x = &spare[s];
                let fresh = self.used[x.unit] == 0;
                (fresh, if fresh { x.free.all.saturating_sub(need) } else { 0 }, at)
            };
            let Some((at, s)) = left.iter().copied().enumerate().min_by_key(key) else { break };
            left.remove(at);
            take(&mut used, &mut need, spare[s].unit, spare[s].free);
        }
        if need > 0 {
            return;
        }
        // (the activations in this payment can be made one after another)
        if crate::engine::mana::activation_order(self.g, self.u, &used, &self.col).is_none() {
            return;
        }
        let lr = (0..used.len()).filter(|&i| used[i] > 0 && self.u[i].last).count() as u32;
        self.best = Some(Plan { used, col: self.col.clone(), price: total, lr });
    }
}

/// The best payment of `generic` + `pips` (`cost_key`) if it is better than `bound` (the quick plan's last resorts and
/// price) and the units allow one. `first_only`: the first payment found will do
#[allow(clippy::too_many_arguments)]
pub(crate) fn exact(
    g: &Game,
    u: &[Unit],
    generic: u32,
    pips: &str,
    pool_first: bool,
    bound: Option<(u32, Price)>,
    first_only: bool,
) -> Option<Plan> {
    if !possible(g, u, generic, pips) {
        return None;
    }
    let mut s = Search::new(g, u, generic, pips, pool_first);
    s.first_only = first_only;
    // no payment is better than the best way to make that much mana, colours aside
    let all = generic + s.pips.len() as u32;
    let floor = s.buy(&s.spare(), all, 0, Price::default())?;
    let (lr, price) = (floor.lasts.len() as u32, floor.price);
    if !s.ok(price) {
        return None;
    }
    s.floor = s.key(lr, price);
    if let Some((lr, price)) = bound {
        if s.floor >= s.key(lr, price) {
            return None;
        }
        s.best = Some(Plan { used: vec![], col: vec![], price, lr });
    }
    SEARCHES.fetch_add(1, Ordering::Relaxed);
    s.place(0, 0);
    if s.nodes >= NODE_LIMIT {
        LIMIT_HITS.fetch_add(1, Ordering::Relaxed);
    }
    s.best.filter(|b| b.used.len() == u.len())
}

/// The most mana p can make of `u` now: all that costs nothing, and as much of the rest as the life total pays for. A
/// source whose ability costs mana adds what it makes beyond that, where the cost can be paid
pub(crate) fn most(g: &Game, p: PlayerId, u: &[Unit]) -> u32 {
    if u.iter().any(|w| w.act.is_some()) {
        return crate::engine::mana::most_activated(g, p, u);
    }
    most_plain(g, p, u)
}

/// `most` of units taken as they show
pub(crate) fn most_plain(g: &Game, p: PlayerId, u: &[Unit]) -> u32 {
    let mut free_of_price = 0u32;
    let mut priced = false;
    let rival = rivals(u);
    for (i, w) in u.iter().enumerate() {
        // (a creature counted by its mana ability is not counted again for convoke)
        if w.shape == Shape::Convoke && rival.get(i).copied().flatten().is_some() {
            continue;
        }
        let n = most_of(w);
        if n > 0 && cheapest(g, w, n, "").is_none_or(|x| x.0 != Price::default()) {
            priced = true;
        } else {
            free_of_price = free_of_price.saturating_add(n);
        }
    }
    if !priced {
        return free_of_price; // the common case: no source costs life
    }
    let s = Search::new(g, u, 0, "", false);
    // the totals reachable, none worse than another in price and mana both
    let mut reach: Vec<(Price, u32)> = vec![(Price::default(), 0)];
    for x in s.spare() {
        let mut next: Vec<(Price, u32)> = reach.iter().map(|&(c, m)| (c, m.saturating_add(x.free.all))).collect();
        for &(c, m) in &reach {
            for &(cost, level) in &x.buy {
                let c = c + cost;
                if within(g, p, c) {
                    next.push((c, m.saturating_add(level.all)));
                }
            }
        }
        next.sort_by_key(|&(c, m)| (c.fatal, c.paid, std::cmp::Reverse(m)));
        reach = vec![];
        for (c, m) in next {
            if !reach.iter().any(|&(d, n)| d.fatal <= c.fatal && d.paid <= c.paid && n >= m) {
                reach.push((c, m));
            }
        }
    }
    reach.iter().map(|r| r.1).max().unwrap_or(0)
}
