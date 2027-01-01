//! Mana paid in parts. A plan (a combo line's casts and abilities, a protection spell cast before it, the rituals that
//! make its mana) is checked as one sum and paid one cost at a time: each payment here is picked so that what is still to
//! come can be paid afterwards (CR 601.2g-h: the player chooses which mana abilities to activate).
//!
//! The costs still to come are held in `Game::later` (`keeping`); `mana::pay` asks `choose` which sources to use while
//! there are any. `pay_part` is the same with the rest given, and pays nothing when the rest could not be paid after.
//! The plan is read again at every payment from what is there then, so an answer that changed the board between two parts
//! is taken into account.
//!
//! There is one matcher, the engine's payment planner (`mana` / `mana_search`); this module asks it about one cost at
//! a time: first its own pick, then the part of its plan for all the costs together that belongs to this one (`split`,
//! the way a Signet or a filter land gets its input), then its pick with one or two sources held back. Each candidate is
//! kept only when the rest can be paid from what it leaves, the unused mana of a source floating (CR 500.4). When none
//! of those picks does, and no source has an ability with a cost of its own, every way of paying the cost is tried
//! (`every`). Where one source's output is read from the others (`dependent`), what a candidate leaves is made in a copy
//! of the game and the sources are read again from it. When even that finds no way, such a source, or one whose ability
//! has a cost of its own, is tapped ahead of the others, its mana left in the pool (`ahead`, done by `float_first` before
//! the payment).
//!
//! The limits are in `mana_search`. A search that stops at one is asked again with the planner's picks alone, and then
//! with its first pick for each cost (`limited`), so nothing it pays by itself is refused for want of search.

use crate::cardcode;
use crate::cards::Colors;
use crate::engine::activation::Makes;
use crate::engine::cost::{Cost, Paid};
use crate::engine::mana::{self, OWN_FILTER, Plan, Price, Shape, Source, Unit};
use crate::engine::mana_search::{
    AHEAD_DEPTH, AHEAD_TRIES, BUDGET, COPY_STEPS, MAX_DEPTH, QUESTION_NODES, STEPS, TRIAL_STEPS, WAYS, nodes_visited,
};
use crate::engine::pool::{Keep, Key, Kind, Restr};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;
use std::cell::Cell;

/// one cost of a plan still to be paid, in the order it will be paid
#[derive(Clone, Debug, PartialEq)]
pub enum Later {
    /// the spell `card`, with its total as the cost pipeline priced it
    Spell { card: CardId, cost: Cost, convoke: bool },
    /// an ability or another cost that is no spell: bare mana. `card` is the spell being paid for when this is the
    /// payment under way (its restricted sources may pay), else None
    Cost { card: Option<CardId>, generic: u32, pips: String, convoke: bool },
    /// mana that will be added to the pool by then (a ritual that resolves between two payments)
    Gain(Vec<(Kind, u32)>),
}

impl Later {
    /// the cost of casting spell `c`
    pub fn spell(c: CardId, cost: &Cost) -> Later {
        Later::Spell { card: c, cost: cost.clone(), convoke: false }
    }

    /// the mana of an ability, or of another cost that is no spell
    pub fn ability(generic: u32, pips: &str) -> Later {
        Later::Cost { card: None, generic, pips: pips.to_string(), convoke: false }
    }

    fn card(&self) -> Option<CardId> {
        match self {
            Later::Spell { card, .. } => Some(*card),
            Later::Cost { card, .. } => *card,
            Later::Gain(_) => None,
        }
    }

    /// what the planner weighs of a cost: its generic mana, its symbols, whether creatures may convoke it (None: mana
    /// that arrives, no cost). For planning only: a spell is paid by its `Cost` (`pay_part`)
    fn mana(&self) -> Option<(u32, &str, bool)> {
        match self {
            Later::Spell { cost, convoke, .. } => Some((cost.generic(), cost.pips(), *convoke)),
            Later::Cost { generic, pips, convoke, .. } => Some((*generic, pips.as_str(), *convoke)),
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
    /// what it costs in life
    price: Price,
}

impl Choice {
    fn plain(used: Vec<u32>, col: Vec<String>, keep: Colors, price: Price) -> Choice {
        let n = used.len();
        Choice { used, col, keep: vec![keep; n], price }
    }

    fn of(plan: Plan, keep: Colors) -> Choice {
        Choice::plain(plan.used, plan.col, keep, plan.price)
    }

    /// nothing tapped (a cost of nothing, or a question that only asks whether there is a payment)
    fn none(n: usize) -> Choice {
        Choice::plain(vec![0; n], vec![String::new(); n], Colors::NONE, Price::default())
    }
}

thread_local! {
    /// what is left of the step limit of the line's trial under way, if one is (`counted`)
    static TRIAL: Cell<Option<u32>> = const { Cell::new(None) };
}

/// run a line's trial under one step limit for all it asks the solver
pub(crate) fn counted<T>(f: impl FnOnce() -> T) -> T {
    let before = TRIAL.get();
    TRIAL.set(Some(before.unwrap_or(TRIAL_STEPS)));
    let out = f();
    TRIAL.set(before);
    out
}

/// one question about the plan `parts`, under the step limit: asked of the whole search; when that stops at a limit
/// with nothing found, of the planner's picks alone; and when that does too, of the planner's first pick for each cost
/// in turn, which takes no limit (so nothing the planner pays by itself is refused for want of search)
fn limited<T>(g: &Game, p: PlayerId, parts: &[Later], f: impl Fn(&mut Search) -> Option<T>) -> Option<T> {
    let mut search = Search::new(g, p, parts);
    let given = TRIAL.get().map_or(STEPS, |left| left.min(STEPS));
    search.steps = given;
    let found = f(&mut search);
    TRIAL.set(TRIAL.get().map(|left| left.saturating_sub(given - search.steps)));
    if found.is_some() || !search.gave_up() {
        return found;
    }
    let mut picks = Search { full: false, ..Search::new(g, p, parts) };
    let found = f(&mut picks);
    if found.is_some() || !picks.gave_up() {
        return found;
    }
    // (no steps: nothing is tapped ahead)
    f(&mut Search { full: false, straight: true, steps: 0, ..Search::new(g, p, parts) })
}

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
        Source::LandAura(l) => Ident::Land(l),
    }
}

fn floats(u: &mut Vec<Unit>, key: Key, n: u32) {
    u.extend((0..n.min(1000)).map(|_| Unit::free(Source::Pool(key), key.kind.cols(), 1)));
}

/// what a candidate payment leaves: the game it was made in (`Search::reread`) and the sources of each later cost
type Left = (Option<Box<Game>>, Vec<Vec<Unit>>);

struct Search {
    p: PlayerId,
    budget: u32,
    ways: u32,
    /// the cards the plan casts
    cards: Vec<CardId>,
    /// some source of p's is read from the others (`dependent`): every position is read again, not edited
    reread: bool,
    /// mana that may appear once a source is spent (`appears_later`), beyond what the lists show
    appears: u32,
    /// the work left (`STEPS`)
    steps: u32,
    /// looks at every way of paying a cost (`every`), not only the planner's picks
    full: bool,
    /// looks at nothing but the planner's first pick for each cost (`straight`)
    straight: bool,
    depth: usize,
    /// the payment of the first cost is to be made: it starts from the payment the planner would make by itself
    paying: bool,
    /// the life the costs paid so far on this way take (a copy of the game has lost it already)
    life: Price,
    /// `nodes_visited` when the search began
    nodes_from: u64,
    /// a way was left at `MAX_DEPTH`
    deep: bool,
}

/// Does what one of p's sources makes hang on the others: a filter land on the untapped land that feeds it, Gaea's
/// Cradle on the creatures (some of which are sacrificed for mana), Mox Opal on the artifacts, an untapper on what it
/// untaps, a land's Aura on the land (tapped with it, the mana of the one not used floating)? Then the later costs of a plan are read from the position a payment leaves, not from the sources as they
/// were
fn dependent(g: &Game, p: PlayerId) -> bool {
    use crate::impls::{mikaeus_cards::PRIEST, newcards_b::MARVIN};
    let pl = g.player(p);
    pl.lands.iter().chain(&pl.perms).any(|&m| {
        g.perm(m).cd.is_some_and(|c| {
            let name = &*g.db.get(c).name;
            name == PRIEST
                || name == MARVIN
                || g.registry.get(c).is_some_and(|i| {
                    i.dyn_mana_land.is_some()
                        || i.dyn_mana_perm.is_some()
                        || i.land_cols.is_some()
                        || i.extra_mana.is_some()
                })
        })
    }) || pl.perms.iter().any(|&m| g.perm(m).attached.is_some_and(|l| pl.lands.contains(&l)))
        || crate::impls::t6_blue::rain_of_filth_active(g, p)
}

/// a copy of the game in which a payment is tried: nobody is asked anything and nobody answers
fn trial(g: &Game, p: PlayerId) -> Game {
    let mut t = crate::ai::search::copy_of(g);
    t.later.clear();
    t.humans = crate::control::Humans::none();
    t.tolling = true;
    t.plan_for = Some(p);
    // (what is being paid for, and what may not be tapped, are the payment's own: the sources are read by them)
    (t.pay_for, t.paying_ability) = (g.pay_for, g.paying_ability);
    t.keep_untapped.clone_from(&g.keep_untapped);
    t
}

impl Search {
    fn new(g: &Game, p: PlayerId, parts: &[Later]) -> Search {
        let cards = parts.iter().filter_map(Later::card).collect();
        let appears = appears_later(g, p);
        Search {
            p,
            budget: BUDGET,
            ways: WAYS,
            cards,
            reread: dependent(g, p),
            appears,
            steps: STEPS,
            full: true,
            straight: false,
            depth: 0,
            paying: false,
            life: Price::default(),
            nodes_from: nodes_visited(),
            deep: false,
        }
    }

    /// takes `n` steps of work; false (and none left) at the limit
    fn step(&mut self, n: u32) -> bool {
        // (one pick for each cost: as many runs as the plan has costs)
        if self.straight {
            return true;
        }
        let fits = self.steps >= n && nodes_visited() - self.nodes_from <= QUESTION_NODES;
        self.steps = if fits { self.steps - n } else { 0 };
        fits
    }

    /// has a limit been reached (what was not found may be there)?
    fn gave_up(&self) -> bool {
        self.steps == 0 || self.budget == 0 || self.ways == 0 || self.deep
    }

    /// one run of the payment planner (`priced`: with its choice of what to leave, for the payment to be made)
    fn plan(&mut self, g: &Game, u: &[Unit], generic: u32, pips: &str, priced: bool) -> Option<Plan> {
        if self.budget == 0 || !self.step(work(u)) {
            return None;
        }
        self.budget -= 1;
        if priced { mana::plan_priced(g, u, generic, pips, false) } else { mana::plan_any(g, u, generic, pips, false) }
    }

    /// can the life all the ways so far take be paid together with `price`?
    fn lives(&self, g: &Game, price: Price) -> bool {
        let all = self.life + price;
        all == Price::default() || mana::within(g, self.p, all)
    }

    /// the position and the sources of the later costs once `ch` has been paid for `first` from `u`. Plain sources: the
    /// used ones are gone, and what a source made beyond the payment floats for the costs that mana may pay for.
    /// Sources that hang on each other: the payment is made in a copy of the game and the sources are read from it
    fn after(
        &mut self,
        g: &Game,
        first: Option<CardId>,
        u: &[Unit],
        ch: &Choice,
        parts: &[Later],
        lists: &[Vec<Unit>],
    ) -> Option<Left> {
        // (each source as the payment taps it: by its activated ability where it uses that)
        let u = &*mana::as_planned(u, &ch.col);
        if self.reread {
            if !self.step(COPY_STEPS) {
                return None;
            }
            let mut t = trial(g, self.p);
            t.pay_for = first;
            for i in mana::spend_order(g, u, &ch.used, &ch.col) {
                if ch.used[i] == 0 {
                    continue;
                }
                mana::spend_unit(&mut t, self.p, u[i], ch.used[i], &ch.col[i]).ok()?;
                for (key, n) in mana::leftover_floats(&t, self.p, u, &ch.used, &ch.col, i, ch.keep[i]) {
                    t.player_mut(self.p).mana.add_key(key, n);
                }
            }
            if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) {
                let floats = vec![vec![]; u.len()];
                mana::land_aura_taps(&mut t, self.p, u, &ch.used, &floats).ok()?;
            }
            t.pay_for = None;
            let lists = sources(&t, self.p, parts, &self.cards, None);
            return Some((Some(Box::new(t)), lists));
        }
        // (on a huge board, taking the used sources out of the lists is work of its own)
        if !self.step(work(u) - 1) {
            return None;
        }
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
                for (key, n) in mana::leftover_floats(g, self.p, u, &ch.used, &ch.col, i, ch.keep[i]) {
                    if mana::restr_ok_for(g, self.p, part.card(), key.restr) {
                        floats(list, key, n);
                    }
                }
            }
        }
        Some((None, out))
    }

    /// can `parts` be paid one after another from `lists` (the sources of each, in the position `g`)? The payment of
    /// the first
    fn solve(&mut self, g: &Game, parts: &[Later], lists: &[Vec<Unit>]) -> Option<Choice> {
        // Zero costs do not change the position. Skip arbitrarily long runs without using the stack.
        let skip = parts.iter().take_while(|x| matches!(x.mana(), Some((0, "", _)))).count();
        if self.depth >= MAX_DEPTH {
            self.deep = true;
            return None;
        }
        self.depth += 1;
        let found = self.solve_inner(g, &parts[skip..], &lists[skip..]);
        self.depth -= 1;
        if skip == 0 { found } else { found.map(|_| Choice::none(lists[0].len())) }
    }

    fn solve_inner(&mut self, g: &Game, parts: &[Later], lists: &[Vec<Unit>]) -> Option<Choice> {
        let Some(first) = parts.first() else { return Some(Choice::none(0)) };
        let (generic, pips) = match first {
            Later::Gain(made) => {
                let keys = made.iter().map(|&(kind, n)| (Key { restr: Default::default(), kind, keep: Keep::Step }, n));
                if self.reread {
                    if !self.step(COPY_STEPS) {
                        return None;
                    }
                    let mut t = trial(g, self.p);
                    for (key, n) in keys {
                        t.player_mut(self.p).mana.add_key(key, n);
                    }
                    let rest = sources(&t, self.p, &parts[1..], &self.cards, None);
                    return self.solve(&t, &parts[1..], &rest);
                }
                let mut rest = lists[1..].to_vec();
                for list in &mut rest {
                    for (key, n) in keys.clone() {
                        floats(list, key, n);
                    }
                }
                return self.solve(g, &parts[1..], &rest);
            }
            Later::Spell { cost, .. } => (cost.generic(), cost.pips()),
            Later::Cost { generic, pips, .. } => (*generic, pips.as_str()),
        };
        let u = &lists[0];
        if parts.len() > 1 && !enough(g, parts, lists, (&[], &[]), self.appears) {
            return None;
        }
        // the payment that is to be made, not one of a later cost that is only asked about
        let now = self.paying && self.depth == 1;
        if parts.len() == 1 {
            if !now && self.life == Price::default() {
                return (self.step(work(u)) && mana::can_plan(g, u, generic, pips)).then(|| Choice::none(u.len()));
            }
            let plan = self.plan(g, u, generic, pips, now)?;
            return self.lives(g, plan.price).then(|| Choice::of(plan, Colors::NONE));
        }
        let later: String = parts[1..].iter().filter_map(|x| x.mana().map(|m| m.1)).collect();
        let later = Colors::from_letters(&later.replace('C', ""));
        let mut used_somewhere = vec![false; u.len()];
        // the planner's own pick, then this cost's share of one plan for all the costs together
        let mut tried: Vec<(Vec<u32>, Vec<String>)> = vec![];
        let picks: &[bool] = if now { &[true, false] } else { &[false] };
        for &priced in picks {
            let Some(plan) = self.plan(g, u, generic, pips, priced) else { continue };
            if tried.iter().any(|x| x.0 == plan.used && x.1 == plan.col) {
                continue;
            }
            tried.push((plan.used.clone(), plan.col.clone()));
            mark(&mut used_somewhere, &plan.used);
            if let Some(ch) = self.check(g, u, Choice::of(plan, later), parts, lists) {
                return Some(ch);
            }
        }
        if self.straight {
            return None;
        }
        for split in self.split(g, parts, u, &mut used_somewhere) {
            if let Some(ch) = self.check(g, u, split, parts, lists) {
                return Some(ch);
            }
        }
        // one source held back, then two (of those the picks so far wanted; identical sources are tried once)
        let activated = u.iter().any(|w| w.act.is_some());
        // (past the limit, `limited` asks again with one source held at most: the ways stay few however many parts)
        for size in 1..if self.full { 3 } else { 2 } {
            let held: Vec<usize> =
                (0..u.len()).filter(|&i| used_somewhere[i] && !u[..i].iter().any(|x| *x == u[i])).collect();
            for (a, &i) in held.iter().enumerate() {
                let seconds: &[usize] = if size == 1 { &held[a..a + 1] } else { &held[a + 1..] };
                for &j in seconds {
                    if self.budget == 0 || self.steps == 0 {
                        return None;
                    }
                    let mut kept = u.clone();
                    for k in [i, j] {
                        (kept[k].amt, kept[k].lent_n, kept[k].act) = (0, 0, None);
                    }
                    if let Some(plan) = self.plan(g, &kept, generic, pips, false) {
                        mark(&mut used_somewhere, &plan.used);
                        if let Some(ch) = self.check(g, u, Choice::of(plan, later), parts, lists) {
                            return Some(ch);
                        }
                    }
                    // (a source with a cost of its own: the whole plan says what feeds it)
                    if activated {
                        for split in self.split(g, parts, &kept, &mut used_somewhere) {
                            if let Some(ch) = self.check(g, u, split, parts, lists) {
                                return Some(ch);
                            }
                        }
                    }
                }
            }
        }
        // none of the picks: every way of paying this cost, a source used in part among them (the rest of it floats for
        // a later cost). Not where a source's ability has a cost of its own: its mana is not chosen unit by unit
        if !self.full || activated {
            return None;
        }
        let mut order: Vec<char> = pips.chars().collect();
        order.sort_unstable();
        let mut ch = Choice::plain(vec![0; u.len()], vec![String::new(); u.len()], later, Price::default());
        let found = self.every(g, parts, lists, &order, generic, &mut ch);
        found.then(|| {
            ch.price = mana::price_of(g, u, &ch.used, &ch.col);
            ch
        })
    }

    /// Gives `pips`, then `generic` mana, to the sources in every way there is, and keeps the first after which the rest
    /// can be paid (left in `ch`)
    fn every(
        &mut self,
        g: &Game,
        parts: &[Later],
        lists: &[Vec<Unit>],
        pips: &[char],
        generic: u32,
        ch: &mut Choice,
    ) -> bool {
        if self.depth >= MAX_DEPTH {
            self.deep = true;
            return false;
        }
        self.depth += 1;
        let found = self.every_inner(g, parts, lists, pips, generic, ch);
        self.depth -= 1;
        found
    }

    fn every_inner(
        &mut self,
        g: &Game,
        parts: &[Later],
        lists: &[Vec<Unit>],
        pips: &[char],
        generic: u32,
        ch: &mut Choice,
    ) -> bool {
        let u = &lists[0];
        let rival = mana::rivals(u);
        let Some((&c, more)) = pips.split_first() else {
            // generic mana: the sources that can pay the fewest of the later symbols give it first
            let mut classes = alike(u, ch);
            let later: String = parts[1..].iter().filter_map(|x| x.mana().map(|m| m.1)).collect();
            let (cols, c) = (Colors::from_letters(&later), later.contains('C'));
            classes.sort_by_key(|x| {
                let w = &u[x[0]];
                (c && may_be_c(g, w), "WUBRG".chars().filter(|&l| w.cols.has(l) && cols.has(l)).count(), w.cols.count())
            });
            return self.every_generic(g, parts, lists, &classes, generic, ch);
        };
        for class in alike(u, ch) {
            let Some(&i) = class.iter().find(|&&i| left(u, &rival, ch, i) > 0) else { continue };
            if self.budget == 0 || self.ways == 0 || !self.step(1) {
                return false;
            }
            let mut col = ch.col[i].clone();
            col.push(c);
            if !mana::can_plan(g, std::slice::from_ref(&u[i]), 0, &col) {
                continue;
            }
            self.ways -= 1;
            let prev = std::mem::replace(&mut ch.col[i], col);
            ch.used[i] += 1;
            // (what the later costs are left with may already be too little)
            if enough(g, &parts[1..], &lists[1..], (u, &ch.used), self.appears)
                && self.every(g, parts, lists, more, generic, ch)
            {
                return true;
            }
            ch.used[i] -= 1;
            ch.col[i] = prev;
        }
        false
    }

    /// `every`, for the generic mana: how much each class of like sources gives, the most first
    fn every_generic(
        &mut self,
        g: &Game,
        parts: &[Later],
        lists: &[Vec<Unit>],
        classes: &[Vec<usize>],
        generic: u32,
        ch: &mut Choice,
    ) -> bool {
        if self.depth >= MAX_DEPTH {
            self.deep = true;
            return false;
        }
        self.depth += 1;
        let found = self.every_generic_inner(g, parts, lists, classes, generic, ch);
        self.depth -= 1;
        found
    }

    fn every_generic_inner(
        &mut self,
        g: &Game,
        parts: &[Later],
        lists: &[Vec<Unit>],
        classes: &[Vec<usize>],
        generic: u32,
        ch: &mut Choice,
    ) -> bool {
        let u = &lists[0];
        if generic == 0 {
            if self.budget == 0 {
                return false;
            }
            self.budget -= 1;
            let price = mana::price_of(g, u, &ch.used, &ch.col);
            let way = Choice { used: ch.used.clone(), col: ch.col.clone(), keep: ch.keep.clone(), price };
            return self.check(g, u, way, parts, lists).is_some();
        }
        let rival = mana::rivals(u);
        let room = |ch: &Choice, class: &[usize]| class.iter().map(|&i| left(u, &rival, ch, i)).sum::<u32>();
        let Some((class, more)) = classes.split_first() else { return false };
        if classes.iter().map(|x| room(ch, x)).sum::<u32>() < generic {
            return false;
        }
        for n in (0..=room(ch, class).min(generic)).rev() {
            if self.budget == 0 || self.ways == 0 || !self.step(1) {
                return false;
            }
            self.ways -= 1;
            // (which of like sources give it makes no difference: the first ones)
            let before: Vec<u32> = class.iter().map(|&i| ch.used[i]).collect();
            let mut rest = n;
            for &i in class {
                let take = left(u, &rival, ch, i).min(rest);
                ch.used[i] += take;
                rest -= take;
            }
            if enough(g, &parts[1..], &lists[1..], (u, &ch.used), self.appears)
                && self.every_generic(g, parts, lists, more, generic - n, ch)
            {
                return true;
            }
            for (&i, &was) in class.iter().zip(&before) {
                ch.used[i] = was;
            }
        }
        false
    }

    fn check(&mut self, g: &Game, u: &[Unit], ch: Choice, parts: &[Later], lists: &[Vec<Unit>]) -> Option<Choice> {
        // (what this leaves can't be enough for the rest: no need to make the position)
        if !enough(g, &parts[1..], &lists[1..], (u, &ch.used), self.appears) || !self.lives(g, ch.price) {
            return None;
        }
        let (t, rest) = self.after(g, parts[0].card(), u, &ch, &parts[1..], &lists[1..])?;
        let before = self.life;
        self.life = if self.reread { Price::default() } else { before + ch.price };
        let found = self.solve(t.as_deref().unwrap_or(g), &parts[1..], &rest);
        self.life = before;
        found.map(|_| ch)
    }

    /// this cost's share of one plan for all the costs together: the mana that pays it, and what activates the sources
    /// of that mana, in the ways the generic mana can be shared out (the plan does not say which of its mana pays which
    /// cost). `used_somewhere`: the sources the whole plan takes are marked
    fn split(&mut self, g: &Game, parts: &[Later], u: &[Unit], used_somewhere: &mut [bool]) -> Vec<Choice> {
        let (whole, sum, all) = summed(parts, u);
        let Some(plan) = self.plan(g, &whole, sum, &all, false) else { return vec![] };
        mark(used_somewhere, &plan.used);
        let planned = mana::as_planned(&whole, &plan.col);
        // the plain sources first, backwards, then each source with a cost of its own before all others (its mana is
        // taken now, so what activates it is paid now) and the rest of those last
        let plain: Vec<usize> = (0..u.len()).filter(|&i| u[i].act.is_none()).collect();
        let costly: Vec<usize> = (0..u.len()).filter(|&i| u[i].act.is_some()).collect();
        let mut orders = vec![[&plain[..], &costly].concat(), (0..u.len()).rev().collect()];
        for &a in &costly {
            let others: Vec<usize> = costly.iter().copied().filter(|&i| i != a).collect();
            orders.push([&[a], &plain[..], &others].concat());
        }
        // (what activates a source is a plain one first; then also whichever the order puts first, which may have a cost
        // of its own: a Signet's mana paid on into a Prismatic Lens)
        let chains: &[bool] = if costly.is_empty() { &[false] } else { &[false, true] };
        let mut ways: Vec<Choice> = vec![];
        for &chain in chains {
            for order in &orders {
                if let Some(ch) = share(g, parts, u, (&plan, &planned), (order, chain))
                    && !ways.iter().any(|x| x.used == ch.used && x.col == ch.col)
                {
                    ways.push(ch);
                }
            }
        }
        ways
    }
}

/// `Search::split`'s share of `plan` for the first cost of `parts`, the generic mana taken from the sources in `order`
fn share(
    g: &Game,
    parts: &[Later],
    u: &[Unit],
    (plan, planned): (&Plan, &[Unit]),
    (order, chain): (&[usize], bool),
) -> Option<Choice> {
    let Some((generic, pips, _)) = parts.first().and_then(Later::mana) else { return None };
    // (the planner's colours carry marks too: what activates a source, and `OWN_FILTER`, which is no mana)
    let mut col = plan.col.clone();
    let used = &plan.used;
    let mana_of = |c: &String| c.chars().filter(|&c| c != OWN_FILTER).count() as u32;
    // a source gives no more than it makes (CR 107.5: it is tapped once), a creature used one way nothing the other
    let rival = mana::rivals(u);
    let room = |take: &[u32], j: usize| take[j] < planned[j].amt.max(used[j]) && !mana::rival_used(&rival, take, j);
    let mut free: Vec<u32> = used.iter().zip(&col).map(|(&n, c)| n.saturating_sub(mana_of(c))).collect();
    let mut take = vec![0; u.len()];
    let mut mine = vec![String::new(); u.len()];
    for c in pips.chars() {
        let i = order.iter().copied().find(|&i| col[i].contains(c))?;
        col[i] = col[i].replacen(c, "", 1);
        take[i] += 1;
        mine[i].push(c);
    }
    let mut need = generic;
    // first what the whole plan paid generic mana with, then what it did not use
    for &i in order {
        let n = free[i].min(need);
        (take[i], free[i], need) = (take[i] + n, free[i] - n, need - n);
    }
    for &i in order {
        if mana::rival_used(&rival, used, i) || mana::rival_used(&rival, &take, i) {
            continue;
        }
        let n = planned[i].amt.saturating_sub(used[i]).min(need);
        (take[i], need) = (take[i] + n, need - n);
    }
    for &i in order {
        // (a symbol the later costs no longer need from this source, or what activated a source this cost does
        // not take: that one is then paid some other way)
        let wanted = |col: &str| {
            let symbol = col.chars().find(|&c| "WUBRGC".contains(c));
            symbol.or_else(|| col.chars().find(|&c| c != OWN_FILTER))
        };
        while need > 0
            && let Some(c) = wanted(&col[i])
        {
            col[i] = col[i].replacen(c, "", 1);
            (take[i], need) = (take[i] + 1, need - 1);
        }
    }
    if need > 0 {
        return None;
    }
    // what activates the sources taken, and what activates those
    loop {
        let waits = |i: usize| take[i] > 0 && plan.col[i].contains(OWN_FILTER) && !mine[i].contains(OWN_FILTER);
        let Some(i) = (0..u.len()).find(|&i| waits(i)) else { break };
        mine[i].push(OWN_FILTER);
        let act = planned[i].act?;
        let mut marks: Vec<Vec<char>> = vec![vec!['S', 'T']; usize::from(act.generic)];
        for (k, &n) in act.pips.iter().enumerate() {
            marks.extend(std::iter::repeat_n(vec![mana::COST_PIPS[k]], usize::from(n)));
        }
        if !act.hybrid.is_empty() {
            let of = (0..5).filter(|&k| act.hybrid.has(mana::PIPS[k]));
            marks.push(of.map(|k| mana::COST_PIPS[k]).collect());
        }
        for any in marks {
            // what the plan paid it with, where that is a plain source. Else a plain source's mana not taken yet, if
            // the later costs can do without: the plan may have paid it with mana that floats only later, a
            // ritual's, or with that of a source that would have to be paid for first itself. Else the plan's
            let marked = |plain: bool| {
                let pays = |j: &usize| *j != i && room(&take, *j) && (!plain || u[*j].act.is_none());
                let j = (0..u.len()).filter(pays).find(|&j| col[j].contains(|c| any.contains(&c)))?;
                col[j].chars().find(|c| any.contains(c)).map(|c| (j, c))
            };
            let spare = || {
                any.iter().find_map(|&c| {
                    let may = |j: usize| match mana::COST_PIPS.iter().position(|&x| x == c) {
                        Some(k) => u[j].cols.has(mana::PIPS[k]),
                        None => true,
                    };
                    // (mana only spells may use activates nothing: CR 106.6)
                    let free = |&j: &usize| {
                        j != i && u[j].act.is_none() && mana::pays_abilities(g, &u[j]) && may(j) && room(&take, j)
                    };
                    order.iter().copied().find(free).map(|j| (j, c))
                })
            };
            // (`chain`: a source the plan paid it with, in `order`, one with a cost of its own among them)
            let chained = || {
                let pays = |&j: &usize| j != i && room(&take, j) && col[j].contains(|c| any.contains(&c));
                let j = order.iter().copied().find(pays)?;
                col[j].chars().find(|c| any.contains(c)).map(|c| (j, c))
            };
            let first = if chain { chained() } else { marked(true) };
            let (j, c) = first.or_else(spare).or_else(|| marked(false))?;
            if let Some(k) = col[j].find(c) {
                col[j].remove(k);
            }
            take[j] += 1;
            mine[j].push(c);
        }
    }
    mana::activation_order(g, &mana::as_planned(u, &mine), &take, &mine)?;
    // (what is left of a source's mana may be what activates another later: its colour is kept too)
    let keep = (0..u.len())
        .map(|i| {
            let pips = col[i].chars().map(|c| c.to_ascii_uppercase()).filter(|&c| "WUBRG".contains(c));
            Colors::from_letters(&pips.collect::<String>())
        })
        .collect();
    let price = mana::price_of(g, u, &take, &mine);
    Some(Choice { used: take, col: mine, keep, price })
}

/// the steps (`STEPS`) one run of the planner over `u` counts for: one, and more on a board with very many sources, where
/// a run takes that much longer
fn work(u: &[Unit]) -> u32 {
    1 + (u.len() / 16) as u32
}

/// all the costs of `parts` as one, and the sources that would pay it: `u` and the mana that arrives between them
fn summed(parts: &[Later], u: &[Unit]) -> (Vec<Unit>, u32, String) {
    let (mut sum, mut all) = (0u32, String::new());
    let mut whole = u.to_vec();
    for part in parts {
        if let Some((generic, pips, _)) = part.mana() {
            sum = sum.saturating_add(generic);
            all.push_str(pips);
        }
        if let Later::Gain(made) = part {
            for &(kind, n) in made {
                floats(&mut whole, Key { restr: Default::default(), kind, keep: Keep::Step }, n);
            }
        }
    }
    (whole, sum, all)
}

fn mark(used_somewhere: &mut [bool], used: &[u32]) {
    used_somewhere.iter_mut().zip(used).for_each(|(x, &n)| *x |= n > 0);
}

/// the mana source `i` can still give: a creature used the other way (`mana::rivals`) gives nothing
fn left(u: &[Unit], rival: &[Option<usize>], ch: &Choice, i: usize) -> u32 {
    if mana::rival_used(rival, &ch.used, i) { 0 } else { u[i].amt.saturating_sub(ch.used[i]) }
}

/// the sources in classes that are alike in every way so far (Treasures, floating mana): which of a class is used makes
/// no difference
fn alike(u: &[Unit], ch: &Choice) -> Vec<Vec<usize>> {
    let mut classes: Vec<Vec<usize>> = vec![];
    for i in 0..u.len() {
        let same = |c: &&mut Vec<usize>| u[c[0]] == u[i] && ch.used[c[0]] == ch.used[i] && ch.col[c[0]] == ch.col[i];
        match classes.iter_mut().find(same) {
            Some(c) => c.push(i),
            None => classes.push(vec![i]),
        }
    }
    classes
}

/// Quirion Ranger and Wirewood Symbiote make a source ({G}) of a mana creature that has been tapped: the most they can
/// add, the biggest mana creature's mana for each of them
fn appears_later(g: &Game, p: PlayerId) -> u32 {
    let perms = &g.player(p).perms;
    let card = |m: PermId| g.perm(m).cd.map(|c| g.db.get(c));
    let untappers = perms
        .iter()
        .filter(|&&m| card(m).is_some_and(|d| ["Quirion Ranger", "Wirewood Symbiote"].contains(&&*d.name)))
        .count() as u32;
    if untappers == 0 {
        return 0;
    }
    let dorks = perms.iter().filter(|&&m| card(m).is_some_and(|d| d.tags.has(Tag::Dork)));
    untappers * dorks.map(|&m| cardcode::dyn_mana_perm(g, p, m).unwrap_or(1)).max().unwrap_or(0)
}

/// Is there mana enough for `parts` at all, whatever is tapped for what: each source counted once, less what a payment
/// has `taken` (units and how much of each), and for every set of the colours the plan asks for, enough mana that can be one
/// of them? Sources only lose what they make as others are used (a fed filter land that could make {C} is left to
/// `ahead`), so a plan this refuses is not paid by any way of spending them
fn enough(g: &Game, parts: &[Later], lists: &[Vec<Unit>], paid: (&[Unit], &[u32]), appears: u32) -> bool {
    // per source, the most any one list shows: (source, mana, its colours, may it be {C})
    type Sum = Vec<(Ident, u32, Colors, bool)>;
    fn add(sum: &mut Sum, id: Ident, n: u32, cols: Colors, c: bool) {
        // (units of one source follow each other: Treasures, floating mana)
        match sum.iter_mut().rev().find(|x| x.0 == id) {
            Some(x) => *x = (id, x.1.saturating_add(n), x.2.union(cols), x.3 || c),
            None => sum.push((id, n, cols, c)),
        }
    }
    let (mut have, mut here, mut floated): (Sum, Sum, Sum) = (vec![], vec![], vec![]);
    let mut need = 0u32;
    let mut pips: Vec<char> = vec![];
    for (part, list) in parts.iter().zip(lists) {
        if let Some((generic, x, _)) = part.mana() {
            need = need.saturating_add(generic + x.chars().count() as u32);
            pips.extend(x.chars());
        }
        if let Later::Gain(made) = part {
            floated.extend(made.iter().map(|&(k, n)| (Ident::Treasure, n, k.cols(), k == Kind::C)))
        }
        here.clear();
        for w in list {
            // (the most any of its abilities makes, in any of their colours)
            let (mut n, mut cols, mut c) = (w.amt.max(w.lent_n), w.colours(), may_be_c(g, w));
            if w.act.is_some() {
                let on = mana::activated(w);
                (n, cols, c) = (n.max(on.amt), cols.union(on.cols), c || may_be_c(g, &on));
            }
            add(&mut here, ident(w.src), n, cols, c);
        }
        for &(id, n, cols, c) in &here {
            match have.iter_mut().find(|x| x.0 == id) {
                Some(x) => *x = (id, x.1.max(n), x.2.union(cols), x.3 || c),
                None => have.push((id, n, cols, c)),
            }
        }
    }
    if appears > 0 {
        floated.push((Ident::Treasure, appears, Colors::from_letters("G"), false));
    }
    for (w, &n) in paid.0.iter().zip(paid.1) {
        if n > 0
            && let Some(x) = have.iter_mut().find(|x| x.0 == ident(w.src))
        {
            x.1 = x.1.saturating_sub(n);
        }
    }
    let mana = |of: Option<(Colors, bool)>| -> u32 {
        have.iter()
            .chain(&floated)
            .filter(|x| of.is_none_or(|(s, c)| x.2.intersects(s) || c && x.3))
            .fold(0, |a, x| a.saturating_add(x.1))
    };
    if mana(None) < need {
        return false;
    }
    let mut asked = pips.clone();
    asked.sort_unstable();
    asked.dedup();
    (1..1u32 << asked.len().min(6)).all(|set| {
        let of: String = asked.iter().enumerate().filter(|x| set >> x.0 & 1 == 1).map(|x| *x.1).collect();
        let (cols, c) = (Colors::from_letters(&of), of.contains('C'));
        mana(Some((cols, c))) as usize >= pips.iter().filter(|&&x| cols.has(x) || c && x == 'C').count()
    })
}

/// may this unit's mana pay a {C} (`mana::makes_c`, a pain land's {C} among them; a unit with no colours that stands
/// for any colour may not, which this leaves in: it is an upper bound)
fn may_be_c(g: &Game, w: &Unit) -> bool {
    // (a filter land fed by another land still has its own {T}: Add {C})
    w.cols.is_empty() || mana::makes_c(g, w) || crate::impls::colourless::makes_colourless(g, w)
}

/// what a payment leaves alone because another cost of the same cast takes it: cards in hand, permanents, Treasures
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub cards: Vec<CardId>,
    pub perms: Vec<PermId>,
    pub treasures: u32,
    /// permanents the cost taps: not even a land among them makes mana (one the cost sacrifices or returns may be
    /// tapped for mana first, so it is in `perms` only)
    pub tapped: Vec<PermId>,
}

/// runs `f` with `held` kept out of p's mana, besides what is held already
pub fn holding<R>(g: &mut Game, p: PlayerId, mut held: Held, f: impl FnOnce(&mut Game) -> R) -> R {
    if held == Held::default() {
        return f(g);
    }
    if let Some(h) = held_by(g, p) {
        held.cards.extend_from_slice(&h.cards);
        held.perms.extend_from_slice(&h.perms);
        held.tapped.extend_from_slice(&h.tapped);
        held.treasures += h.treasures;
    }
    let prev = set_held(g, p, Some(held));
    let r = f(g);
    set_held(g, p, prev);
    r
}

/// what is kept out of p's mana now
pub(crate) fn held_by(g: &Game, p: PlayerId) -> Option<&Held> {
    g.held.iter().find(|x| x.0 == p).map(|x| &x.1)
}

/// keeps `held` out of p's mana from now on (`None`: nothing); returns what was kept out of it
pub(crate) fn set_held(g: &mut Game, p: PlayerId, held: Option<Held>) -> Option<Held> {
    let prev = g.held.iter().position(|x| x.0 == p).map(|i| g.held.swap_remove(i).1);
    g.held.extend(held.map(|h| (p, h)));
    prev
}

/// the costs p's plan still has to pay
fn still_to_pay(g: &Game, p: PlayerId) -> Option<&[Later]> {
    g.later.iter().find(|x| x.0 == p && !x.1.is_empty()).map(|x| x.1.as_slice())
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
            if !mana::can_pay_spell_bare(g, p, c, cost, convoke) {
                return Ok(false);
            }
            let mut after = g.clone();
            after.log = None;
            Ok(mana::pay_spell_bare(&mut after, p, c, cost, convoke)?.ok() && left(&mut after)?)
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
    let held = Held { perms: perms.to_vec(), tapped: perms.to_vec(), ..Held::default() };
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
/// cast later is not exiled for mana now). `first` is the sources of the first, already read. Of the Treasures, all
/// alike, no more are listed than the whole plan could take: a search over a thousand of them takes seconds a run
fn sources(g: &Game, p: PlayerId, parts: &[Later], cards: &[CardId], first: Option<Vec<Unit>>) -> Vec<Vec<Unit>> {
    let mut first = first;
    let symbols: usize = parts
        .iter()
        .map(|part| part.mana().map_or(0, |(generic, pips, _)| (generic as usize).saturating_add(pips.len())))
        .fold(0, usize::saturating_add);
    parts
        .iter()
        .map(|part| {
            let Some((_, _, convoke)) = part.mana() else { return vec![] };
            let mut u = first.take().unwrap_or_else(|| mana::units_for(g, p, part.card(), convoke));
            u.retain(|w| !matches!(w.src, Source::HandCard(c) if cards.contains(&c)));
            // (a source with a cost of its own may take one more for that)
            let spare = 4 * (1 + u.iter().filter(|w| w.act.is_some()).count());
            let mut treasures = symbols.saturating_add(spare);
            u.retain(|w| {
                w.src != Source::Treasure || {
                    let listed = treasures > 0;
                    treasures = treasures.saturating_sub(1);
                    listed
                }
            });
            u
        })
        .collect()
}

/// a source tapped ahead of the others, and the colour its mana floats as (`None`: {C}, or one of each of its colours)
type Tap = (Unit, Option<char>);

/// a source whose output is read from the board (Gaea's Cradle, Priest of Titania, Mox Opal, a filter land): it may
/// have to be tapped before the others, its mana left in the pool (CR 601.2g: a mana ability may be activated while a
/// cost is paid, whatever it makes beyond it)
fn reads_board(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| {
        g.registry
            .get(c)
            .is_some_and(|i| i.dyn_mana_land.is_some() || i.dyn_mana_perm.is_some() || i.land_cols.is_some())
    })
}

/// a source that can be tapped ahead: a permanent of p's whose mana has no restriction and needs no choice between
/// abilities (one with a cost of its own is tapped ahead by that ability, which pays the cost: `tap_ahead`)
fn can_float(g: &Game, p: PlayerId, w: &Unit) -> Option<PermId> {
    let m = match w.src {
        Source::Land(l) if !mana::moon_land(g, l) => l,
        Source::Perm(m) => m,
        _ => return None,
    };
    let pl = g.player(p);
    let fits = (w.act.is_some() || w.amt > 0 && matches!(w.shape, Shape::Free | Shape::One | Shape::Each))
        && (pl.lands.contains(&m) || pl.perms.contains(&m))
        && g.perm(m).cd.is_some_and(|c| g.db.get(c).mana_restr == Restr::None);
    fits.then_some(m)
}

/// the colours such a source's mana may be floated as (one choice per colour: the pool holds no "black or green")
fn tints(w: &Unit) -> Vec<Option<char>> {
    let (w, both) = match w.act {
        // (a Signet makes one of each; a filter land either of them twice, or one of each)
        Some(act) => (mana::activated(w), matches!(act.spec.makes, Makes::Pair(_) | Makes::Either(_))),
        None => (*w, false),
    };
    if both {
        let either = w.act.is_some_and(|a| matches!(a.spec.makes, Makes::Either(_)));
        let mut of: Vec<Option<char>> = vec![None];
        if either {
            of.extend("WUBRG".chars().filter(|&c| w.cols.has(c)).map(Some));
        }
        return of;
    }
    if w.shape == Shape::Each || w.cols.is_empty() {
        return vec![None];
    }
    "WUBRG".chars().filter(|&c| w.cols.has(c)).map(Some).collect()
}

/// pays what the ability of `w`'s that has a cost of its own asks, from the other sources (CR 605.3a), leftovers floating.
/// false: they cannot pay it, and nothing is done
fn pay_activation(g: &mut Game, p: PlayerId, w: &Unit) -> Res<bool> {
    let Some(act) = w.act else { return Ok(true) };
    let mut u = mana::units_for(g, p, None, false);
    // (none of the source's own: a land is not sacrificed to pay for its own ability before it is tapped)
    let own = |x: Source| match x {
        Source::Land(l) | Source::RestrLand(l) | Source::SacLand(l) => Some(l),
        Source::Perm(m) => Some(m),
        x => match x {
            Source::LandAura(a) => g.perm(a).attached,
            _ => None,
        },
    };
    u.retain(|x| own(x.src) != own(w.src));
    let mut pips = String::new();
    for (c, &n) in "WUBRG".chars().zip(&act.pips) {
        pips.extend(std::iter::repeat_n(c, usize::from(n)));
    }
    // (a hybrid symbol: either colour)
    let hybrid: Vec<Option<char>> = match act.hybrid.is_empty() {
        true => vec![None],
        false => "WUBRG".chars().filter(|&c| act.hybrid.has(c)).map(Some).collect(),
    };
    let plan = hybrid.into_iter().find_map(|h| {
        let pips: String = pips.chars().chain(h).collect();
        mana::plan_pay(g, &u, u32::from(act.generic), &pips)
    });
    let Some((used, col)) = plan else { return Ok(false) };
    let u = mana::as_planned(&u, &col);
    for i in mana::spend_order(g, &u, &used, &col) {
        if used[i] == 0 {
            continue;
        }
        mana::spend_unit(g, p, u[i], used[i], &col[i])?;
        for (key, n) in mana::leftover_floats(g, p, &u, &used, &col, i, Colors::NONE) {
            g.player_mut(p).mana.add_key(key, n);
        }
    }
    if u.iter().any(|x| matches!(x.src, Source::LandAura(_))) {
        mana::land_aura_taps(g, p, &u, &used, &vec![vec![]; u.len()])?;
    }
    Ok(true)
}

/// taps such a source now: all it makes floats, and nothing is recorded as spent
fn tap_ahead(g: &mut Game, p: PlayerId, (w, tint): Tap) -> Res {
    let record = (g.mana_spent, g.mana_colored);
    // (an earlier tap of the same step may have tapped it, to pay for its own ability)
    if can_float(g, p, &w).is_some_and(|m| g.perm(m).tapped) || !pay_activation(g, p, &w)? {
        return Ok(());
    }
    // (what it makes now: a land sacrificed to pay for Cabal Coffers is a Swamp fewer)
    let now = match w.act {
        Some(_) => mana::units_for(g, p, None, false).into_iter().find(|x| x.src == w.src),
        None => Some(w),
    };
    let Some(w) = now.map(|x| mana::activated(&x)) else { return Ok(()) };
    mana::spend_unit(g, p, w, 0, &tint.map(String::from).unwrap_or_default())?;
    (g.mana_spent, g.mana_colored) = record;
    let mut float = |kind: Kind, n: u32| {
        g.player_mut(p).mana.add_key(Key { restr: Restr::None, kind, keep: Keep::Step }, n);
    };
    let kind = |c: char| Kind::of_leftover(Colors::from_letters(&c.to_string()));
    match tint {
        Some(c) => float(kind(c), w.amt),
        None if w.cols.is_empty() => float(Kind::C, w.amt),
        None => {
            let each = w.amt / w.cols.count().max(1);
            "WUBRG".chars().filter(|&c| w.cols.has(c)).for_each(|c| float(kind(c), each));
        }
    }
    Ok(())
}

/// has p a source whose mana ability has a cost of its own (a Signet, a filter land)? Its mana cannot be told apart
/// source by source (`every`), and tapping it ahead may be what keeps a later cost payable
fn costly(g: &Game, p: PlayerId) -> bool {
    mana::units_for(g, p, None, false).iter().any(|w| w.act.is_some())
}

/// the taps ahead worth trying on this board: the sources that read it, then those whose tapping changes what another
/// makes (a filter land's or Spire of Industry's colours, a mana creature for Quirion Ranger). Under Rain of Filth a land is
/// worth tapping before it is sacrificed: all of them that make one colour, at once
fn moves(g: &Game, p: PlayerId) -> Vec<Vec<Tap>> {
    let units = mana::units_for(g, p, None, false);
    let pl = g.player(p);
    let rain = crate::impls::t6_blue::rain_of_filth_active(g, p);
    let feeds = rain
        || pl.lands.iter().any(|&m| {
            !g.perm(m).tapped && g.perm(m).cd.and_then(|c| g.registry.get(c)).is_some_and(|i| i.land_cols.is_some())
        });
    let untaps = appears_later(g, p) > 0;
    let (mut first, mut rest, mut lands): (Vec<Vec<Tap>>, Vec<Vec<Tap>>, Vec<Tap>) = (vec![], vec![], vec![]);
    let mut seen: Vec<(Option<CardId>, Unit)> = vec![];
    // (a source with a cost of its own may have a plain ability too, Rugged Prairie's {C}: either can be tapped ahead)
    let plain = units.iter().filter(|w| w.act.is_some() && w.amt > 0 && w.shape != Shape::Filter);
    let plain: Vec<Unit> = plain.map(|&w| Unit { act: None, ..w }).collect();
    for w in units.iter().chain(&plain).copied() {
        let Some(m) = can_float(g, p, &w) else { continue };
        if matches!(w.src, Source::Land(_)) && tints(&w).len() == 1 {
            lands.push((w, tints(&w)[0]));
        }
        // (of two like permanents, one is tried)
        let like = (g.perm(m).cd, Unit { src: Source::Treasure, ..w });
        if seen.contains(&like) {
            continue;
        }
        seen.push(like);
        let reads = reads_board(g, m);
        if !(reads || untaps || feeds || w.act.is_some()) {
            continue;
        }
        let list = if reads { &mut first } else { &mut rest };
        list.extend(tints(&w).into_iter().map(|c| vec![(w, c)]));
    }
    if lands.len() > 1 && rain {
        first.push(lands);
    }
    first.append(&mut rest);
    first
}

/// the sources to tap ahead so that `parts`, which can't be paid as things stand, can: as few in a row as will do
fn ahead(
    g: &Game,
    p: PlayerId,
    parts: &[Later],
    cards: &[CardId],
    (full, steps): (bool, &mut u32),
) -> Option<Vec<Tap>> {
    // (nothing to try when the board has not the mana for it at all: {C} is left out, a filter land makes it only once
    // the land that feeds it is tapped)
    let loose: Vec<Later> = parts
        .iter()
        .map(|x| match x.mana() {
            Some((generic, pips, convoke)) => {
                let c = pips.matches('C').count() as u32;
                Later::Cost { card: x.card(), generic: generic + c, pips: pips.replace('C', ""), convoke }
            }
            None => x.clone(),
        })
        .collect();
    if !enough(g, &loose, &sources(g, p, parts, cards, None), (&[], &[]), appears_later(g, p)) {
        return None;
    }
    // (tapping ahead matters only to a source that reads the board, to one that appears once another is tapped, and to
    // lands that can be sacrificed)
    let pl = g.player(p);
    let matters = costly(g, p)
        || appears_later(g, p) > 0
        || crate::impls::t6_blue::rain_of_filth_active(g, p)
        || pl.lands.iter().chain(&pl.perms).any(|&m| !g.perm(m).tapped && reads_board(g, m));
    if !matters {
        return None;
    }
    let mut tries = AHEAD_TRIES;
    let mut path = vec![];
    deeper(&trial(g, p), p, parts, cards, &mut path, &mut vec![], (&mut tries, full, steps)).then_some(path)
}

/// `ahead` from the board `at`, reached by the taps in `path`: every one more tap first, then each of them further
fn deeper(
    at: &Game,
    p: PlayerId,
    parts: &[Later],
    cards: &[CardId],
    path: &mut Vec<Tap>,
    seen: &mut Vec<Vec<String>>,
    (tries, full, steps): (&mut u32, bool, &mut u32),
) -> bool {
    let mut next = vec![];
    for step in moves(at, p) {
        // (a source's own ability with a cost and its plain one are two taps)
        let mut key: Vec<String> =
            path.iter().chain(&step).map(|x| format!("{:?}{:?}{}", x.0.src, x.1, x.0.act.is_some())).collect();
        key.sort_unstable();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if *tries == 0 || *steps < COPY_STEPS {
            *steps = if *tries == 0 { *steps } else { 0 };
            return false;
        }
        *tries -= 1;
        *steps -= COPY_STEPS;
        let mut t = at.clone();
        if step.iter().any(|&x| tap_ahead(&mut t, p, x).is_err()) {
            continue;
        }
        let lists = sources(&t, p, parts, cards, None);
        let mut search = Search { steps: *steps, full, ..Search::new(&t, p, parts) };
        let paid = search.solve(&t, parts, &lists).is_some();
        *steps = search.steps;
        if paid {
            path.extend(step);
            return true;
        }
        next.push((t, step));
    }
    if path.len() + 1 >= AHEAD_DEPTH {
        return false;
    }
    for (t, step) in next {
        let len = path.len();
        path.extend(step);
        if deeper(&t, p, parts, cards, path, seen, (&mut *tries, full, &mut *steps)) {
            return true;
        }
        path.truncate(len);
    }
    false
}

/// before p pays {generic} + `pips` with more of a plan to come: the sources that have to be tapped ahead of the
/// others are (`ahead`)
pub(crate) fn float_first(g: &mut Game, p: PlayerId, generic: u32, pips: &str, convoke: bool) -> Res {
    let Some(rest) = still_to_pay(g, p) else { return Ok(()) };
    if !dependent(g, p) && !costly(g, p) {
        return Ok(());
    }
    let now = Later::Cost { card: mana::paying(g), generic, pips: pips.to_string(), convoke };
    let parts: Vec<Later> = std::iter::once(now).chain(rest.iter().cloned()).collect();
    let taps = limited(g, p, &parts, |search| {
        let lists = sources(g, p, &parts, &search.cards, None);
        if search.solve(g, &parts, &lists).is_some() {
            return Some(vec![]);
        }
        ahead(g, p, &parts, &search.cards, (search.full, &mut search.steps))
    });
    for tap in taps.unwrap_or_default() {
        tap_ahead(g, p, tap)?;
    }
    Ok(())
}

/// can `parts` be paid, one after another, from what p has now?
pub fn payable(g: &Game, p: PlayerId, parts: &[Later]) -> bool {
    if crate::human::is_human(g, p) {
        let (mut gn, mut pips) = (0, String::new());
        for (generic, x, _) in parts.iter().filter_map(Later::mana) {
            gn += generic;
            pips.push_str(x);
        }
        return mana::can_pay(g, p, gn, &pips, false);
    }
    limited(g, p, parts, |search| {
        let lists = sources(g, p, parts, &search.cards, None);
        let paid = search.solve(g, parts, &lists).is_some()
            || (search.reread || costly(g, p))
                && ahead(g, p, parts, &search.cards, (search.full, &mut search.steps)).is_some();
        paid.then_some(())
    })
    .is_some()
}

/// whether p can pay an optional {generic} (a tax an opponent's permanent asks for) and still pay what is held for later
/// (`keeping`). True when nothing is held, or what is held can't be paid anyway
pub fn spares(g: &Game, p: PlayerId, generic: u32) -> bool {
    let Some(rest) = still_to_pay(g, p) else { return true };
    if !payable(g, p, rest) {
        return true;
    }
    let parts: Vec<Later> = std::iter::once(Later::ability(generic, "")).chain(rest.iter().cloned()).collect();
    payable(g, p, &parts)
}

/// which sources of `u` pay {generic} + `pips` now so that what `Game::later` holds for p can still be paid. None: no
/// such payment (or nothing is held): the planner's own pick is made
pub(crate) fn choose(g: &Game, p: PlayerId, u: &[Unit], generic: u32, pips: &str, convoke: bool) -> Option<Choice> {
    let rest = still_to_pay(g, p)?;
    let now = Later::Cost { card: mana::paying(g), generic, pips: pips.to_string(), convoke };
    let parts: Vec<Later> = std::iter::once(now).chain(rest.iter().cloned()).collect();
    // (the first list is read without the later cards' Spirit Guides: its indices are those of `u`)
    let (mut ch, lists) = limited(g, p, &parts, |search| {
        search.paying = true;
        let lists = sources(g, p, &parts, &search.cards, Some(u.to_vec()));
        let mut found = search.solve(g, &parts, &lists);
        // the whole plan is not payable (a later cost counts on mana not made yet): as much of its start as is
        for n in (2..parts.len()).rev() {
            if found.is_some() {
                break;
            }
            (search.budget, search.ways) = (BUDGET, WAYS);
            found = search.solve(g, &parts[..n], &lists[..n]);
        }
        // (no start of it either: the later costs' generic mana may come from what the plan does not say, a loop's; their
        // colours are still kept where they can be)
        if found.is_none() && parts.len() > 1 {
            let mut colours = parts.clone();
            for part in &mut colours[1..] {
                if let Some((_, pips, convoke)) = part.mana() {
                    *part = Later::Cost { card: part.card(), generic: 0, pips: pips.to_string(), convoke };
                }
            }
            (search.budget, search.ways) = (BUDGET, WAYS);
            found = search.solve(g, &colours, &lists);
        }
        found.map(|ch| (ch, lists))
    })?;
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
    Some(Choice { used, col, keep, price: ch.price })
}

/// `hold_for` for the spell's own additional cost: what the payment of its mana leaves alone so that it can be paid
pub(crate) fn leaving_extra(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> Res<Option<Held>> {
    hold_for(g, p, c, cost, convoke, |g| Ok(crate::engine::cast::extra_payable(g, p, c)))
}

/// run `f` with `rest` held for p: every payment p makes in it keeps `rest` payable where it can. What was held before
/// is still to be paid after `rest`
pub fn keeping<T>(g: &mut Game, p: PlayerId, rest: Vec<Later>, f: impl FnOnce(&mut Game) -> T) -> T {
    let prev = g.later.iter().position(|x| x.0 == p).map(|i| g.later.swap_remove(i).1);
    let mut held = rest;
    held.extend(prev.iter().flatten().cloned());
    g.later.push((p, held));
    let out = f(g);
    g.later.retain(|x| x.0 != p);
    g.later.extend(prev.map(|x| (p, x)));
    out
}

/// Pay `now`, one cost of a plan whose later costs are `rest`: a payment after which the rest can still be paid. Nothing
/// is paid when there is none.
pub fn pay_part(g: &mut Game, p: PlayerId, now: &Later, rest: &[Later]) -> Res<Paid> {
    if now.mana().is_none() {
        return Ok(Paid(true));
    }
    let parts: Vec<Later> = std::iter::once(now.clone()).chain(rest.iter().cloned()).collect();
    if !payable(g, p, &parts) {
        return Ok(Paid(false));
    }
    keeping(g, p, rest.to_vec(), |g| match now {
        Later::Spell { card, cost, convoke } => mana::pay_spell(g, p, *card, cost, *convoke),
        Later::Cost { card, generic, pips, convoke } => {
            debug_assert!(card.is_none(), "a spell of a plan is a `Later::Spell`");
            mana::pay(g, p, *generic, pips, *convoke)
        }
        Later::Gain(_) => Ok(Paid(true)),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// at the step limit the answer is the planner's own picks, not a refusal
    #[test]
    fn the_step_limit_never_refuses_a_plain_plan() {
        let mut g = crate::testkit::table_with(&["marwyn-mono-green-elves", "krenko-mono-red-goblins"], 1, 40);
        let p = PlayerId(0);
        crate::testkit::lands(&mut g, p, "Forest", 2, false);
        let parts = [Later::ability(0, "G"), Later::ability(0, "G")];
        TRIAL.set(Some(0));
        let said = payable(&g, p, &parts);
        TRIAL.set(None);
        assert!(said);
    }
    #[test]
    fn an_exhausted_trial_preserves_dependent_mana() {
        let mut g = crate::testkit::table_with(&["sisay-legends-toolbox", "krenko-mono-red-goblins"], 1, 40);
        let p = PlayerId(0);
        crate::testkit::lands(&mut g, p, "Gaea's Cradle", 1, false);
        let elf = crate::testkit::perm(&mut g, p, "Elvish Mystic");
        g.perm_mut(elf).sick = false;
        crate::engine::zones::make_tokens(
            &mut g,
            p,
            crate::engine::zones::Tokens {
                n: 2,
                types: vec!["eldrazi", "scion"],
                color: Some(Colors::NONE),
                ..crate::engine::zones::Tokens::new(1, 1)
            },
        )
        .unwrap();
        let parts = [Later::ability(0, "CC"), Later::ability(0, "GGG")];
        TRIAL.set(Some(0));
        assert!(payable(&g, p, &parts));
        assert!(pay_part(&mut g, p, &parts[0], &parts[1..]).unwrap().ok());
        assert!(payable(&g, p, &parts[1..]));
        TRIAL.set(None);
    }

    /// every share of a plan, on random boards of filter lands, Signets, Talismans and Mishra's Workshop: no source gives
    /// more than it makes (CR 107.5), and mana that may not pay for abilities activates nothing (CR 106.6)
    #[test]
    fn no_share_takes_more_than_a_source_makes() {
        const LANDS: [&str; 5] = ["Plains", "Mountain", "Island", "Rugged Prairie", "Cascade Bluffs"];
        const ROCKS: [&str; 4] = ["Boros Signet", "Dimir Signet", "Talisman of Conviction", "Izzet Signet"];
        let p = PlayerId(0);
        let mut seed = 0x2027_0101_u64;
        let mut roll = move |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        let mut shares = 0;
        for _ in 0..2000 {
            let mut g = crate::testkit::table_with(&["sisay-legends-toolbox", "krenko-mono-red-goblins"], 1, 40);
            let mut names = vec![];
            for n in LANDS.into_iter().chain(["Mishra's Workshop"]) {
                if roll(3) == 0 {
                    crate::testkit::lands(&mut g, p, n, 1, false);
                    names.push(n);
                }
            }
            for n in ROCKS {
                if roll(3) == 0 {
                    let m = crate::testkit::perm(&mut g, p, n);
                    g.perm_mut(m).sick = false;
                    names.push(n);
                }
            }
            let mut parts = vec![];
            for _ in 0..2 + roll(2) {
                let pips = ["", "R", "W", "U", "B", "RW", "UR", "WW"][roll(8) as usize];
                parts.push(Later::ability(roll(3) as u32, pips));
            }
            if roll(4) == 0 {
                parts.insert(1, Later::Gain(vec![(Kind::R, 1)]));
            }
            let mut search = Search::new(&g, p, &parts);
            let lists = sources(&g, p, &parts, &search.cards, None);
            let u = &lists[0];
            let rival = mana::rivals(u);
            for ch in search.split(&g, &parts, u, &mut vec![false; u.len()]) {
                shares += 1;
                let tapped = mana::as_planned(u, &ch.col);
                for (i, w) in tapped.iter().enumerate() {
                    let what = format!("{names:?} {parts:?}: {:?} takes {} and {:?}", w.src, ch.used[i], ch.col[i]);
                    assert!(ch.used[i] <= w.amt, "{what}");
                    assert!(ch.used[i] == 0 || !mana::rival_used(&rival, &ch.used, i), "{what}");
                    let activates = ch.col[i].chars().any(mana::activation_pip);
                    assert!(!activates || mana::pays_abilities(&g, &u[i]), "{what}");
                }
            }
        }
        assert!(shares > 500, "too few shares: {shares}");
    }
}
