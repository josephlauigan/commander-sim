//! The huplan_plain(self.m, generic, pips).map(|m| Left { m, k: None, art })an seat's mana pool: tap sources yourself, pay costs from the pool, and the pool empties between steps
//! (Python's `play/mana.py`).
//!
//! The AI seats keep the engine's automatic payment (`engine::mana::pay`). A tapped source goes through
//! `engine::mana::spend_unit`, so pain lands, Treasures and on-tap triggers behave exactly as they do for the AI.

use crate::cards::Types;
use crate::engine::mana::{Shape, Source, Unit, human_sources, spend_unit};
use crate::engine::pool::Kind;
use crate::engine::values::has_type;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

pub const COLOURS: &str = "WUBRGC";
/// any colour, but only for creature spells / creatures of a named type
pub const RESTRICTED_LANDS: [&str; 1] = ["Secluded Courtyard"];

fn idx(c: char) -> Option<usize> {
    COLOURS.find(c)
}

fn colour_name(c: char) -> String {
    match c {
        'W' => "white",
        'U' => "blue",
        'B' => "black",
        'R' => "red",
        'G' => "green",
        'C' => "colourless",
        _ => return c.to_string(),
    }
    .to_string()
}

/// What is being paid for now: a card, or a creature whose ability it is (restricted mana's test; Python's
/// `mana.SPENDING`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spending {
    Card(CardId),
    Perm(PermId),
}

/// Mana you have made and not spent. `m[6]` is mana of any colour the engine adds for you (rituals and similar).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ManaPool {
    /// W U B R G C, then any
    pub m: [u32; 7],
    /// restricted mana (Secluded Courtyard), by colour: for creature spells of type `ktype`
    pub k: [u32; 6],
    pub ktype: Option<Sym>,
    /// colourless from Karn, Legacy Reforged: not for nonartifact spells, and it stays all turn (`empty` leaves it)
    pub art: u32,
    /// Klauth: any colour, only for spells, kept until the turn ends.
    pub spell: u32,
    /// Rivaz: coloured mana only for Dragon creature spells, separate from a land's chosen type.
    pub dragon: [u32; 5],
    /// Herd Heirloom: coloured mana only for creature spells, separate from a land's chosen type.
    pub creature: [u32; 5],
    /// Eldrazi Temple: {C} only for colourless Eldrazi spells and abilities of colourless Eldrazi (empties as the step ends).
    pub eldrazi: u32,
    /// Shrine of the Forsaken Gods: {C} only for colourless spells (empties as the step ends).
    pub cless: u32,
    pub spending: Option<Spending>,
}

/// the pool left after a payment
struct Left {
    m: [u32; 7],
    k: Option<[u32; 6]>,
    art: u32,
    spell: u32,
    dragon: [u32; 5],
    creature: [u32; 5],
    eldrazi: u32,
    cless: u32,
}

fn plan_plain(mut m: [u32; 7], generic: u32, pips: &str) -> Option<[u32; 7]> {
    for c in pips.chars() {
        match idx(c) {
            Some(i) if m[i] > 0 => m[i] -= 1,
            _ if c != 'C' && m[6] > 0 => m[6] -= 1, // "any colour" mana is never {C}
            _ => return None,
        }
    }
    let mut need = generic;
    let mut order: Vec<usize> = vec![5];
    let mut wubrg: Vec<usize> = (0..5).collect();
    wubrg.sort_by_key(|&i| std::cmp::Reverse(m[i])); // stable, like Python's sorted(key=-m[c])
    order.extend(wubrg);
    order.push(6);
    for i in order {
        let k = m[i].min(need);
        m[i] -= k;
        need -= k;
        if need == 0 {
            break;
        }
    }
    (need == 0).then_some(m)
}

impl ManaPool {
    pub fn add(&mut self, colour: char, n: u32) {
        match idx(colour) {
            Some(i) => self.m[i] += n,
            None => self.m[6] += n, // 'A'
        }
    }

    pub fn add_restricted(&mut self, colour: char, n: u32, ctype: Sym) {
        self.k[idx(colour).unwrap()] += n;
        self.ktype = Some(ctype);
    }

    pub fn total(&self) -> u32 {
        self.m.iter().sum::<u32>()
            + self.k.iter().sum::<u32>()
            + self.art
            + self.spell
            + self.dragon.iter().sum::<u32>()
            + self.creature.iter().sum::<u32>()
            + self.eldrazi
            + self.cless
    }

    pub fn empty(&mut self) {
        self.m = [0; 7];
        self.k = [0; 6];
        self.dragon = [0; 5];
        self.creature = [0; 5];
        self.eldrazi = 0;
        self.cless = 0;
    }

    /// {B}{B}{C} style: coloured mana, then colourless, then any-colour ({3} would read as generic mana)
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, c) in COLOURS.chars().enumerate() {
            for _ in 0..self.m[i] {
                out.push_str(&format!("{{{c}}}"));
            }
        }
        if self.m[6] > 0 {
            out.push_str(&format!(" +{} any", self.m[6]));
        }
        if self.dragon.iter().any(|&n| n > 0) {
            out.push_str(" +");
            for (i, c) in "WUBRG".chars().enumerate() {
                for _ in 0..self.dragon[i] {
                    out.push_str(&format!("{{{c}}}"));
                }
            }
            out.push_str(" for Dragon creature spells");
        }
        if self.creature.iter().any(|&n| n > 0) {
            out.push_str(" +");
            for (i, c) in "WUBRG".chars().enumerate() {
                for _ in 0..self.creature[i] {
                    out.push_str(&format!("{{{c}}}"));
                }
            }
            out.push_str(" for creature spells");
        }
        if self.eldrazi > 0 {
            out.push_str(&format!(
                " +{} for colorless Eldrazi spells and abilities",
                "{C}".repeat(self.eldrazi as usize)
            ));
        }
        if self.cless > 0 {
            out.push_str(&format!(" +{} for colorless spells", "{C}".repeat(self.cless as usize)));
        }
        if self.spell > 0 {
            out.push_str(&format!(" +{} any colour for spells (until end of turn)", self.spell));
        }
        if self.art > 0 {
            out.push_str(&format!(" +{} for artifact spells and abilities", self.art));
        }
        if self.k.iter().any(|&x| x > 0) {
            out.push_str(" +");
            for (i, c) in COLOURS.chars().enumerate() {
                for _ in 0..self.k[i] {
                    out.push_str(&format!("{{{c}}}"));
                }
            }
            out.push_str(&format!(" for {} creature spells", super::legal::title(self.ktype.unwrap_or("the named"))));
        }
        if out.is_empty() { "empty".into() } else { out }
    }

    /// may the restricted mana pay for what is being paid for now
    fn k_ok(&self, g: &Game, owner: PlayerId) -> bool {
        let (Some(x), Some(t)) = (self.spending, self.ktype) else { return false };
        if !self.k.iter().any(|&n| n > 0) {
            return false;
        }
        match x {
            Spending::Perm(m) => g.is_creature(m) && has_type(g, m, t),
            Spending::Card(c) => g.db.get(c).creature && crate::impls::galadriel::card_is(g, owner, c, t),
        }
    }

    /// may the Temple's {C}{C} (colourless Eldrazi spells and abilities) and the Shrine's (colourless spells) be spent on
    /// what is being paid for now
    fn restricted_ok(&self, g: &Game) -> (bool, bool) {
        let eldrazi_ok = match self.spending {
            Some(Spending::Card(c)) => crate::impls::colourless::colourless_eldrazi(g.db.get(c)),
            Some(Spending::Perm(m)) => crate::engine::chars::colors(g, m).is_empty() && has_type(g, m, "eldrazi"),
            None => false,
        };
        let cless_ok =
            matches!(self.spending, Some(Spending::Card(c)) if crate::impls::colourless::colourless_spell(g.db.get(c)));
        (eldrazi_ok, cless_ok)
    }

    /// may the artifact-only mana (Karn) pay for what is being paid for now: anything but a nonartifact spell
    fn art_ok(&self, g: &Game) -> bool {
        match self.spending {
            Some(Spending::Card(c)) => g.db.get(c).types.has(crate::cards::Types::ARTIFACT),
            _ => true,
        }
    }

    /// The pool left after paying {generic}+pips, or None if it can't: each coloured pip from its own colour
    /// (any-colour mana last); generic from colourless first, then the most plentiful colour, then any-colour.
    /// Restricted mana (Secluded Courtyard) is spent first when it may be.
    fn plan(&self, g: &Game, owner: PlayerId, generic: u32, pips: &str) -> Option<Left> {
        let mut k = self.k_ok(g, owner).then_some(self.k);
        let mut dragon = self.dragon;
        let dragon_ok = matches!(self.spending, Some(Spending::Card(c))
            if g.db.get(c).creature && crate::impls::galadriel::card_is(g, owner, c, "dragon"));
        let mut creature = self.creature;
        let creature_ok = matches!(self.spending, Some(Spending::Card(c)) if g.db.get(c).creature);
        let mut spell = self.spell;
        let spell_ok = matches!(self.spending, Some(Spending::Card(_)));
        // Eldrazi Temple's and the Shrine's restricted {C}: colourless Eldrazi spells (or an ability of a colourless Eldrazi),
        // colourless spells; Karn's colourless mana pays {C} pips too (it is {C}) wherever it may be spent at all
        let (eldrazi_ok, cless_ok) = self.restricted_ok(g);
        let (mut eldrazi, mut cless) = (self.eldrazi, self.cless);
        let art_ok = self.art_ok(g);
        let mut art = self.art;
        let mut plain = self.m;
        let mut covered = String::new();
        let mut uncovered = String::new();
        for c in pips.chars() {
            if let Some(k) = k.as_mut()
                && let Some(i) = idx(c)
                && k[i] > 0
            {
                k[i] -= 1;
            } else if dragon_ok
                && let Some(i) = idx(c).filter(|&i| i < 5)
                && dragon[i] > 0
            {
                dragon[i] -= 1;
            } else if creature_ok
                && let Some(i) = idx(c).filter(|&i| i < 5)
                && creature[i] > 0
            {
                creature[i] -= 1;
            } else if c == 'C' && eldrazi_ok && eldrazi > 0 {
                eldrazi -= 1;
            } else if c == 'C' && cless_ok && cless > 0 {
                cless -= 1;
            } else if c == 'C' && art_ok && art > 0 {
                art -= 1;
            } else if let Some(i) = idx(c)
                && plain[i] > 0
            {
                plain[i] -= 1;
                covered.push(c);
            } else {
                uncovered.push(c);
            }
        }
        // Use flexible restricted mana for pips the plain colours cannot cover first, then any other pips.
        let mut rest = String::new();
        for c in uncovered.chars().chain(covered.chars()) {
            if spell_ok && c != 'C' && spell > 0 {
                spell -= 1;
            } else {
                rest.push(c);
            }
        }
        let mut need = generic;
        if let Some(k) = k.as_mut() {
            for n in k {
                let used = (*n).min(need);
                *n -= used;
                need -= used;
            }
        }
        if dragon_ok {
            for n in &mut dragon {
                let used = (*n).min(need);
                *n -= used;
                need -= used;
            }
        }
        if creature_ok {
            for n in &mut creature {
                let used = (*n).min(need);
                *n -= used;
                need -= used;
            }
        }
        for (ok, n) in [(eldrazi_ok, &mut eldrazi), (cless_ok, &mut cless)] {
            let used = if ok { (*n).min(need) } else { 0 };
            *n -= used;
            need -= used;
        }
        let used_spell = if spell_ok { spell.min(need) } else { 0 };
        spell -= used_spell;
        need -= used_spell;
        let used_art = if art_ok { art.min(need) } else { 0 };
        art -= used_art;
        let m = plan_plain(self.m, need - used_art, &rest)?;
        Some(Left { m, k, art, spell, dragon, creature, eldrazi, cless })
    }

    pub fn can_pay(&self, g: &Game, owner: PlayerId, generic: u32, pips: &str) -> bool {
        self.plan(g, owner, generic, pips).is_some()
    }

    pub fn pay(&mut self, g: &Game, owner: PlayerId, generic: u32, pips: &str) -> bool {
        match self.plan(g, owner, generic, pips) {
            None => false,
            Some(l) => {
                self.m = l.m;
                self.art = l.art;
                self.spell = l.spell;
                self.dragon = l.dragon;
                self.creature = l.creature;
                self.eldrazi = l.eldrazi;
                self.cless = l.cless;
                if let Some(k) = l.k {
                    self.k = k;
                }
                true
            }
        }
    }

    /// in words, what the pool lacks for this cost (for the error message)
    pub fn missing(&self, g: &Game, generic: u32, pips: &str) -> String {
        let mut m = self.m;
        let mut spell = if matches!(self.spending, Some(Spending::Card(_))) { self.spell } else { 0 };
        // the Temple's and Shrine's restricted {C}{C} count when what is being paid for may spend them (as `plan` does)
        let (eldrazi_ok, cless_ok) = self.restricted_ok(g);
        let (mut eldrazi, mut cless) =
            (if eldrazi_ok { self.eldrazi } else { 0 }, if cless_ok { self.cless } else { 0 });
        let mut short = vec![];
        for c in pips.chars() {
            match idx(c) {
                _ if c == 'C' && eldrazi > 0 => eldrazi -= 1,
                _ if c == 'C' && cless > 0 => cless -= 1,
                Some(i) if m[i] > 0 => m[i] -= 1,
                _ if c != 'C' && spell > 0 => spell -= 1,
                _ if c != 'C' && m[6] > 0 => m[6] -= 1, // "any colour" mana is never {C}
                _ => short.push(format!("{{{c}}}")),
            }
        }
        let left: u32 = m.iter().sum::<u32>() + spell + eldrazi + cless;
        if generic > left {
            short.insert(0, format!("{{{}}}", generic - left));
        }
        short.concat()
    }

    /// 'is empty' / 'has {B}{B}', for messages
    pub fn has_text(&self) -> String {
        if self.total() == 0 { "is empty".into() } else { format!("has {}", self.text()) }
    }
}

/// The pool with the engine's floating mana (rituals, Birgi, Lion's Eye Diamond) added, without changing the game.
/// Python's `_gather_floating` moves it into the pool for good; `gather_floating` does that.
fn gathered(g: &Game, p: PlayerId) -> ManaPool {
    let pl = g.player(p);
    let mut pool = pl.pool.clone();
    let f = &pl.mana;
    pool.art += f.art();
    pool.spell += f.spell();
    if pool.spending.is_none() {
        pool.spending = g.pay_for.map(Spending::Card);
    }
    for c in ['R', 'U', 'C', 'A', 'G', 'B', 'W'] {
        pool.add(c, f.get(Kind::of_letter(c)));
    }
    pool
}

pub fn gather_floating(g: &mut Game, p: PlayerId) {
    let mut pool = gathered(g, p);
    pool.spending = g.player(p).pool.spending;
    let pl = g.player_mut(p);
    pl.pool = pool;
    pl.mana.clear(); // all of it is in the person's pool now (a person never floats a restricted leftover)
}

pub fn pool_can_pay(g: &Game, p: PlayerId, generic: u32, pips: &str) -> bool {
    gathered(g, p).can_pay(g, p, generic, pips)
}

pub fn cost_text(generic: u32, pips: &str) -> String {
    let mut s = String::new();
    if generic > 0 {
        s.push_str(&format!("{{{generic}}}"));
    }
    for c in pips.chars() {
        s.push_str(&format!("{{{c}}}"));
    }
    if s.is_empty() { "{0}".into() } else { s }
}

fn problem(g: &Game, pool: &ManaPool, generic: u32, pips: &str) -> String {
    format!(
        "It costs {}; your mana pool {}. Missing {}.",
        cost_text(generic, pips),
        pool.has_text(),
        pool.missing(g, generic, pips)
    )
}

/// what p owes of `generic` + `pips`, asked for casting c: all of it, or, cast without paying its mana cost
/// (`Game::waived`), only the cost increases and what is added to the mana cost (CR 118.9d)
pub(super) fn owed(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> (u32, String) {
    if g.waived != Some((p, c)) {
        return (generic, pips.to_string());
    }
    let (cg, cp) = crate::engine::mana::cost_of(g, p, c);
    let mut more = pips.to_string();
    for x in cp.chars() {
        if let Some(i) = more.find(x) {
            more.remove(i);
        }
    }
    (crate::engine::altcost::tax(g, p, c) + generic.saturating_sub(cg), more)
}

/// None if p's pool can pay this now, else the reason (nothing is spent).
pub fn card_cost_problem(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Option<String> {
    let (generic, pips) = owed(g, p, c, generic, pips);
    let pips = pips.as_str();
    let mut pool = gathered(g, p);
    pool.spending = Some(Spending::Card(c));
    (!pool.can_pay(g, p, generic, pips)).then(|| problem(g, &pool, generic, pips))
}

/// Pay only the mana cost of casting c, without carrying that context into its resolution.
pub fn pay_card_from_pool(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Option<String> {
    let (generic, pips) = owed(g, p, c, generic, pips);
    let pips = pips.as_str();
    let before = gathered(g, p);
    let prev = g.player_mut(p).pool.spending.replace(Spending::Card(c));
    let result = pay_from_pool(g, p, generic, pips);
    g.player_mut(p).pool.spending = prev;
    if result.is_none() {
        let colored = |pool: &ManaPool| {
            pool.m[..5].iter().sum::<u32>()
                + pool.m[6]
                + pool.k[..5].iter().sum::<u32>()
                + pool.spell
                + pool.dragon.iter().sum::<u32>()
                + pool.creature.iter().sum::<u32>()
        };
        let after = &g.player(p).pool;
        let spent = before.total().saturating_sub(after.total());
        let colored_spent = colored(&before) > colored(after);
        // A cast starts a fresh record; subsequent X and additional-cost payments add to it.
        g.mana_spent += spent;
        g.mana_colored |= colored_spent;
    }
    result
}

/// Affordability of an ability's cost, including a person's independent K'rrik choices.
pub fn ability_cost_problem(g: &Game, p: PlayerId, generic: u32, pips: &str) -> Option<String> {
    if !crate::engine::mana::ability_payments(g, p, generic, pips, 0, false).is_empty() {
        return None;
    }
    cost_problem(g, p, generic, pips).or_else(|| Some("You can't pay the life cost.".into()))
}

pub fn pay_ability_from_pool(g: &mut Game, p: PlayerId, generic: u32, pips: &str) -> Res<Option<String>> {
    if pips.contains('B') && crate::impls::krrik::out(g, p) {
        return Ok((!crate::engine::mana::pay_ability(g, p, generic, pips, 0, false)?)
            .then(|| "Payment cancelled or unaffordable.".into()));
    }
    Ok(pay_from_pool(g, p, generic, pips))
}

pub fn cost_problem(g: &Game, p: PlayerId, generic: u32, pips: &str) -> Option<String> {
    let pool = gathered(g, p);
    if pool.can_pay(g, p, generic, pips) {
        return None;
    }
    Some(problem(g, &pool, generic, pips))
}

/// Pay a cost from p's pool and the engine's floating mana (rituals). Returns None, or the reason it can't.
pub fn pay_from_pool(g: &mut Game, p: PlayerId, generic: u32, pips: &str) -> Option<String> {
    gather_floating(g, p);
    let mut pool = std::mem::take(&mut g.player_mut(p).pool);
    let prev = pool.spending;
    if pool.spending.is_none() {
        pool.spending = g.pay_for.map(Spending::Card);
    }
    let ok = pool.pay(g, p, generic, pips);
    let why = if ok { None } else { Some(problem(g, &pool, generic, pips)) };
    pool.spending = prev;
    g.player_mut(p).pool = pool;
    why
}

/// A step ends: ordinary mana empties; Karn and Klauth mana stay until the turn ends.
pub fn empty_pools(g: &mut Game) {
    for p in g.players.iter_mut() {
        p.pool.empty();
    }
}

// ------------------------------------------------------------------ sources
/// One thing p can tap (or sacrifice) for mana now. `id` indexes the engine's mana units and is only valid until the
/// next change to the board.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceInfo {
    pub id: usize,
    pub name: String,
    pub colours: String,
    pub amount: u32,
    /// Secluded Courtyard: the creature type its mana is restricted to
    pub restricted: Option<Sym>,
    pub treasure: bool,
    /// tapping it sacrifices a permanent (Priest of Yawgmoth): never tapped for you by the automatic payment, and a
    /// Priest's entries are alternatives (one tap, one artifact)
    pub sacrifice: bool,
    /// a pair (a Karoo, a Signet): tapping it makes one mana of each of its colours, so there is nothing to choose
    pub pair: bool,
    /// the index among p's lands / permanents, for the browser
    pub land: Option<usize>,
    pub perm: Option<usize>,
}

/// engine units that are already floating mana, not sources to tap (Python's FLOATS left out the black one, which
/// was then offered as a source "FB")
fn is_float(s: Source) -> bool {
    matches!(s, Source::Pool(_))
}

/// the colours unit u can make; painlands and Talismans can also make colourless, without the pain
fn unit_colours(g: &Game, u: &Unit) -> String {
    let mut cols: String = "WUBRG".chars().filter(|&c| u.cols.has(c)).collect();
    if cols.is_empty() {
        // no colours: {C}, unless the unit stands for "any colour" in a colourless-identity deck (Mox Diamond, Lotus Petal, a
        // Treasure): that is one mana of any colour, never {C} (E3a)
        if crate::impls::colourless::makes_colourless(g, u) {
            cols.push('C');
        } else {
            cols.push_str("WUBRG");
        }
    }
    if matches!(u.shape, Shape::Alt(a) if a.is_empty() && u.amt >= 2) {
        cols.push('C'); // Leyline of the Guildpact on Ancient Tomb: its own {C}{C} or one mana of any colour
    }
    let cd = match u.src {
        Source::Land(l) => Some(g.perm(l).card()),
        Source::Perm(m) => g.perm(m).cd,
        _ => None,
    };
    if let Some(cd) = cd
        && g.db.get(cd).tag(Tag::Pain)
        && !cols.contains('C')
    {
        cols.push('C');
    }
    cols
}

fn restricted_type(g: &Game, src: Source) -> Option<Sym> {
    if let Source::Perm(m) = src
        && g.perm(m).cd.is_some_and(|c| g.db.get(c).mana_restr == crate::engine::pool::Restr::DragonCreature)
    {
        return Some("dragon");
    }
    if let Source::Perm(m) = src
        && g.perm(m).cd.is_some_and(|c| g.db.get(c).mana_restr == crate::engine::pool::Restr::CreatureSpell)
    {
        return Some("creature"); // Herd Heirloom: any creature spell
    }
    let Source::Land(l) = src else { return None };
    let land = g.perm(l);
    if !RESTRICTED_LANDS.contains(&&*g.db.get(land.card()).name) {
        return None;
    }
    match land.data.get(DataKey::Ctype) {
        Some(Val::Str(s)) => Some(s),
        _ => None,
    }
}

fn source_name(g: &Game, src: Source) -> String {
    match src {
        Source::Treasure => "a Treasure".into(),
        Source::Land(l) | Source::RestrLand(l) => g.db.get(g.perm(l).card()).name.to_string(),
        Source::Perm(m) | Source::Scion(m) | Source::Quirion(_, m) | Source::Symbiote(_, m, _) => {
            g.perm(m).name.to_string()
        }
        Source::Priest(m, a) => {
            format!("{} (sacrifice {})", g.perm(m).name, crate::impls::mikaeus_cards::sac_name(g, a))
        }
        Source::HandCard(c) => g.db.get(c).name.to_string(),
        _ => "a mana source".into(),
    }
}

/// what the restricted {C}{C} of Eldrazi Temple or Shrine of the Forsaken Gods may pay for (for a source's name), and the
/// `SourceInfo::restricted` label
fn restricted_cc_text(g: &Game, l: PermId) -> Option<(&'static str, Sym)> {
    match crate::impls::colourless::restricted_cc(&g.db.get(g.perm(l).card()).name)?.0 {
        crate::engine::pool::Restr::ColorlessEldrazi => {
            Some(("colorless Eldrazi spells and abilities", "colorless Eldrazi"))
        }
        crate::engine::pool::Restr::ColorlessSpell => Some(("colorless spells", "colorless spell")),
        _ => None,
    }
}

/// The untapped things p can tap (or sacrifice) for mana now (Python's `sources`).
pub fn sources(g: &Game, p: PlayerId) -> Vec<SourceInfo> {
    let pl = g.player(p);
    let mut out = vec![];
    for (i, u) in human_sources(g, p).iter().enumerate() {
        if is_float(u.src) {
            continue;
        }
        // the restriction is in the name: the browser lists a source as `name {colours}` and never reads `restricted`
        let name = match u.src {
            Source::Treasure => "Treasure".to_string(),
            Source::RestrLand(l) => match restricted_cc_text(g, l) {
                Some((what, _)) => format!("{} ({{C}}{{C}}: {what} only)", source_name(g, u.src)),
                None => source_name(g, u.src),
            },
            s => source_name(g, s),
        };
        let mut d = SourceInfo {
            id: i,
            name,
            colours: unit_colours(g, u),
            amount: u.amt,
            restricted: None,
            treasure: false,
            sacrifice: matches!(u.src, Source::Priest(..)),
            pair: u.shape == Shape::Each,
            land: None,
            perm: None,
        };
        if let Some(kt) = restricted_type(g, u.src) {
            let plain = if matches!(u.src, Source::Land(_)) { "C" } else { "" };
            d.colours = format!("{plain}{}", "WUBRG".chars().filter(|&c| pl.ident.has(c)).collect::<String>());
            d.restricted = Some(kt);
        }
        if let Source::RestrLand(l) = u.src {
            d.restricted = restricted_cc_text(g, l).map(|(_, kind)| kind); // (auto-tapping never uses it)
        }
        match u.src {
            Source::Treasure => d.treasure = true,
            Source::Land(l) | Source::RestrLand(l) => d.land = pl.lands.iter().position(|&x| x == l),
            Source::Perm(m) | Source::Scion(m) | Source::Priest(m, _) => d.perm = pl.perms.iter().position(|&x| x == m),
            _ => {}
        }
        out.push(d);
    }
    out
}

/// Tap (or sacrifice) source `source_id` from `sources()` for its mana, into p's pool; `colour`: which colour a
/// multi-colour source makes (default: its first). Returns an error string, or None when it worked.
pub fn tap(g: &mut Game, p: PlayerId, source_id: i64, colour: Option<char>) -> Res<Option<String>> {
    let units = human_sources(g, p);
    let Some(u) = (source_id >= 0).then(|| units.get(source_id as usize)).flatten().filter(|u| !is_float(u.src)) else {
        return Ok(Some("That source is gone or already tapped.".into()));
    };
    let u = *u;
    let name = g.player(p).name;
    if let Some(kt) = restricted_type(g, u.src)
        && let Some(col) = colour
            .or_else(|| {
                // the first colour of the identity it makes (a colourless identity has none: the refusal below)
                matches!(u.src, Source::Perm(_))
                    .then(|| unit_colours(g, &u))
                    .and_then(|cols| cols.chars().find(|&c| c == 'C' || g.player(p).ident.has(c)))
            })
            .filter(|&c| c != 'C')
    {
        if !g.player(p).ident.has(col) {
            return Ok(Some(format!("That source can't make {} mana.", colour_name(col))));
        }
        let mut colours = vec![col];
        if matches!(u.src, Source::Perm(_)) {
            let labels: Vec<String> =
                "WUBRG".chars().filter(|&c| g.player(p).ident.has(c)).map(|c| c.to_string()).collect();
            for _ in 1..u.amt {
                let Some(k) = super::choices::choose(
                    g,
                    p,
                    "choose",
                    "Rivaz of the Claw: choose the other mana colour",
                    &labels,
                    Some("cancel"),
                    None,
                )?
                else {
                    return Ok(Some("Cancelled. Rivaz was not tapped and no mana was added.".into()));
                };
                colours.push(labels[k].chars().next().unwrap());
            }
        }
        spend_unit(g, p, u, u.amt, "")?;
        for c in colours {
            if matches!(u.src, Source::Perm(_)) && kt == "creature" {
                g.player_mut(p).pool.creature[idx(c).unwrap()] += 1;
            } else if matches!(u.src, Source::Perm(_)) {
                g.player_mut(p).pool.dragon[idx(c).unwrap()] += 1;
            } else {
                g.player_mut(p).pool.add_restricted(c, 1, kt);
            }
        }
        let sn = unit_label(g, u.src);
        crate::glog!(
            g,
            "  {} taps {} for {{{}}} (only for {} spells)",
            name,
            sn,
            col,
            if kt == "creature" { "creature".to_string() } else { format!("{} creature", super::legal::title(kt)) }
        );
        return Ok(None);
    }
    if u.shape == Shape::Each {
        // a Karoo, a Signet: one mana of each colour it makes (whole sets of them), whichever button was pressed; the
        // few mana beyond whole sets are of the colour asked for, or the first
        let cols: Vec<char> = "WUBRG".chars().filter(|&c| u.cols.has(c)).collect();
        let sets = u.amt / cols.len() as u32;
        let spare = u.amt - sets * cols.len() as u32;
        let extra = colour.filter(|c| cols.contains(c)).unwrap_or(cols[0]);
        let paid: String = cols.iter().collect();
        spend_unit(g, p, u, u.amt, &paid)?;
        let mut shown = String::new();
        for &c in &cols {
            let n = sets + if c == extra { spare } else { 0 };
            g.player_mut(p).pool.add(c, n);
            shown.extend((0..n).map(|_| format!("{{{c}}}")));
        }
        let sn = unit_label(g, u.src);
        crate::glog!(g, "  {} taps {} for {}", name, sn, shown);
        return Ok(None);
    }
    if let Source::RestrLand(l) = u.src {
        // Eldrazi Temple / Shrine of the Forsaken Gods: the restricted {C}{C} (tripled by Nyxbloom) goes into its bucket;
        // Forsaken Monument's extra {C} is a separate trigger and is plain {C}
        let Some((what, _)) = restricted_cc_text(g, l) else { return Ok(Some("That source is gone.".into())) };
        let plain = crate::impls::colourless::monument_count(g, p).min(u.amt);
        let restr = u.amt - plain;
        spend_unit(g, p, u, u.amt, "")?;
        let pool = &mut g.player_mut(p).pool;
        if what.starts_with("colorless Eldrazi") {
            pool.eldrazi += restr;
        } else {
            pool.cless += restr;
        }
        pool.m[5] += plain;
        let sn = unit_label(g, u.src);
        crate::glog!(
            g,
            "  {} taps {} for {}{} (the first {} only for {})",
            name,
            sn,
            "{C}".repeat(restr as usize),
            if plain > 0 { format!(" and {}", "{C}".repeat(plain as usize)) } else { String::new() },
            restr,
            what
        );
        return Ok(None);
    }
    let cols = unit_colours(g, &u);
    if matches!(u.src, Source::Perm(_)) && restricted_type(g, u.src).is_some() {
        let only = if restricted_type(g, u.src) == Some("creature") {
            "Herd Heirloom can only make coloured mana for creature spells."
        } else {
            "Rivaz can only make coloured mana for Dragon creature spells."
        };
        return Ok(Some(only.into()));
    }
    let colour = colour.unwrap_or_else(|| cols.chars().next().unwrap());
    if !cols.contains(colour) {
        return Ok(Some(format!("That source can't make {} mana.", colour_name(colour))));
    }
    if let Shape::Alt(a) = u.shape
        && colour != 'C'
        && !a.has(colour)
    {
        // a land with Leyline of the Guildpact's ability beside its own: one mana of the colour asked for, not its own
        spend_unit(g, p, u, 1, &colour.to_string())?;
        g.player_mut(p).pool.add(colour, 1);
        let sn = unit_label(g, u.src);
        crate::glog!(g, "  {} taps {} for {{{}}}", name, sn, colour);
        return Ok(None);
    }
    // a source of several mana, each one of several colours chosen separately (Relic of Sauron): the colour asked for
    // is the first mana, the person picks each other one
    let choices: Vec<String> = cols.chars().filter(|&c| c != 'C').map(|c| c.to_string()).collect();
    // (not a unit with no colours of its own: Gilded Lotus's three mana of one colour in a colourless identity, which no
    // colour choice changes; asking for each would also let a person cancel it forever)
    if u.shape == Shape::Free
        && u.amt >= 2
        && !u.cols.is_empty()
        && choices.len() > 1
        && colour != 'C'
        && matches!(u.src, Source::Perm(_))
    {
        let mut picked = vec![colour];
        for _ in 1..u.amt {
            let prompt = format!("{}: choose the colour of the next mana", unit_label(g, u.src));
            let Some(k) = super::choices::choose(g, p, "choose", &prompt, &choices, Some("cancel"), None)? else {
                return Ok(Some("Cancelled. Nothing was tapped and no mana was added.".into()));
            };
            picked.push(choices[k].chars().next().unwrap());
        }
        let paid: String = picked.iter().collect();
        spend_unit(g, p, u, u.amt, &paid)?;
        for &c in &picked {
            g.player_mut(p).pool.add(c, 1);
        }
        let sn = unit_label(g, u.src);
        let mana: String = picked.iter().map(|c| format!("{{{c}}}")).collect();
        crate::glog!(g, "  {} taps {} for {}", name, sn, mana);
        return Ok(None);
    }
    let paid = if colour != 'C' { colour.to_string() } else { String::new() };
    spend_unit(g, p, u, u.amt, &paid)?;
    // Forsaken Monument: a tap of a permanent for {C} adds one more {C} per Monument. A unit with no colours already carries
    // it (`adjust_mana`); a source that makes colours too (a painland, a Leyline'd Ancient Tomb) does not, and the person
    // chose its {C}
    let extra = if colour == 'C' && !u.cols.is_empty() && matches!(u.src, Source::Land(_) | Source::Perm(_)) {
        crate::impls::colourless::monument_count(g, p)
    } else {
        0
    };
    g.player_mut(p).pool.add(colour, u.amt + extra);
    let sn = unit_label(g, u.src);
    let mana: String = (0..u.amt + extra).map(|_| format!("{{{colour}}}")).collect();
    crate::glog!(g, "  {} taps {} for {}", name, sn, mana);
    Ok(None)
}

/// Python's `sources_name`
fn unit_label(g: &Game, src: Source) -> String {
    match src {
        Source::Treasure => "a Treasure".into(),
        Source::Land(_) | Source::RestrLand(_) | Source::Perm(_) | Source::Priest(..) => source_name(g, src),
        _ => "a mana source".into(),
    }
}

/// The most p could pay right now: floating mana plus every untapped source
pub fn available(g: &Game, p: PlayerId) -> u32 {
    // a land with Emrakul's grant is listed twice (the granted {C}{C} and its own ability) but taps once: its largest amount
    let mut by_land: Vec<(usize, u32)> = vec![];
    let mut total = gathered(g, p).total();
    for s in sources(g, p) {
        if s.sacrifice {
            continue; // (Priests of Yawgmoth: below)
        }
        match s.land {
            Some(l) => match by_land.iter_mut().find(|e| e.0 == l) {
                Some(e) => e.1 = e.1.max(s.amount),
                None => by_land.push((l, s.amount)),
            },
            None => total += s.amount,
        }
    }
    // each Priest of Yawgmoth taps once, for one artifact, and an artifact is sacrificed once: the largest distinct
    // artifacts, one for each Priest
    let mut priests: Vec<PermId> = vec![];
    let mut fodder: Vec<(crate::impls::mikaeus_cards::Sac, u32)> = vec![];
    for u in human_sources(g, p) {
        if let Source::Priest(m, f) = u.src {
            if !priests.contains(&m) {
                priests.push(m);
            }
            if !fodder.iter().any(|e| e.0 == f) {
                fodder.push((f, u.amt));
            }
        }
    }
    fodder.sort_by_key(|e| std::cmp::Reverse(e.1));
    let priest_mana: u32 = fodder.iter().take(priests.len()).map(|e| e.1).sum();
    total + by_land.iter().map(|e| e.1).sum::<u32>() + priest_mana
}

/// `choices::pay_tax`'s body: an opponent's tax (Rhystic Study, Smothering Tithe, Mystic Remora): ask p whether to
/// pay {n}. Paid from p's floating mana first, then by tapping p's sources (as you would at the table).
pub fn pay_tax(g: &mut Game, p: PlayerId, n: u32, what: &str) -> Res<bool> {
    pay_tax_ask(g, p, n, what, Some(format!("{what}: pay {{{n}}}?")))
}

/// `pay_tax` with its own question (None: no question, pay if it can)
pub fn pay_tax_ask(g: &mut Game, p: PlayerId, n: u32, what: &str, prompt: Option<String>) -> Res<bool> {
    pay_cost_ask(g, p, n, "", what, prompt)
}

/// `pay_tax_ask` for a cost with coloured pips too (Tombstone Stairwell's cumulative upkeep: {2}{B}{B}): ask p whether to
/// pay `generic` and `pips` (None: no question, pay if it can). Paid from p's floating mana first, then by tapping p's sources.
pub fn pay_cost_ask(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
    prompt: Option<String>,
) -> Res<bool> {
    let prev = g.player_mut(p).pool.spending.take();
    let prev_pay = g.pay_for.take();
    let result = pay_cost_inner(g, p, generic, pips, what, prompt);
    g.player_mut(p).pool.spending = prev;
    g.pay_for = prev_pay;
    result
}

fn pay_cost_inner(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
    prompt: Option<String>,
) -> Res<bool> {
    let name = g.player(p).name;
    if !can_tap_inner(g, p, generic, pips, false, None) && !can_tap_inner(g, p, generic, pips, true, None) {
        crate::glog!(g, "    {} can't pay {} for {}", name, cost_text(generic, pips), what);
        return Ok(false);
    }
    if let Some(q) = prompt
        && !super::choices::yes_no(g, p, &q)?
    {
        return Ok(false);
    }
    // a sacrifice for mana (Priest of Yawgmoth) is the person's own choice: asked before any land is tapped, and only
    // when the automatic tapping could not pay without it
    if !can_tap_inner(g, p, generic, pips, false, None) && !sacrifice_until_tappable(g, p, generic, pips, what)? {
        return Ok(false);
    }
    if !tap_to_pay(g, p, generic, pips)? {
        return Ok(false);
    }
    let mut pool = std::mem::take(&mut g.player_mut(p).pool);
    let ok = pool.pay(g, p, generic, pips);
    g.player_mut(p).pool = pool;
    if !ok {
        return Ok(false);
    }
    crate::glog!(g, "    {} pays {} for {}", name, cost_text(generic, pips), what);
    Ok(true)
}

/// A payment the automatic tapping could not finish alone: the person may sacrifice for mana (Priest of Yawgmoth: it is
/// never done for them, CR 605.3a lets them activate it as they are asked to pay), one question for each sacrifice, until
/// the automatic tapping can pay the rest. Nothing is tapped for the payment yet, so a refusal (false) leaves the lands
/// as they were; the mana of a sacrifice already made stays in the pool.
fn sacrifice_until_tappable(g: &mut Game, p: PlayerId, generic: u32, pips: &str, what: &str) -> Res<bool> {
    for _ in 0..64 {
        if can_tap_inner(g, p, generic, pips, false, None) {
            return Ok(true);
        }
        let srcs: Vec<SourceInfo> =
            sources(g, p).into_iter().filter(|s| s.sacrifice && s.amount > 0 && s.restricted.is_none()).collect();
        if srcs.is_empty() {
            return Ok(false);
        }
        let labels: Vec<String> =
            srcs.iter().map(|s| format!("{}: {}", s.name, "{B}".repeat(s.amount.min(12) as usize))).collect();
        let prompt =
            format!("{what}: you still need to pay {}. Sacrifice an artifact for mana?", cost_text(generic, pips));
        let Some(k) = super::choices::choose(g, p, "choose", &prompt, &labels, Some("don't sacrifice"), None)? else {
            return Ok(false);
        };
        if tap(g, p, srcs[k].id as i64, None)?.is_some() {
            return Ok(false);
        }
    }
    Ok(can_tap_inner(g, p, generic, pips, false, None))
}

/// Whether the automatic tapping policy can pay, without tapping sources or spending mana (a sacrifice is never part
/// of it).
pub fn can_tap_to_pay(g: &Game, p: PlayerId, generic: u32, pips: &str) -> bool {
    can_tap_inner(g, p, generic, pips, false, None)
}

/// could p come up with the mana at all: the pool, untapped sources and what they could sacrifice for it (Treasure)
pub fn could_pay(g: &Game, p: PlayerId, generic: u32, pips: &str) -> bool {
    can_tap_inner(g, p, generic, pips, true, None)
}

/// could p come up with `generic` + `pips` to cast c, for a priority stop: the pool, untapped sources (a restricted one
/// when c may spend its mana), what they could sacrifice, and what delve, convoke or improvise would pay
pub fn could_pay_card(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> bool {
    let (generic, pips) = owed(g, p, c, generic, pips);
    let pips = pips.as_str();
    if could_spend(g, p, c, generic, pips) {
        return true;
    }
    let d = g.db.get(c);
    let (delve, convoke, improvise) = (d.has_kw("delve"), d.has_kw("convoke"), d.has_kw("improvise"));
    if !(delve || convoke || improvise) {
        return false;
    }
    let mut generic = generic;
    if delve {
        generic = generic.saturating_sub(g.player(p).gy.iter().filter(|&&x| x != c).count() as u32);
    }
    let mut pips = pips.to_string();
    // the helpers, those that make no mana first: a source is tapped for its mana as long as that could be enough
    let making: Vec<usize> = sources(g, p).iter().filter_map(|s| s.perm).collect();
    let mut helpers: Vec<(bool, PermId)> = g
        .player(p)
        .perms
        .iter()
        .enumerate()
        .filter(|&(_, &m)| {
            let x = g.perm(m);
            !x.phased
                && !x.tapped
                && ((convoke && g.is_creature(m))
                    || (improvise && crate::engine::values::ptypes(g, m).has(Types::ARTIFACT)))
        })
        .map(|(i, &m)| (making.contains(&i), m))
        .collect();
    helpers.sort_by_key(|x| x.0);
    let mut sim = g.clone();
    for (_, m) in helpers {
        if could_spend(&sim, p, c, generic, &pips) {
            return true;
        }
        let colors = crate::engine::chars::colors(&sim, m);
        let pip = (convoke && sim.is_creature(m)).then(|| pips.find(|x| colors.has(x))).flatten();
        match pip {
            Some(i) => {
                pips.remove(i);
            }
            None if generic > 0 => generic -= 1,
            None => continue,
        }
        sim.perm_mut(m).tapped = true;
    }
    could_spend(&sim, p, c, generic, &pips)
}

fn could_spend(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> bool {
    can_tap_inner(g, p, generic, pips, true, Some(c)) || card_cost_problem(g, p, c, generic, pips).is_none()
}

/// put `n` mana of `colour` that source s makes into the pool, in the bucket its restriction keeps it in
fn add_made(pool: &mut ManaPool, s: &SourceInfo, colour: char, n: u32) {
    match s.restricted {
        Some("colorless Eldrazi") => pool.eldrazi += n,
        Some("colorless spell") => pool.cless += n,
        Some(kt) if colour != 'C' => match (s.perm, idx(colour)) {
            (Some(_), Some(i)) if kt == "creature" => pool.creature[i] += n,
            (Some(_), Some(i)) => pool.dragon[i] += n,
            _ => pool.add_restricted(colour, n, kt),
        },
        _ => pool.add(colour, n),
    }
}

/// a restricted source as it counts for what `pool` is spending on: as it is when its restricted mana may pay for that,
/// as a plain {C} source when only that part may, else not at all
fn usable_source(g: &Game, p: PlayerId, pool: &ManaPool, mut s: SourceInfo) -> Option<SourceInfo> {
    if s.restricted.is_none() {
        return Some(s);
    }
    let mut test = ManaPool { spending: pool.spending, ..ManaPool::default() };
    let colour = s.colours.chars().find(|&c| c != 'C').or_else(|| s.colours.chars().next())?;
    add_made(&mut test, &s, colour, 1);
    if test.can_pay(g, p, 1, "") {
        return Some(s);
    }
    let cc = matches!(s.restricted, Some("colorless Eldrazi" | "colorless spell"));
    (s.colours.contains('C') && !cc).then(|| {
        s.colours = "C".into();
        s.restricted = None;
        s
    })
}

/// `could_pay` with permanent m gone (it is sacrificed for the same cost)
pub fn could_pay_without(g: &Game, p: PlayerId, m: PermId, generic: u32, pips: &str) -> bool {
    let mut without = g.clone();
    without.perm_mut(m).tapped = true;
    could_pay(&without, p, generic, pips)
}

/// `can_tap_to_pay`, with `sacrifice`: also counting what the person could sacrifice for mana (as a look ahead), and with
/// `card`, the restricted sources whose mana may be spent on casting it
fn can_tap_inner(g: &Game, p: PlayerId, generic: u32, pips: &str, sacrifice: bool, card: Option<CardId>) -> bool {
    let mut pool = gathered(g, p);
    let mut srcs = sources(g, p);
    srcs.retain(|s| (sacrifice || !s.sacrifice) && (!s.sacrifice || s.amount > 0));
    match card {
        None => srcs.retain(|s| s.restricted.is_none()),
        Some(c) => {
            pool.spending = Some(Spending::Card(c));
            srcs = srcs.into_iter().filter_map(|s| usable_source(g, p, &pool, s)).collect();
        }
    }
    for _ in 0..64 {
        if pool.can_pay(g, p, generic, pips) {
            return true;
        }
        let lacking: Vec<char> = pool.missing(g, generic, pips).chars().filter(|c| c.is_alphabetic()).collect();
        let pick = lacking
            .iter()
            .find_map(|&c| srcs.iter().position(|s| s.colours.contains(c)).map(|i| (i, c)))
            .or_else(|| srcs.first().map(|s| (0, s.colours.chars().next().unwrap())));
        let Some((i, colour)) = pick else { return false };
        let s = srcs.remove(i);
        if s.land.is_some() {
            srcs.retain(|t| t.land != s.land); // the other ability of a land tapped once (Emrakul's grant)
        }
        if s.sacrifice {
            srcs.retain(|t| !(t.sacrifice && t.perm == s.perm)); // a Priest taps once
        }
        if s.pair {
            let sets = s.amount / s.colours.len() as u32;
            let spare = s.amount % s.colours.len() as u32;
            for c in s.colours.chars() {
                pool.add(c, sets + if c == colour { spare } else { 0 });
            }
        } else {
            add_made(&mut pool, &s, colour, s.amount);
        }
    }
    pool.can_pay(g, p, generic, pips)
}

/// Tap p's sources into the pool until the pool can pay `generic` + `pips` (as a person does at the table before a
/// cast the ability itself pays for): a source that makes a colour the pool lacks first, else the first. True if the
/// pool can pay in the end; whatever was tapped stays in the pool.
pub fn tap_to_pay(g: &mut Game, p: PlayerId, generic: u32, pips: &str) -> Res<bool> {
    gather_floating(g, p);
    for _ in 0..64 {
        if pool_can_pay(g, p, generic, pips) {
            return Ok(true);
        }
        let lacking: Vec<char> =
            g.player(p).pool.missing(g, generic, pips).chars().filter(|c| c.is_alphabetic()).collect();
        let srcs = sources(g, p);
        let pick = lacking
            .iter()
            .find_map(|&c| {
                srcs.iter()
                    .find(|s| s.colours.contains(c) && s.restricted.is_none() && !s.sacrifice)
                    .map(|s| (s.id, Some(c)))
            })
            .or_else(|| srcs.iter().find(|s| s.restricted.is_none() && !s.sacrifice).map(|s| (s.id, None)));
        let Some((id, colour)) = pick else { return Ok(false) };
        if tap(g, p, id as i64, colour)?.is_some() {
            return Ok(false);
        }
    }
    Ok(pool_can_pay(g, p, generic, pips))
}

// ------------------------------------------------------------------ Phyrexian symbols of a cost that is not a spell
/// The ways p can pay `gn` generic and `pips` when the symbols `phy` (their colours; each is {X/P}) are paid with their
/// colour or 2 life (CR 107.4f): [(life paid, pips left to pay with mana)], each way one you can afford now. The life needs
/// a total of at least that much (CR 119.4) that can change (CR 119.8). `spend`: the card whose spell this is (its
/// restricted mana counts), None for an ability's cost. `legal::phyrexian_ways` is this for a spell.
pub fn phyrexian_ways_cost(
    g: &Game,
    p: PlayerId,
    gn: u32,
    pips: &str,
    phy: &str,
    spend: Option<CardId>,
) -> Vec<(i32, String)> {
    crate::engine::mana::symbol_choices(pips, phy)
        .into_iter()
        .filter(|(life, left)| {
            crate::engine::mana::can_pay_life(g, p, *life)
                && match spend {
                    Some(c) => {
                        card_cost_problem(g, p, c, crate::engine::mana::symbol_generic(g, p, c, gn, pips, left), left)
                            .is_none()
                    }
                    None => cost_problem(g, p, gn, left).is_none(),
                }
        })
        .collect()
}

/// How p pays the symbols `phy` of a price, one of `ways` (`phyrexian_ways_cost`). Asked when there is a choice, and
/// when life is the only way the floating mana allows too: life is never paid without the person having chosen it. The
/// way chosen, or None: cancelled, nothing is paid
pub fn ask_way(g: &Game, p: PlayerId, name: &str, phy: &str, full: &str, ways: &[(i32, String)]) -> Res<Option<usize>> {
    if ways.len() == 1 && ways[0].0 == 0 {
        return Ok(Some(0));
    }
    let sym: String = phy.chars().map(|x| format!("{{{x}/P}}")).collect();
    let mut fixed = full.to_string();
    for col in phy.chars() {
        fixed = fixed.replacen(col, "", 1);
    }
    let labels: Vec<String> = ways
        .iter()
        .map(|(paid, left)| {
            let mut variable = left.clone();
            for col in fixed.chars() {
                variable = variable.replacen(col, "", 1);
            }
            let mana_part: String = variable.chars().map(|y| format!("{{{y}}}")).collect();
            let life_part = if *paid != 0 { format!("{paid} life") } else { String::new() };
            [mana_part, life_part].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" and ")
        })
        .collect();
    let prompt = match ways.first() {
        Some(&(least, _)) if least > 0 => format!(
            "{name}: your floating mana can't pay {sym} without life. Pay with {least} life or more, or cancel to make \
             more mana first?"
        ),
        _ => format!("{name}: pay {sym} with mana or life?"),
    };
    super::choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)
}

/// A person pays an activation's `gn` generic and `pips` whose symbols `phy` are Phyrexian: asked how (`ask_way`; cancel:
/// nothing is paid), with no way nothing is paid. The mana comes out of the pool first and the life after it, so a
/// payment that fails costs no life (CR 602.2b). Some(life paid), or None when nothing was paid.
/// `engine::mana::pay_phyrexian` calls this for a person's seat.
pub fn pay_phyrexian_ask(g: &mut Game, p: PlayerId, gn: u32, pips: &str, phy: &str, what: &str) -> Res<Option<i32>> {
    let ways = phyrexian_ways_cost(g, p, gn, pips, phy, None);
    if ways.is_empty() {
        return Ok(None);
    }
    let Some(k) = ask_way(g, p, what, phy, pips, &ways)? else { return Ok(None) };
    let (life, left) = ways[k].clone();
    if pay_from_pool(g, p, gn, &left).is_some() {
        return Ok(None);
    }
    if life > 0 {
        crate::engine::life::lose_life(g, p, life, Some(p), "other", None)?;
        crate::glog!(g, "  {} pays {} life for {}'s Phyrexian mana", g.player(p).name, life, what);
    }
    Ok(Some(life))
}
