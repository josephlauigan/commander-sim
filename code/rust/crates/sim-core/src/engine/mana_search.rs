//! Every way to pay a cost (`exact`), for when the quick plan (`mana::plan_pay`) fails or loses life, and the most
//! mana the life total allows (`most`).
//!
//! A payment is a number of mana and a set of pips for each unit: a unit is tapped once, for one of its abilities
//! (`mana::cheapest` says which, and what it costs). `exact` places the coloured pips one at a time on every unit that
//! can take them (units alike in all that matters are tried once, and equal pips in one order), then pays the generic
//! mana with what costs no life, buying the rest at the least life (`Spare`). It keeps the plan that loses the least
//! life; among equals the first one met, with units taken in the order the quick plan prefers them, so the answer does
//! not depend on the order the lands came in.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::engine::mana::*;
use crate::ids::PlayerId;
use crate::state::Game;

/// The most placements one search tries. Past it, the best payment found so far stands (none: the cost is refused).
pub const NODE_LIMIT: u32 = 200_000;

/// searches made, and searches cut off at `NODE_LIMIT` (for tests and reports; no game reads them)
pub static SEARCHES: AtomicU64 = AtomicU64::new(0);
pub static LIMIT_HITS: AtomicU64 = AtomicU64::new(0);

/// the most mana a tap of unit w can make, by either ability
fn most_of(w: &Unit) -> u32 {
    w.amt.max(if w.lent.is_empty() { 0 } else { w.lent_n })
}

/// the most mana of the pip colours in `set` (bits in `PIPS` order) one tap of w makes
fn toward(g: &Game, w: &Unit, set: u8) -> u32 {
    let in_set = |k: usize| set & (1 << k) != 0;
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
fn possible(g: &Game, u: &[Unit], generic: u32, pips: &str) -> bool {
    let need = counts(pips);
    let total = u64::from(generic) + pips.chars().count() as u64;
    if u.iter().map(|w| u64::from(most_of(w))).sum::<u64>() < total {
        return false;
    }
    let asked: u8 = (0..6).filter(|&k| need[k] > 0).fold(0, |a, k| a | (1 << k));
    let mut set = asked;
    while set > 0 {
        let pips_in: u64 = (0..6).filter(|&k| set & (1 << k) != 0).map(|k| u64::from(need[k])).sum();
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

/// what is left of one unit for generic mana: `free` costs nothing more, and each of `buy` is a larger tap at a price
/// (the price, the mana it adds to `free`), of which one at most is taken
struct Spare {
    unit: usize,
    free: u32,
    buy: Vec<(Price, u32)>,
}

/// a price, and of which spare units how much mana it buys
type Bought = (Price, Vec<(usize, u32)>);

struct Search<'a> {
    g: &'a Game,
    u: &'a [Unit],
    who: Option<PlayerId>,
    host: Vec<Option<usize>>,
    /// units in the order they are tried, and which of them are alike
    order: Vec<usize>,
    class: Vec<usize>,
    pips: Vec<char>,
    generic: u32,
    used: Vec<u32>,
    col: Vec<String>,
    price: Vec<Price>,
    total: Price,
    /// mana the units can still give
    room_left: u64,
    best: Option<Plan>,
    /// no payment can lose less than this
    floor: i32,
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
    };
    let granted = matches!(w.src, Source::Land(l) if exigent_grant(g, l));
    let mut k = vec![
        i64::from(!pool_first || kind != 4),
        -restr,
        i64::from(matches!(w.src, Source::Treasure | Source::SacLand(_) | Source::Priest(..))),
    ];
    // what a tap for one mana of each pip costs, and for all its mana as generic
    let cost = |n: u32, col: &str| cheapest(g, w, n, col).map_or(-1, |x| i64::from(x.0.loss));
    k.push(cost(most_of(w), ""));
    k.push(i64::from(attack_weight(g, w.src)));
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
        let tied = |i: usize| host[i].is_some() || host.contains(&Some(i));
        for w in order.windows(2) {
            let (a, b) = (w[0], w[1]);
            if ranks[a] == ranks[b] && !tied(a) && !tied(b) {
                class[b] = class[a];
            }
        }
        // the colour fewest units can make first; equal pips side by side
        let can = |c: char| {
            let set = 1 << PIPS.iter().position(|&x| x == c).unwrap_or(5);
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
            order,
            class,
            pips,
            generic,
            used: vec![0; n],
            col: vec![String::new(); n],
            price: vec![Price::default(); n],
            total: Price::default(),
            room_left: u.iter().map(|w| u64::from(most_of(w))).sum(),
            best: None,
            floor: 0,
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

    fn done(&self) -> bool {
        self.nodes >= NODE_LIMIT || self.best.as_ref().is_some_and(|b| b.price.loss <= self.floor)
    }

    fn place(&mut self, j: usize, start: usize) {
        if self.done() {
            return;
        }
        self.nodes += 1;
        if j == self.pips.len() {
            self.finish();
            return;
        }
        if self.room_left < (self.pips.len() - j) as u64 + u64::from(self.generic) {
            return;
        }
        let c = self.pips[j];
        let next_same = self.pips.get(j + 1) == Some(&c);
        let mut tried: Vec<usize> = vec![];
        for pos in start..self.order.len() {
            let i = self.order[pos];
            if self.used[i] == 0 {
                if tried.contains(&self.class[i]) {
                    continue;
                }
                tried.push(self.class[i]);
            }
            let mut pips = self.col[i].clone();
            pips.push(c);
            let Some((price, _)) = cheapest(self.g, &self.u[i], self.used[i] + 1, &pips) else { continue };
            let total = self.total - self.price[i] + price + host_price(self.g, self.u, &self.host, &self.used, i);
            if !self.ok(total) || self.best.as_ref().is_some_and(|b| total.loss >= b.price.loss) {
                continue;
            }
            // (the room it had is read with the pips it had)
            let was = self.room(i);
            let (old_col, old_price, old_total, old_room) =
                (std::mem::replace(&mut self.col[i], pips), self.price[i], self.total, self.room_left);
            self.used[i] += 1;
            (self.price[i], self.total) = (price, total);
            self.room_left = self.room_left - was + self.room(i);
            self.place(j + 1, if next_same { pos } else { 0 });
            self.used[i] -= 1;
            self.col[i] = old_col;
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
            let mut free = if auras > 0 && tap.loss == 0 { auras } else { 0 };
            let mut levels: Vec<(Price, u32)> = vec![];
            for n in used + 1..=self.cap(i) {
                let Some((price, _)) = cheapest(self.g, w, n, &self.col[i]) else { continue };
                let more = price - paid;
                let mana = n - used + auras;
                if more.loss <= 0 && more.paid <= 0 {
                    free = free.max(mana);
                } else if let Some(last) = levels.last_mut()
                    && last.0 == more
                {
                    last.1 = mana;
                } else {
                    levels.push((more, mana));
                }
            }
            if auras > 0 && tap.loss > 0 {
                levels.push((tap, auras)); // the land tapped for its Aura's mana alone
            }
            let buy = levels.into_iter().filter(|l| l.1 > free).map(|l| (l.0, l.1 - free)).collect::<Vec<_>>();
            if free > 0 || !buy.is_empty() {
                out.push(Spare { unit: i, free, buy });
            }
        }
        out
    }

    /// the cheapest way to make `need` more mana of `spare`: the price, and the tap bought of each unit that sells one
    fn buy(&self, spare: &[Spare], need: u32) -> Option<Bought> {
        let free: u64 = spare.iter().map(|s| u64::from(s.free)).sum();
        let short = u64::from(need).saturating_sub(free);
        if short == 0 {
            return Some((Price::default(), vec![]));
        }
        let all: u64 = spare.iter().map(|s| u64::from(s.buy.iter().map(|b| b.1).max().unwrap_or(0))).sum();
        if all < short {
            return None;
        }
        let short = short as usize;
        let mut dp: Vec<Option<Bought>> = vec![None; short + 1];
        dp[0] = Some((Price::default(), vec![]));
        for (s, x) in spare.iter().enumerate() {
            if x.buy.is_empty() {
                continue;
            }
            let mut next = dp.clone();
            for (m, have) in dp.iter().enumerate() {
                let Some((price, taken)) = have else { continue };
                for &(cost, mana) in &x.buy {
                    let to = short.min(m + mana as usize);
                    let sum = *price + cost;
                    if next[to].as_ref().is_none_or(|b| sum.loss < b.0.loss) {
                        let mut t = taken.clone();
                        t.push((s, mana));
                        next[to] = Some((sum, t));
                    }
                }
            }
            dp = next;
        }
        dp.pop().flatten()
    }

    /// the pips are placed: pay the generic mana
    fn finish(&mut self) {
        let spare = self.spare();
        let Some((price, bought)) = self.buy(&spare, self.generic) else { return };
        let total = self.total + price;
        if !self.ok(total) || self.best.as_ref().is_some_and(|b| total.loss >= b.price.loss) {
            return;
        }
        let mut used = self.used.clone();
        let mut need = self.generic;
        // n mana more of unit i's tap, its land's Auras taking what the land can't
        let take = |used: &mut Vec<u32>, need: &mut u32, i: usize, n: u32| {
            let mut left = n.min(*need);
            let own = left.min(self.cap(i).saturating_sub(used[i]));
            used[i] += own;
            left -= own;
            *need -= own;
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
        for &(s, mana) in &bought {
            take(&mut used, &mut need, spare[s].unit, spare[s].free + mana);
        }
        let bought_units: Vec<usize> = bought.iter().map(|b| b.0).collect();
        // tapped sources first, then the others in the order they are preferred, wasting least
        let mut left: Vec<usize> =
            (0..spare.len()).filter(|s| spare[*s].free > 0 && !bought_units.contains(s)).collect();
        while need > 0 && !left.is_empty() {
            let key = |&(at, s): &(usize, usize)| {
                let x = &spare[s];
                let w = &self.u[x.unit];
                let fresh = self.used[x.unit] == 0;
                let last = matches!(w.src, Source::Treasure | Source::SacLand(_) | Source::Priest(..));
                (fresh, last, if fresh { x.free.saturating_sub(need) } else { 0 }, at)
            };
            let Some((at, s)) = left.iter().copied().enumerate().min_by_key(key) else { break };
            left.remove(at);
            take(&mut used, &mut need, spare[s].unit, spare[s].free);
        }
        if need > 0 {
            return;
        }
        self.best = Some(Plan { used, col: self.col.clone(), price: total });
    }
}

/// The payment of `generic` + `pips` that loses the least life, and less than `bound` (the quick plan's price), if the
/// units allow one
pub(crate) fn exact(
    g: &Game,
    u: &[Unit],
    generic: u32,
    pips: &str,
    pool_first: bool,
    bound: Option<Price>,
) -> Option<Plan> {
    if !possible(g, u, generic, pips) {
        return None;
    }
    let mut s = Search::new(g, u, generic, pips, pool_first);
    // no payment loses less than the cheapest way to make that much mana, colours aside
    let all = generic + s.pips.len() as u32;
    let floor = s.buy(&s.spare(), all)?.0;
    if !s.ok(floor) || bound.is_some_and(|b| floor.loss >= b.loss) {
        return None;
    }
    s.floor = floor.loss;
    if let Some(b) = bound {
        s.best = Some(Plan { used: vec![], col: vec![], price: b });
    }
    SEARCHES.fetch_add(1, Ordering::Relaxed);
    s.place(0, 0);
    if s.nodes >= NODE_LIMIT {
        LIMIT_HITS.fetch_add(1, Ordering::Relaxed);
    }
    s.best.filter(|b| b.used.len() == u.len())
}

/// The most mana p can make of `u` now: all that costs nothing, and as much of the rest as the life total pays for
pub(crate) fn most(g: &Game, p: PlayerId, u: &[Unit]) -> u32 {
    let mut free_of_price = 0u32;
    let mut priced = false;
    for w in u {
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
        let mut next: Vec<(Price, u32)> = reach.iter().map(|&(c, m)| (c, m.saturating_add(x.free))).collect();
        for &(c, m) in &reach {
            for &(cost, mana) in &x.buy {
                let c = c + cost;
                if within(g, p, c) {
                    next.push((c, m.saturating_add(x.free).saturating_add(mana)));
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
