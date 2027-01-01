//! The human seat's mana pool: tap sources yourself, pay costs from the pool, and the pool empties between steps
//! (Python's `play/mana.py`).
//!
//! The AI seats keep the engine's automatic payment (`engine::mana::pay`). A tapped source goes through
//! `engine::mana::spend_unit`, so pain lands, Treasures and on-tap triggers behave exactly as they do for the AI.

use crate::engine::cost::Paid;
use crate::cards::{Colors, Types};
use crate::engine::activation::Plain;
use crate::engine::mana::{
    Act, Extra, Gives, OWN_FILTER, PIPS, Plan, Shape, Source, Unit, activation_pip, auto_units, exigent_grant,
    float_made, human_sources, land_aura_taps, moon_land, pain_source, plan_priced, sacrificed_by, spend_order,
    spend_unit, uses_lent,
};
use crate::engine::pool::{Keep, Key, Kind, Restr};
use crate::engine::values::has_type;
use crate::flow::{Res, Stop};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::{Sym, intern};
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

/// {R}'s bucket in `ManaPool::m`
const RED: usize = 3;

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
    /// how much of `art` empties as the step ends (a person's Mightstone or Powerstone tap); it is spent first
    pub art_step: u32,
    /// how much of the {R} in `m` is Arena of Glory's: a creature spell it pays for gains haste
    pub haste: u32,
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
    /// any other restricted mana the engine floated (a land's restriction on what it made beyond a payment): by key
    pub held: Vec<(Key, u32)>,
    pub spending: Option<Spending>,
    /// of each colour, {C} and "any colour", the mana the automatic payment means to leave: the next payment's generic
    /// mana takes what is past it first
    pub keep: [u32; 7],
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
    held: Vec<(Key, u32)>,
}

/// may a held mana of `key` pay a coloured pip or {C} `c`?
fn held_pays(key: Key, c: char) -> bool {
    match key.kind {
        Kind::C => c == 'C',
        kind => c != 'C' && kind.cols().has(c),
    }
}

/// `outside`: the colours that are not the owner's: their mana goes first, as {C} does. Before all, what is past `keep`
fn plan_plain(mut m: [u32; 7], generic: u32, pips: &str, outside: &[bool; 5], keep: [u32; 7]) -> Option<[u32; 7]> {
    for c in pips.chars() {
        match idx(c) {
            Some(i) if m[i] > 0 => m[i] -= 1,
            _ if c != 'C' && m[6] > 0 => m[6] -= 1, // "any colour" mana is never {C}
            _ => return None,
        }
    }
    let mut need = generic;
    if keep != [0; 7] {
        for i in std::iter::once(5).chain(0..5).chain([6]) {
            let k = m[i].saturating_sub(keep[i]).min(need);
            m[i] -= k;
            need -= k;
        }
    }
    for i in std::iter::once(5).chain((0..5).filter(|&i| outside[i])) {
        let k = m[i].min(need);
        m[i] -= k;
        need -= k;
    }
    // one at a time from the colour there is most of (the first of W U B R G among equals): what stays floating pays
    // the most different costs
    while need > 0 {
        let Some(i) = (0..5).filter(|&i| m[i] > 0).max_by_key(|&i| (m[i], std::cmp::Reverse(i))) else { break };
        m[i] -= 1;
        need -= 1;
    }
    let k = m[6].min(need);
    m[6] -= k;
    need -= k;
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

    /// one mana of the slot i of `m` pays an ability's activation cost: plain mana first, Arena of Glory's haste mana
    /// only where no other is left (as `pay` spends it on a noncreature spell)
    pub(crate) fn spend_on_ability(&mut self, i: usize) {
        self.m[i] -= 1;
        if i == RED {
            self.haste = self.haste.min(self.m[RED]);
        }
    }

    /// one mana of `kind` pays what activates a "{1}, {T}" source
    fn spend_on_activation(&mut self, kind: Kind) {
        let i = kind.letter().chars().next().and_then(idx).unwrap_or(6);
        if self.m[i] > 0 {
            self.spend_on_ability(i);
        } else if kind == Kind::C && self.art > 0 {
            self.art -= 1;
        } else if let Some(h) =
            self.held.iter_mut().find(|h| h.1 > 0 && h.0.restr == Restr::NotNonartifact && h.0.kind == kind)
        {
            h.1 -= 1;
        }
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
            + self.held.iter().map(|h| h.1).sum::<u32>()
    }

    pub fn empty(&mut self) {
        self.keep = [0; 7];
        self.m = [0; 7];
        self.k = [0; 6];
        self.dragon = [0; 5];
        self.creature = [0; 5];
        self.eldrazi = 0;
        self.cless = 0;
        self.art -= self.art_step.min(self.art);
        self.art_step = 0;
        self.haste = 0;
        self.held.retain(|h| h.0.keep == Keep::Turn);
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
        for (key, n) in &self.held {
            let symbol = if key.kind == Kind::Any { "any".to_string() } else { format!("{{{}}}", key.kind.letter()) };
            out.push_str(&format!(" +{n} {symbol} with a spending restriction"));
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

    /// may held restricted mana pay for what is being paid for now
    fn held_ok(&self, g: &Game, owner: PlayerId, key: Key) -> bool {
        let card = match self.spending {
            Some(Spending::Perm(m)) => return crate::engine::mana::may_pay_ability(g, key.restr, m),
            Some(Spending::Card(c)) => Some(c),
            None => None,
        };
        crate::engine::mana::restr_ok_for(g, owner, card, key.restr)
    }

    /// may the Temple's {C}{C} (colourless Eldrazi spells and abilities) and the Shrine's (colourless spells) be spent on
    /// what is being paid for now
    fn restricted_ok(&self, g: &Game) -> (bool, bool) {
        let eldrazi_ok = match self.spending {
            Some(Spending::Card(c)) => crate::impls::colourless::colourless_eldrazi(g.db.get(c)),
            Some(Spending::Perm(m)) => crate::impls::colourless::eldrazi_permanent(g, m),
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
        // Agatha's Soul Cauldron: mana of any colour for the abilities of your creatures ({C} stays)
        let (generic, pips) = match self.spending {
            Some(Spending::Perm(m)) if crate::impls::t6_legends1::wild_mana(g, owner, m) => {
                let c = pips.matches('C').count();
                (generic + (pips.len() - c) as u32, "C".repeat(c))
            }
            _ => (generic, pips.to_string()),
        };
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
        let mut held = self.held.clone();
        let held_ok: Vec<bool> = held.iter().map(|h| self.held_ok(g, owner, h.0)).collect();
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
            } else if let Some(i) = (0..held.len())
                .find(|&i| held_ok[i] && held[i].1 > 0 && held[i].0.kind != Kind::Any && held_pays(held[i].0, c))
            {
                held[i].1 -= 1;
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
            let any = (0..held.len())
                .find(|&i| held_ok[i] && held[i].1 > 0 && held[i].0.kind == Kind::Any && held_pays(held[i].0, c));
            if let Some(i) = any {
                held[i].1 -= 1;
            } else if spell_ok && c != 'C' && spell > 0 {
                spell -= 1;
            } else {
                rest.push(c);
            }
        }
        let mut need = generic;
        // (mana past what the automatic payment meant to leave goes before restricted mana, which may be what it meant
        // to leave: a Signet untapped turns the Mightstone's {C} into any mana the {U} beside it would be)
        let mut past = 0;
        if self.keep != [0; 7] {
            let mut m = self.m;
            for c in rest.chars() {
                match idx(c) {
                    Some(i) if m[i] > 0 => m[i] -= 1,
                    _ if c != 'C' && m[6] > 0 => m[6] -= 1,
                    _ => {}
                }
            }
            past = m.iter().zip(&self.keep).map(|(&m, &keep)| m.saturating_sub(keep)).sum::<u32>().min(need);
            need -= past;
        }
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
        for (i, h) in held.iter_mut().enumerate() {
            let used = if held_ok[i] { h.1.min(need) } else { 0 };
            h.1 -= used;
            need -= used;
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
        let ident = g.player(owner).ident;
        let outside = std::array::from_fn(|i| !ident.has(COLOURS[i..].chars().next().unwrap_or('C')));
        let m = plan_plain(self.m, past + need - used_art, &rest, &outside, self.keep)?;
        held.retain(|h| h.1 > 0);
        Some(Left { m, k, art, spell, dragon, creature, eldrazi, cless, held })
    }

    pub fn can_pay(&self, g: &Game, owner: PlayerId, generic: u32, pips: &str) -> bool {
        self.plan(g, owner, generic, pips).is_some()
    }

    pub fn pay(&mut self, g: &Game, owner: PlayerId, generic: u32, pips: &str) -> bool {
        match self.plan(g, owner, generic, pips) {
            None => false,
            Some(l) => {
                self.keep = [0; 7];
                let spent_red = self.m[RED].saturating_sub(l.m[RED]);
                let creature = matches!(self.spending, Some(Spending::Card(c)) if g.db.get(c).creature);
                let hasty = if creature {
                    self.haste.min(spent_red)
                } else {
                    spent_red.saturating_sub(self.m[RED].saturating_sub(self.haste))
                };
                self.haste = self.haste.saturating_sub(hasty);
                self.m = l.m;
                self.art = l.art;
                self.spell = l.spell;
                self.dragon = l.dragon;
                self.creature = l.creature;
                self.eldrazi = l.eldrazi;
                self.cless = l.cless;
                self.held = l.held;
                if let Some(k) = l.k {
                    self.k = k;
                }
                true
            }
        }
    }

    /// in words, what the pool lacks for this cost (for the error message)
    pub fn missing(&self, g: &Game, generic: u32, pips: &str) -> String {
        self.missing_for(g, g.active.unwrap_or(PlayerId(0)), generic, pips)
    }

    fn missing_for(&self, g: &Game, owner: PlayerId, generic: u32, pips: &str) -> String {
        let mut held: Vec<(Key, u32)> = self.held.iter().copied().filter(|h| self.held_ok(g, owner, h.0)).collect();
        let mut m = self.m;
        let mut spell = if matches!(self.spending, Some(Spending::Card(_))) { self.spell } else { 0 };
        // the Temple's and Shrine's restricted {C}{C} count when what is being paid for may spend them (as `plan` does)
        let (eldrazi_ok, cless_ok) = self.restricted_ok(g);
        let (mut eldrazi, mut cless) =
            (if eldrazi_ok { self.eldrazi } else { 0 }, if cless_ok { self.cless } else { 0 });
        let mut short = vec![];
        for c in pips.chars() {
            match idx(c) {
                _ if let Some(h) = held.iter_mut().find(|h| h.1 > 0 && held_pays(h.0, c)) => h.1 -= 1,
                _ if c == 'C' && eldrazi > 0 => eldrazi -= 1,
                _ if c == 'C' && cless > 0 => cless -= 1,
                Some(i) if m[i] > 0 => m[i] -= 1,
                _ if c != 'C' && spell > 0 => spell -= 1,
                _ if c != 'C' && m[6] > 0 => m[6] -= 1, // "any colour" mana is never {C}
                _ => short.push(format!("{{{c}}}")),
            }
        }
        let held: u32 = held.iter().map(|h| h.1).sum();
        let left: u32 = m.iter().sum::<u32>() + spell + eldrazi + cless + held;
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
    pool.haste += f.haste();
    if pool.spending.is_none() {
        pool.spending = g.pay_for.map(Spending::Card);
    }
    for c in ['R', 'U', 'C', 'A', 'G', 'B', 'W'] {
        pool.add(c, f.get(Kind::of_letter(c)));
    }
    // (Klauth's and Karn's have their own buckets, above)
    let own_bucket = |k: Key| k == Key::ART || k == Key { restr: Restr::SpellOnly, kind: Kind::Any, keep: Keep::Turn };
    for m in f.iter().filter(|m| m.key.restr != Restr::None && !own_bucket(m.key)) {
        match pool.held.iter_mut().find(|h| h.0 == m.key) {
            Some(h) => h.1 += m.amt,
            None => pool.held.push((m.key, m.amt)),
        }
    }
    pool
}

pub fn gather_floating(g: &mut Game, p: PlayerId) {
    let mut pool = gathered(g, p);
    pool.spending = g.player(p).pool.spending;
    let pl = g.player_mut(p);
    pl.pool = pool;
    pl.mana.clear(); // all of it is in the person's pool now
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

fn problem(g: &Game, p: PlayerId, pool: &ManaPool, generic: u32, pips: &str) -> String {
    format!(
        "It costs {}; your mana pool {}. Missing {}.",
        cost_text(generic, pips),
        pool.has_text(),
        pool.missing_for(g, p, generic, pips)
    )
}

/// what p owes of `generic` + `pips`, asked for casting c: all of it, or, cast without paying its mana cost
/// (`Game::waived`), only the cost increases and what is added to the mana cost (CR 118.9d)
pub(super) fn owed(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> (u32, String) {
    if g.waived != Some((p, c)) {
        return (generic, pips.to_string());
    }
    let (cg, cp) = crate::engine::mana::cost_of(g, p, c).parts();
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
    if g.db.get(c).tag(crate::tag::Tag::Convoke) {
        let (generic, pips) = convoke_left_except(g, p, c, generic, pips, &[]).unwrap_or((generic, pips.to_string()));
        return card_extra_problem(g, p, c, generic, &pips);
    }
    card_extra_problem(g, p, c, generic, pips)
}

/// A complete matching of creatures and eligible floating mana. Excluded creatures were already chosen to convoke.
/// Return the part the pool pays; no object or mana is spent by this check.
pub(crate) fn convoke_left_except(
    g: &Game,
    p: PlayerId,
    c: CardId,
    generic: u32,
    pips: &str,
    excluded: &[PermId],
) -> Option<(u32, String)> {
    let mut pool = gathered(g, p);
    pool.spending = Some(Spending::Card(c));
    let mut u = vec![];
    let mut add = |letter: char, n: u32| {
        if n > 0 {
            u.push(Unit::free(
                Source::float(Kind::of_letter(letter)),
                Colors::from_letters(if letter == 'A' { "WUBRG" } else { "" })
                    .union(Colors::from_letters(&letter.to_string())),
                n,
            ));
        }
    };
    for (i, letter) in "WUBRGCA".chars().enumerate() {
        add(letter, pool.m[i]);
    }
    if pool.k_ok(g, p) {
        for (i, letter) in "WUBRGC".chars().enumerate() {
            add(letter, pool.k[i]);
        }
    }
    if pool.art_ok(g) {
        add('C', pool.art);
    }
    let (eldrazi, cless) = pool.restricted_ok(g);
    if eldrazi {
        add('C', pool.eldrazi);
    }
    if cless {
        add('C', pool.cless);
    }
    add('A', pool.spell);
    if g.db.get(c).creature {
        for (i, letter) in "WUBRG".chars().enumerate() {
            add(letter, pool.creature[i]);
        }
        if crate::impls::galadriel::card_is(g, p, c, "dragon") {
            for (i, letter) in "WUBRG".chars().enumerate() {
                add(letter, pool.dragon[i]);
            }
        }
    }
    let start = u.len();
    for &m in g.player(p).perms.iter().chain(&g.player(p).lands) {
        if g.is_creature(m) && !g.perm(m).tapped && !g.perm(m).phased && !excluded.contains(&m) {
            u.push(Unit::shaped(Source::Perm(m), crate::engine::values::colors_of(g, m), 1, Shape::Convoke));
        }
    }
    let (used, cols) = crate::engine::mana::plan_pay(g, &u, generic, pips)?;
    let mut generic = generic;
    let mut pips = pips.to_string();
    for i in start..u.len() {
        generic -= used[i] - cols[i].len() as u32;
        for letter in cols[i].chars() {
            pips.remove(pips.find(letter)?);
        }
    }
    Some((generic, pips))
}

/// `card_cost_problem` for a further payment for a spell whose cost is paid (a kicker: `pay_card_extra`)
pub fn card_extra_problem(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Option<String> {
    let (generic, pips) = owed(g, p, c, generic, pips);
    let pips = pips.as_str();
    let mut pool = gathered(g, p);
    pool.spending = Some(Spending::Card(c));
    (!pool.can_pay(g, p, generic, pips)).then(|| problem(g, p, &pool, generic, pips))
}

/// Pay only the mana cost of casting c, without carrying that context into its resolution.
#[must_use = "the reason the cost was not paid: nothing is cast then"]
pub fn pay_card_from_pool(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Option<String> {
    g.mana_spent = 0;
    g.mana_colored = false;
    pay_card_extra(g, p, c, generic, pips)
}

/// a further payment for the same spell (X, a kicker): it adds to the record of mana spent on it, which the cast takes
/// (`Ctx::mana_spent`, `mana_colored`: Lavinia, Vexing Bauble, Void Mirror, Chalice of the Void)
#[must_use = "the reason the cost was not paid"]
pub fn pay_card_extra(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Option<String> {
    gather_floating(g, p);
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

/// the coloured mana in a pool (every bucket but the colourless ones)
fn coloured(m: &ManaPool) -> u32 {
    m.total() - m.m[5] - m.k[5] - m.art - m.eldrazi - m.cless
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
    Some(problem(g, p, &pool, generic, pips))
}

/// Pay a cost from p's pool and the engine's floating mana (rituals). Returns None, or the reason it can't.
#[must_use = "nothing was spent when a reason comes back: the ability stops there"]
pub fn pay_from_pool(g: &mut Game, p: PlayerId, generic: u32, pips: &str) -> Option<String> {
    gather_floating(g, p);
    let mut pool = std::mem::take(&mut g.player_mut(p).pool);
    let prev = pool.spending;
    if pool.spending.is_none() {
        pool.spending = g.pay_for.map(Spending::Card);
    }
    let before = coloured(&pool);
    let haste = pool.haste;
    let ok = pool.pay(g, p, generic, pips);
    if ok {
        // the colour of this payment, for a spell's record (`cast::take_mana_record`); added to it while payments for one
        // spell are being summed (`spent_keep`)
        let used = coloured(&pool) < before;
        g.pool_colored = used || (g.spent_keep && g.pool_colored);
    }
    let hasty = haste - pool.haste;
    if hasty > 0
        && let Some(Spending::Card(c)) = pool.spending
        && g.db.get(c).creature
    {
        g.haste_cast = Some((c, g.turn_stamp()));
    }
    let why = if ok { None } else { Some(problem(g, p, &pool, generic, pips)) };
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
    /// the colours only the ability another card lends this source makes, and what it makes then (a tap is one or the
    /// other: Gaea's Cradle under Urborg is {G} for each creature, or {B})
    pub lent: String,
    pub lent_amount: u32,
    /// the land's Auras: the colours each adds with the tap, and how much (counted in `amount`)
    pub auras: Vec<(String, u32)>,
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

/// the colours unit u can make, its own first (the default), then those only a lent ability makes; painlands and
/// Talismans can also make colourless, without the pain
fn unit_colours(g: &Game, u: &Unit) -> String {
    let mut cols: String = "WUBRG".chars().filter(|&c| u.cols.has(c)).collect();
    cols.extend("WUBRG".chars().filter(|&c| u.lent.has(c) && !u.cols.has(c)));
    if u.cols.is_empty() {
        // no colours: {C}, unless the unit stands for a colour of a set that has none now (limited to the commander's
        // identity, and that has no colour): one mana of any colour, never {C} (E3a)
        if crate::impls::colourless::makes_colourless(g, u) {
            cols.push('C');
        } else if cols.is_empty() {
            cols.push_str("WUBRG");
        }
    }
    // (a land Emrakul's grant has too keeps its own {C}; under Blood Moon there is none)
    let painless_c = match u.src {
        Source::Land(l) if exigent_grant(g, l) => !moon_land(g, l) && g.db.get(g.perm(l).card()).tag(Tag::Pain),
        src => pain_source(g, src),
    };
    if painless_c && u.shape != Shape::Lent && !cols.contains('C') {
        cols.push('C');
    }
    cols
}

/// the colour a tap of u makes when none is asked for: its own first, else the first it can make
fn default_colour(g: &Game, u: &Unit) -> char {
    "WUBRG".chars().find(|&c| u.cols.has(c)).or_else(|| unit_colours(g, u).chars().next()).unwrap_or('C')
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
        if is_float(u.src) || matches!(u.src, Source::LandAura(_)) {
            continue; // (an Aura's mana comes with its land's tap: added to the land's source below)
        }
        if u.amt == 0 && matches!(u.src, Source::Land(_)) {
            continue; // no mana to tap for now (Eye of Ugin has no mana ability)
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
            lent: "WUBRG".chars().filter(|&c| u.lent.has(c) && !u.cols.has(c)).collect(),
            lent_amount: u.lent_n,
            auras: vec![],
            restricted: None,
            treasure: false,
            sacrifice: matches!(u.src, Source::Priest(..)),
            pair: u.out_shape() == Shape::Each,
            land: None,
            perm: None,
        };
        // (a source listed twice: the ability that costs mana says so)
        if let (Shape::Filter, Some(act)) = (u.shape, u.act)
            && act.spec.plain != Plain::None
        {
            d.name.push_str(&format!(" ({}, {{T}})", act_cost_text(act)));
        }
        if u.extra != Extra::NONE {
            d.name.push_str(&format!(" (+ {})", extra_text(u.extra)));
        }
        if let Some(kt) = restricted_type(g, u.src).filter(|_| u.shape != Shape::Lent) {
            let plain = if matches!(u.src, Source::Land(_)) { "C" } else { "" };
            d.colours = format!("{plain}WUBRG");
            d.restricted = Some(kt);
        }
        if let Source::RestrLand(l) = u.src {
            d.restricted = restricted_cc_text(g, l).map(|(_, kind)| kind); // (auto-tapping never uses it)
        }
        if matches!(u.src, Source::Priest(..)) && crate::engine::mana::source_restr(g, u.src) == Restr::DarkRites {
            d.restricted = Some("Vampire, Cleric or Demon spell");
            d.name.push_str(" (Vampire, Cleric and Demon spells only)");
        }
        if let Source::Land(l) | Source::RestrLand(l) = u.src {
            let extra = aura_mana(g, p, l);
            d.amount += extra.iter().map(|e| e.1.amt).sum::<u32>();
            for (aura, w) in &extra {
                let colours: String = "WUBRG".chars().filter(|&c| w.cols.has(c)).collect();
                let symbols: String = colours.chars().map(|c| format!("{{{c}}}")).collect();
                d.name.push_str(&format!(" (+ {aura} {symbols})"));
                d.auras.push((colours, w.amt));
            }
        }
        match u.src {
            Source::Treasure => d.treasure = true,
            Source::Land(l) | Source::RestrLand(l) => {
                d.land = pl.lands.iter().position(|&x| x == l);
                // an animated land taps as the creature it became
                d.perm = crate::engine::mana::animated_body(g, l).and_then(|m| pl.perms.iter().position(|&x| x == m));
            }
            Source::Perm(m) | Source::Scion(m) | Source::Priest(m, _) => d.perm = pl.perms.iter().position(|&x| x == m),
            _ => {}
        }
        out.push(d);
    }
    out
}

/// the Auras' extra mana of land l (Wild Growth), each with its Aura's name
fn aura_mana(g: &Game, p: PlayerId, l: PermId) -> Vec<(String, Unit)> {
    human_sources(g, p)
        .into_iter()
        .filter_map(|w| match w.src {
            Source::LandAura(a) if g.perm(a).attached == Some(l) => Some((g.perm(a).name.to_string(), w)),
            _ => None,
        })
        .collect()
}

/// Tap (or sacrifice) source `source_id` from `sources()` for its mana, into p's pool; `colour`: which colour a
/// multi-colour source makes (default: its first). Returns an error string, or None when it worked.
pub fn tap(g: &mut Game, p: PlayerId, source_id: i64, colour: Option<char>) -> Res<Option<String>> {
    let units = human_sources(g, p);
    let land = (source_id >= 0).then(|| units.get(source_id as usize)).flatten().and_then(|u| match u.src {
        Source::Land(l) | Source::RestrLand(l) => Some((l, *u)),
        _ => None,
    });
    let Some((l, own)) = land else { return tap_source(g, p, source_id, colour) };
    let extra = aura_mana(g, p, l);
    // a colour only the Aura makes: the land makes its own (its first), the Aura the one asked for
    let mine = unit_colours(g, &own);
    let asked_of_aura = colour.filter(|&c| !mine.contains(c) && extra.iter().any(|e| e.1.cols.has(c)));
    let why = tap_source(g, p, source_id, if asked_of_aura.is_some() { None } else { colour })?;
    if why.is_some() || !g.perm(l).tapped {
        return Ok(why);
    }
    for (aura, w) in extra {
        let cols: Vec<char> = "WUBRG".chars().filter(|&c| w.cols.has(c)).collect();
        let col = if cols.len() < 2 {
            cols.first().copied()
        } else if let Some(c) = asked_of_aura.filter(|c| cols.contains(c)) {
            Some(c)
        } else {
            let labels: Vec<String> = cols.iter().map(|c| format!("{{{c}}}")).collect();
            let prompt = format!("{aura}: which colour?");
            let k = super::choices::choose_one(g, p, "choose", &prompt, &labels)?;
            cols.get(k).copied()
        };
        let col = col.unwrap_or('C');
        g.player_mut(p).pool.add(col, w.amt);
        crate::glog!(g, "  {} adds {} ({aura})", g.player(p).name, format!("{{{col}}}").repeat(w.amt as usize));
    }
    Ok(None)
}

/// an activation's cost as printed
fn act_cost_text(act: &Act) -> String {
    let mut s = String::new();
    if act.generic > 0 {
        s.push_str(&format!("{{{}}}", act.generic));
    }
    for (k, &n) in act.pips.iter().enumerate() {
        s.push_str(&format!("{{{}}}", &COLOURS[k..=k]).repeat(n as usize));
    }
    let either: Vec<String> = "WUBRG".chars().filter(|&c| act.hybrid.has(c)).map(|c| c.to_string()).collect();
    if !either.is_empty() {
        s.push_str(&format!("{{{}}}", either.join("/")));
    }
    s
}

/// What pays one symbol of an activation's cost
enum Symbol {
    /// {1}
    Generic,
    /// a mana of one of these colours
    Of(Colors),
}

/// pay the cost of the ability of source `src` from p's pool: it activates an ability, so no mana kept for spells pays
/// it (`may_pay_ability`). The person says which mana when more than one kind could pay a symbol. False: nothing was
/// paid, and the pool and the floating mana are as they were
fn pay_activation(g: &mut Game, p: PlayerId, src: Source, act: &Act) -> Res<bool> {
    let (before, floating) = (g.player(p).pool.clone(), g.player(p).mana.clone());
    let spending = before.spending;
    let pay_for = g.pay_for.take();
    g.player_mut(p).pool.spending = match src {
        Source::Land(m) | Source::Perm(m) => Some(Spending::Perm(m)),
        _ => None,
    };
    gather_floating(g, p);
    // (the coloured symbols first: any mana pays the rest)
    let mut symbols = vec![];
    for (k, &n) in act.pips.iter().enumerate() {
        let c = Colors::from_letters(&COLOURS[k..=k]);
        symbols.extend((0..n).map(|_| Symbol::Of(c)));
    }
    if !act.hybrid.is_empty() {
        symbols.push(Symbol::Of(act.hybrid));
    }
    symbols.extend((0..act.generic).map(|_| Symbol::Generic));
    let mut paid = Ok(true);
    for s in symbols {
        paid = pay_one_of_choice(g, p, &s);
        if !matches!(paid, Ok(true)) {
            let pl = g.player_mut(p);
            (pl.pool, pl.mana) = (before, floating);
            break;
        }
    }
    g.player_mut(p).pool.spending = spending;
    g.pay_for = pay_for;
    paid
}

/// Pay what tapping `u` asks, if its ability costs mana: the reason it could not be, with nothing changed. Called only
/// once every other choice of the tap is made and checked
fn pay_to_activate(g: &mut Game, p: PlayerId, u: &Unit) -> Res<Option<String>> {
    if let (Shape::Filter, Some(act)) = (u.shape, u.act)
        && !pay_activation(g, p, u.src, act)?
    {
        return Ok(Some(format!(
            "{} costs {} to activate: tap something else for mana first.",
            source_name(g, u.src),
            act_cost_text(act)
        )));
    }
    Ok(None)
}

fn pay_one_of_choice(g: &mut Game, p: PlayerId, symbol: &Symbol) -> Res<bool> {
    let pool = &g.player(p).pool;
    let fits = |colour: usize| match symbol {
        Symbol::Generic => true,
        Symbol::Of(c) => colour < 5 && c.has(PIPS[colour]),
    };
    let any = |colour: usize| colour == 6 || fits(colour);
    // (what may pay an ability: the plain mana, Karn's, and restricted mana no spell is needed for)
    let mut kinds: Vec<(Activates, String)> = (0..7)
        .filter(|&i| pool.m[i] > 0 && any(i))
        .map(|i| (Activates::Plain(i), if i < 6 { format!("{{{}}}", &COLOURS[i..=i]) } else { "any colour".into() }))
        .collect();
    if pool.art > 0 && matches!(symbol, Symbol::Generic) {
        kinds.push((Activates::Art, "{C} (from Karn)".into()));
    }
    for (i, h) in pool.held.iter().enumerate() {
        let may = pool.held_ok(g, p, h.0);
        let colour = PIPS.iter().position(|c| h.0.kind.letter().starts_with(*c)).unwrap_or(6);
        if h.1 > 0 && may && any(colour) {
            kinds.push((Activates::Held(i), format!("{{{}}} (restricted)", h.0.kind.letter())));
        }
    }
    let k = match kinds.len() {
        0 => return Ok(false),
        1 => 0,
        _ => {
            let labels: Vec<String> = kinds.iter().map(|k| k.1.clone()).collect();
            let what = match symbol {
                Symbol::Generic => "{1}".to_string(),
                Symbol::Of(c) => {
                    let of: Vec<String> = "WUBRG".chars().filter(|&x| c.has(x)).map(|x| x.to_string()).collect();
                    format!("{{{}}}", of.join("/"))
                }
            };
            let prompt = format!("Which mana pays the {what}?");
            match super::choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? {
                Some(k) => k,
                None => return Ok(false),
            }
        }
    };
    let pool = &mut g.player_mut(p).pool;
    match kinds[k].0 {
        Activates::Plain(i) => pool.spend_on_ability(i),
        Activates::Art => pool.art -= 1,
        Activates::Held(i) => pool.held[i].1 -= 1,
    }
    pool.held.retain(|h| h.1 > 0);
    Ok(true)
}

/// `n` mana of `c` a source made into p's pool, spent only as `restr` allows
fn add_made(g: &mut Game, p: PlayerId, restr: Restr, c: char, n: u32) {
    if restr == Restr::None {
        g.player_mut(p).pool.add(c, n);
    } else if restr == Restr::NotNonartifact && c == 'C' {
        let pool = &mut g.player_mut(p).pool;
        (pool.art, pool.art_step) = (pool.art + n, pool.art_step + n);
    } else {
        g.player_mut(p).mana.add_key(Key { restr, kind: Kind::of_letter(c), keep: Keep::Step }, n);
        gather_floating(g, p);
    }
}

/// a floating mana that could pay an activation
#[derive(Clone, Copy)]
enum Activates {
    Plain(usize),
    Art,
    Held(usize),
}

fn tap_source(g: &mut Game, p: PlayerId, source_id: i64, colour: Option<char>) -> Res<Option<String>> {
    let units = human_sources(g, p);
    let Some(u) = (source_id >= 0).then(|| units.get(source_id as usize)).flatten().filter(|u| !is_float(u.src)) else {
        return Ok(Some("That source is gone or already tapped.".into()));
    };
    let mut u = *u;
    let name = g.player(p).name;
    // Nykthos makes as much as the devotion to the colour asked for
    if let (Shape::Filter, Some(act)) = (u.shape, u.act)
        && act.per != [0; 5]
    {
        let c = colour.unwrap_or_else(|| default_colour(g, &u));
        let Some(n) = idx(c).filter(|&k| k < 5 && act.per[k] > 0).map(|k| u32::from(act.per[k])) else {
            return Ok(Some(format!("That source can't make {} mana.", colour_name(c))));
        };
        u.amt = n + u.extra.total();
    }
    // what triggers add comes with either ability, in its own colour (`Extra`); the rest is what the source makes
    let x = u.extra;
    let (base, base_lent) = (u.amt.saturating_sub(x.total()), u.lent_n.saturating_sub(x.total()));
    let restricted = (u.shape != Shape::Lent).then(|| restricted_type(g, u.src)).flatten();
    // the ability another card lends the source, for a colour its own does not make (or makes at a price in life): one
    // mana of that colour, with none of the source's own shape, costs or restrictions
    if u.lent_n > 0 {
        let c = colour.unwrap_or_else(|| default_colour(g, &u));
        let paid = c.to_string();
        if c != 'C' && crate::engine::mana::uses_lent(g, &u, u.lent_n, &paid) {
            spend_unit(g, p, u, u.lent_n, &paid)?;
            g.player_mut(p).pool.add(c, base_lent);
            let sn = unit_label(g, u.src);
            let mana: String = (0..base_lent).map(|_| format!("{{{c}}}")).collect();
            crate::glog!(g, "  {} taps {} for {}", name, sn, mana);
            add_extras(g, p, x, c);
            return Ok(None);
        }
    }
    if let Some(kt) = restricted
        && let Some(col) = colour
            .or_else(|| {
                // the first colour it makes
                matches!(u.src, Source::Perm(_)).then(|| unit_colours(g, &u)).and_then(|cols| cols.chars().next())
            })
            .filter(|&c| c != 'C')
    {
        // ("any color" and "any combination of colors": all five, whatever the commander's colours)
        if !"WUBRG".contains(col) {
            return Ok(Some(format!("That source can't make {} mana.", colour_name(col))));
        }
        let mut colours = vec![col];
        if matches!(u.src, Source::Perm(_)) {
            let labels: Vec<String> = "WUBRG".chars().map(|c| c.to_string()).collect();
            for _ in 1..base {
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
        add_extras(g, p, x, col);
        return Ok(None);
    }
    // (how what it makes divides among its colours, and what that mana may be spent on: the restriction of the ability
    // tapped, never a lent one's)
    let shape = u.out_shape();
    let only = match (u.shape, u.act) {
        (Shape::Filter, Some(act)) => act.spec.restr,
        (Shape::Lent, _) => Restr::None,
        _ => crate::engine::mana::source_restr(g, u.src),
    };
    if shape == Shape::Each {
        // a Karoo, a Signet: one mana of each colour it makes (whole sets of them), whichever button was pressed; the
        // few mana beyond whole sets are of the colour asked for, or the first
        let cols: Vec<char> = "WUBRG".chars().filter(|&c| u.cols.has(c)).collect();
        if let Some(why) = pay_to_activate(g, p, &u)? {
            return Ok(Some(why));
        }
        if cols.is_empty() {
            // (Damping Sphere: the land makes {C} instead of its colours)
            spend_unit(g, p, u, u.amt, "")?;
            add_made(g, p, only, 'C', base);
            let sn = unit_label(g, u.src);
            crate::glog!(g, "  {} taps {} for {}", name, sn, "{C}".repeat(base as usize));
            add_extras(g, p, x, 'C');
            return Ok(None);
        }
        let sets = base / cols.len() as u32;
        let spare = base - sets * cols.len() as u32;
        let extra = colour.filter(|c| cols.contains(c)).unwrap_or(cols[0]);
        let paid: String = cols.iter().collect();
        spend_unit(g, p, u, u.amt, &paid)?;
        let mut shown = String::new();
        for &c in &cols {
            let n = sets + if c == extra { spare } else { 0 };
            add_made(g, p, only, c, n);
            shown.extend((0..n).map(|_| format!("{{{c}}}")));
        }
        let sn = unit_label(g, u.src);
        crate::glog!(g, "  {} taps {} for {}", name, sn, shown);
        add_extras(g, p, x, extra);
        return Ok(None);
    }
    if let Source::RestrLand(l) = u.src {
        // Eldrazi Temple / Shrine of the Forsaken Gods: the restricted {C}{C} (tripled by Nyxbloom) goes into its bucket;
        // Forsaken Monument's extra {C} is a separate trigger and is plain {C}
        let Some((what, _)) = restricted_cc_text(g, l) else { return Ok(Some("That source is gone.".into())) };
        if let Some(why) = pay_to_activate(g, p, &u)? {
            return Ok(Some(why));
        }
        let plain = crate::impls::colourless::monument_count(g, p).min(base);
        let restr = base - plain;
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
        add_extras(g, p, x, 'C');
        return Ok(None);
    }
    let cols = unit_colours(g, &u);
    if matches!(u.src, Source::Perm(_)) && restricted.is_some() {
        let only = if restricted == Some("creature") {
            "Herd Heirloom can only make coloured mana for creature spells."
        } else {
            "Rivaz can only make coloured mana for Dragon creature spells."
        };
        return Ok(Some(only.into()));
    }
    let colour = colour.unwrap_or_else(|| default_colour(g, &u));
    if !cols.contains(colour) {
        return Ok(Some(format!("That source can't make {} mana.", colour_name(colour))));
    }
    // a source of several mana, each one of several colours chosen separately (Relic of Sauron): the colour asked for
    // is the first mana, the person picks each other one
    let choices: Vec<String> = cols.chars().filter(|&c| u.cols.has(c)).map(|c| c.to_string()).collect();
    // (not a unit with no colours of its own: Gilded Lotus's three mana of one colour in a colourless identity, which no
    // colour choice changes; asking for each would also let a person cancel it forever)
    if shape == Shape::Free
        && base >= 2
        && !u.cols.is_empty()
        && choices.len() > 1
        && colour != 'C'
        && (matches!(u.src, Source::Perm(_)) || u.shape == Shape::Filter)
    {
        let mut picked = vec![colour];
        for _ in 1..base {
            let prompt = format!("{}: choose the colour of the next mana", unit_label(g, u.src));
            let Some(k) = super::choices::choose(g, p, "choose", &prompt, &choices, Some("cancel"), None)? else {
                return Ok(Some("Cancelled. Nothing was tapped and no mana was added.".into()));
            };
            picked.push(choices[k].chars().next().unwrap());
        }
        if let Some(why) = pay_to_activate(g, p, &u)? {
            return Ok(Some(why));
        }
        let paid: String = picked.iter().collect();
        spend_unit(g, p, u, u.amt, &paid)?;
        for &c in &picked {
            add_made(g, p, only, c, 1);
        }
        let sn = unit_label(g, u.src);
        let mana: String = picked.iter().map(|c| format!("{{{c}}}")).collect();
        crate::glog!(g, "  {} taps {} for {}", name, sn, mana);
        add_extras(g, p, x, picked[0]);
        return Ok(None);
    }
    if let Some(why) = pay_to_activate(g, p, &u)? {
        return Ok(Some(why));
    }
    let paid = colour.to_string();
    spend_unit(g, p, u, u.amt, &paid)?;
    // Forsaken Monument: a tap of a permanent for {C} adds one more {C} per Monument. A unit with no colours already carries
    // it (`adjust_mana`); a source that makes colours too (a painland, a Leyline'd Ancient Tomb) does not, and the person
    // chose its {C}
    let extra = if colour == 'C' && !u.cols.is_empty() && matches!(u.src, Source::Land(_) | Source::Perm(_)) {
        crate::impls::colourless::monument_count(g, p)
    } else {
        0
    };
    add_made(g, p, only, colour, base + extra);
    let sn = unit_label(g, u.src);
    let mana: String = (0..base + extra).map(|_| format!("{{{colour}}}")).collect();
    crate::glog!(g, "  {} taps {} for {}", name, sn, mana);
    add_extras(g, p, x, colour);
    Ok(None)
}

/// the extra mana triggers add to a tap, for a source's name: "{B}" (Crypt Ghast), "1 of the same type" (Mirari's Wake)
fn extra_text(x: Extra) -> String {
    let mut out: String =
        "WUBRG".chars().enumerate().flat_map(|(k, c)| (0..x.col[k]).map(move |_| format!("{{{c}}}"))).collect();
    if x.same > 0 {
        let plus = if out.is_empty() { "" } else { " and " };
        out.push_str(&format!("{plus}{} of the same type", x.same));
    }
    out
}

/// add the extra mana of a tap that made `made` to p's pool: each of its own colour, "of the same type" of `made`
fn add_extras(g: &mut Game, p: PlayerId, x: Extra, made: char) {
    if x == Extra::NONE {
        return;
    }
    let mut shown = String::new();
    for (k, c) in "WUBRG".chars().enumerate() {
        g.player_mut(p).pool.add(c, u32::from(x.col[k]));
        shown.extend((0..x.col[k]).map(|_| format!("{{{c}}}")));
    }
    g.player_mut(p).pool.add(made, u32::from(x.same));
    shown.extend((0..x.same).map(|_| format!("{{{made}}}")));
    crate::glog!(g, "  {} adds {shown} (triggered)", g.player(p).name);
}

/// Python's `sources_name`
fn unit_label(g: &Game, src: Source) -> String {
    match src {
        Source::Treasure => "a Treasure".into(),
        Source::Land(_) | Source::RestrLand(_) | Source::Perm(_) | Source::Priest(..) => source_name(g, src),
        _ => "a mana source".into(),
    }
}

/// the land and the permanent a source taps
type Tap = (Option<usize>, Option<usize>);

/// The most p could pay right now: floating mana plus every untapped source
pub fn available(g: &Game, p: PlayerId) -> u32 {
    // a source listed twice (a lent ability beside its own, Emrakul's granted {C}{C}) taps once: its largest amount
    let mut by_source: Vec<(Tap, u32)> = vec![];
    let mut total = gathered(g, p).total();
    // a source whose ability costs mana adds what that makes beyond the cost, where that is more than its plain
    // ability and there is any mana to start with
    let units = human_sources(g, p);
    let mut activated: Vec<(Tap, u32)> = vec![];
    for s in sources(g, p) {
        if s.sacrifice {
            continue; // (Priests of Yawgmoth: below)
        }
        if let (Shape::Filter, Some(act)) = (units[s.id].shape, units[s.id].act) {
            activated.push(((s.land, s.perm), s.amount.saturating_sub(act.cost())));
            continue;
        }
        let amount = if s.lent_amount == 0 { s.amount } else { s.amount.max(s.lent_amount) };
        if s.land.is_none() && s.perm.is_none() {
            total += amount;
            continue;
        }
        match by_source.iter_mut().find(|e| e.0 == (s.land, s.perm)) {
            Some(e) => e.1 = e.1.max(amount),
            None => by_source.push(((s.land, s.perm), amount)),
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
    let total = total + by_source.iter().map(|e| e.1).sum::<u32>() + priest_mana;
    if total == 0 {
        return 0;
    }
    let plain = |t: Tap| by_source.iter().find(|e| e.0 == t).map_or(0, |e| e.1);
    total + activated.iter().map(|&(t, n)| n.saturating_sub(plain(t))).sum::<u32>()
}

/// `choices::pay_tax`'s body: an opponent's tax (Rhystic Study, Smothering Tithe, Mystic Remora): ask p whether to
/// pay {n}. Paid from p's floating mana first, then by tapping p's sources (as you would at the table).
pub fn pay_tax(g: &mut Game, p: PlayerId, n: u32, what: &str) -> Res<Paid> {
    pay_tax_ask(g, p, n, what, Some(format!("{what}: pay {{{n}}}?")))
}

/// Could p pay {generic}+pips for a "you may pay"? A person by their pool or by tapping their sources, the AI as its
/// planner sees the board
pub fn could_pay(g: &Game, p: PlayerId, generic: u32, pips: &str) -> bool {
    if super::is_human(g, p) {
        pool_can_pay(g, p, generic, pips) || can_tap_to_pay(g, p, generic, pips)
    } else {
        crate::engine::mana::can_pay(g, p, generic, pips, false)
    }
}

/// "You may pay ...", as a card's code resolves it: a trigger's cost or a resolving effect's (an ability's own cost is
/// `may_pay_own_cost`'s). `costs`: the ways to pay it (two for a hybrid symbol), `what`: the
/// card and what it gets for it. A person who could pay is asked before any mana is spent, their pool's included, and
/// says which way; the AI pays the first way it can (whether it wants to is the caller's test, made before). Which of
/// `costs` was paid, or None
pub fn may_pay(g: &mut Game, p: PlayerId, costs: &[(u32, &str)], what: &str) -> Res<Option<usize>> {
    may_pay_asking(g, p, costs, what, None)
}

/// `may_pay` with the card's own words for the question
pub fn may_pay_asking(
    g: &mut Game,
    p: PlayerId,
    costs: &[(u32, &str)],
    what: &str,
    ask: Option<&str>,
) -> Res<Option<usize>> {
    may_pay_for(g, p, costs, what, ask, None)
}

/// `may_pay` where what is paid is the activation cost of an ability of p's permanent src itself: mana kept for abilities
/// may pay it (`engine::mana::for_ability`)
pub(crate) fn may_pay_own_cost(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    costs: &[(u32, &str)],
    what: &str,
) -> Res<Option<usize>> {
    crate::engine::mana::for_ability(g, src, |g| may_pay_for(g, p, costs, what, None, Some(src)))
}

/// `may_pay_asking`; `src`: the permanent whose ability's own cost this is (None: a tax or a trigger)
fn may_pay_for(
    g: &mut Game,
    p: PlayerId,
    costs: &[(u32, &str)],
    what: &str,
    ask: Option<&str>,
    src: Option<PermId>,
) -> Res<Option<usize>> {
    if !super::is_human(g, p) {
        let pay = |g: &mut Game| -> Res<Option<usize>> {
            let can = |c: &(u32, &str)| crate::engine::mana::can_pay(g, p, c.0, c.1, false);
            let Some(i) = costs.iter().position(can) else { return Ok(None) };
            Ok(crate::engine::mana::pay(g, p, costs[i].0, costs[i].1, false)?.ok().then_some(i))
        };
        return match src {
            Some(_) => pay(g),
            None => crate::engine::mana::not_for_ability(g, pay),
        };
    }
    // (what p could pay is read as it is then paid: with the ability's mana, or without any ability's)
    let could = |g: &mut Game| -> Vec<usize> {
        (0..costs.len()).filter(|&i| could_pay(g, p, costs[i].0, costs[i].1)).collect()
    };
    let can: Vec<usize> = match src {
        Some(_) => could(g),
        None => crate::engine::mana::not_for_ability(g, could),
    };
    if can.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = can.iter().map(|&i| cost_text(costs[i].0, costs[i].1)).collect();
    let ask = ask.map_or_else(|| format!("{what}: pay {}?", labels.join(" or ")), str::to_string);
    if !super::choices::yes_no(g, p, &ask)? {
        return Ok(None);
    }
    let k = if can.len() > 1 {
        super::choices::choose_one(g, p, "choose", &format!("{what}: pay which?"), &labels)?
    } else {
        0
    };
    let i = can[k.min(can.len() - 1)];
    Ok(pay_cost_for(g, p, costs[i].0, costs[i].1, what, None, src)?.then_some(i))
}

/// `pay_tax` with its own question (None: no question, pay if it can)
pub fn pay_tax_ask(g: &mut Game, p: PlayerId, n: u32, what: &str, prompt: Option<String>) -> Res<Paid> {
    pay_cost_ask(g, p, n, "", what, prompt)
}

/// `pay_tax_ask` for a cost that is part of casting card c (the cost increase on a free cast): mana restricted to the
/// card may pay it
pub fn pay_tax_for(g: &mut Game, p: PlayerId, c: CardId, n: u32, what: &str, prompt: Option<String>) -> Res<bool> {
    paying_for(g, p, c, |g| Ok(pay_cost_inner(g, p, n, "", what, prompt)?.is_some()))
}

/// `pay_tax_ask` for a cost with coloured pips too (Tombstone Stairwell's cumulative upkeep: {2}{B}{B}): ask p whether to
/// pay `generic` and `pips` (None: no question, pay if it can). Paid from p's floating mana first, then by tapping p's sources.
/// A tax or a trigger's cost: an ability's own is `pay_own_cost_ask`'s.
pub fn pay_cost_ask(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
    prompt: Option<String>,
) -> Res<Paid> {
    Ok(Paid(pay_cost_for(g, p, generic, pips, what, prompt, None)?))
}

/// `pay_cost_ask` for the activation cost of an ability of p's permanent src itself: mana kept for abilities may pay it
pub(crate) fn pay_own_cost_ask(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
) -> Res<bool> {
    crate::engine::mana::for_ability(g, src, |g| pay_cost_for(g, p, generic, pips, what, None, Some(src)))
}

/// `pay_cost_ask`; `src`: the permanent whose ability's own cost this is (None: a tax or a trigger, which mana kept for
/// abilities can't pay, rule 106.6)
fn pay_cost_for(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
    prompt: Option<String>,
    src: Option<PermId>,
) -> Res<bool> {
    let prev = std::mem::replace(&mut g.player_mut(p).pool.spending, src.map(Spending::Perm));
    let prev_pay = g.pay_for.take();
    let ability = std::mem::replace(&mut g.paying_ability, src.map(|m| (p, m)));
    let result = pay_cost_inner(g, p, generic, pips, what, prompt);
    g.player_mut(p).pool.spending = prev;
    g.pay_for = prev_pay;
    g.paying_ability = ability;
    Ok(result?.is_some())
}

/// p pays the cost increase {n} on spell c, cast without paying its mana cost (`cast::pay_free`): asked, then tapped for
/// them as `pay_tax` does. It is the mana spent on the spell (`cast::take_mana_record`).
pub fn pay_free_tax(g: &mut Game, p: PlayerId, c: CardId, n: u32, prompt: Option<String>) -> Res<Paid> {
    let name = g.db.get(c).name.to_string();
    let what = format!("the cost increase on {name}");
    let prompt = prompt.or_else(|| Some(format!("{name}: pay {{{n}}} (a cost increase) to cast it?")));
    let result = paying_for(g, p, c, |g| pay_cost_inner(g, p, n, "", &what, prompt));
    let Some(colour) = result? else { return Ok(Paid(false)) };
    (g.mana_spent, g.mana_colored, g.pool_colored) = (n, colour, colour);
    Ok(Paid(true))
}

fn pay_cost_inner(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
    prompt: Option<String>,
) -> Res<Option<bool>> {
    let name = g.player(p).name;
    // K'rrik: each {B} in mana or 2 life (the choices of `engine::mana::pay_ability`, the mana part tapped here)
    let phy: String = match crate::impls::krrik::out(g, p) {
        true => pips.chars().filter(|&c| c == 'B').collect(),
        false => String::new(),
    };
    let mut ways = crate::engine::mana::symbol_choices(pips, &phy);
    ways.retain(|(life, left)| {
        crate::engine::mana::can_pay_life(g, p, *life)
            && (can_tap_inner(g, p, None, generic, left, false) || can_tap_inner(g, p, None, generic, left, true))
    });
    if ways.is_empty() {
        crate::glog!(g, "    {} can't pay {} for {}", name, cost_text(generic, pips), what);
        return Ok(None);
    }
    if let Some(q) = prompt
        && !super::choices::yes_no(g, p, &q)?
    {
        return Ok(None);
    }
    let (mut life, mut pips) = (0, pips.to_string());
    if !phy.is_empty() {
        let Some(k) = ask_way(g, p, what, &phy, &pips, &ways)? else { return Ok(None) };
        (life, pips) = ways.swap_remove(k);
    }
    let pips = pips.as_str();
    // a sacrifice for mana (Priest of Yawgmoth) is the person's own choice: asked before any land is tapped, and only
    // when the automatic tapping could not pay without it
    if !can_tap_inner(g, p, None, generic, pips, false) && !sacrifice_until_tappable(g, p, generic, pips, what)? {
        return Ok(None);
    }
    if !tap_to_pay(g, p, generic, pips)? {
        return Ok(None);
    }
    let mut pool = std::mem::take(&mut g.player_mut(p).pool);
    let before = coloured(&pool);
    let ok = pool.pay(g, p, generic, pips);
    let colour = coloured(&pool) < before;
    g.player_mut(p).pool = pool;
    if !ok {
        return Ok(None);
    }
    crate::glog!(g, "    {} pays {} for {}", name, cost_text(generic, pips), what);
    crate::glog!(g, "    {} pays {} for {}", name, cost_text(generic, pips), what);
    if life > 0 {
        crate::engine::life::lose_life(g, p, life, Some(p), "life", Some(false))?;
    }
    Ok(Some(colour))
}

/// A payment the automatic tapping could not finish alone: the person may sacrifice for mana (Priest of Yawgmoth: it is
/// never done for them, CR 605.3a lets them activate it as they are asked to pay), one question for each sacrifice, until
/// the automatic tapping can pay the rest. Nothing is tapped for the payment yet, so a refusal (false) leaves the lands
/// as they were; the mana of a sacrifice already made stays in the pool.
fn sacrifice_until_tappable(g: &mut Game, p: PlayerId, generic: u32, pips: &str, what: &str) -> Res<bool> {
    for _ in 0..64 {
        if can_tap_inner(g, p, None, generic, pips, false) {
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
    Ok(can_tap_inner(g, p, None, generic, pips, false))
}

/// Whether the automatic tapping can pay, without tapping sources or spending mana. A yes may rest on a sacrifice:
/// `tap_to_pay` asks before it makes one.
pub fn can_tap_to_pay(g: &Game, p: PlayerId, generic: u32, pips: &str) -> bool {
    can_tap_inner(g, p, None, generic, pips, true)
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
    can_tap_to_pay_for(g, p, c, generic, pips)
}

/// `could_pay` with permanent m gone (it is sacrificed for the same cost)
pub fn could_pay_without(g: &Game, p: PlayerId, m: PermId, generic: u32, pips: &str) -> bool {
    let mut without = g.clone();
    without.perm_mut(m).tapped = true;
    could_pay(&without, p, generic, pips)
}

/// `can_tap_to_pay` for the mana cost of casting card c: mana restricted to it counts, mana it can't use does not.
/// Every price of a cast is asked here, and paid by `tap_to_pay_for`
pub fn can_tap_to_pay_for(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> bool {
    can_tap_inner(g, p, Some(c), generic, pips, true)
}

/// `tap_to_pay` for the mana cost of casting card c (`paying_for`)
pub fn tap_to_pay_for(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Res<bool> {
    paying_for(g, p, c, |g| tap_to_pay(g, p, generic, pips))
}

/// Run `f` with card c as what p is paying for: both the sources (`Game::pay_for`) and the pool (`Spending`) know it,
/// and are restored whatever happens
pub fn paying_for<T>(g: &mut Game, p: PlayerId, c: CardId, f: impl FnOnce(&mut Game) -> T) -> T {
    let pay_for = g.pay_for.replace(c);
    let spending = g.player_mut(p).pool.spending.replace(Spending::Card(c));
    let out = f(g);
    g.player_mut(p).pool.spending = spending;
    g.pay_for = pay_for;
    out
}

/// Run `f`, which pays for and uses an activated ability of p's permanent m: restricted mana reads whose it is, from
/// the sources (`Game::paying_ability`) and from the pool (`Spending::Perm`; rule 106.6)
pub(crate) fn for_ability_of<T>(g: &mut Game, p: PlayerId, m: PermId, f: impl FnOnce(&mut Game) -> T) -> T {
    let spending = g.player_mut(p).pool.spending.replace(Spending::Perm(m));
    let out = crate::engine::mana::for_ability(g, m, f);
    g.player_mut(p).pool.spending = spending;
    out
}

/// `can_tap_to_pay`; `card`: the card whose cast is paid for (None: what is already being paid for); `sacrifice`: with
/// what Priest of Yawgmoth could sacrifice
fn can_tap_inner(g: &Game, p: PlayerId, card: Option<CardId>, generic: u32, pips: &str, sacrifice: bool) -> bool {
    let pool = match card {
        Some(c) => card_cost_problem(g, p, c, generic, pips).is_none(),
        None => pool_can_pay(g, p, generic, pips),
    };
    pool || auto_plan(g, p, card, generic, pips, sacrifice).is_some()
}

/// What the automatic payment would tap: the planner's payment (`mana::plan_pay`: every way to pay, sacrificing as
/// little as it can, then the least life) from the mana floating in p's pool, then p's sources. `can_tap_to_pay`
/// promises exactly this plan and `tap_to_pay` carries it out, asking first about anything it would sacrifice
struct Auto {
    units: Vec<Unit>,
    /// the first `pooled` units are mana already in the pool
    pooled: usize,
    used: Vec<u32>,
    col: Vec<String>,
    /// the life the taps take that can take p to 0
    fatal: i32,
}

/// what a tap of `src` for mana would give up (`engine::mana::sacrificed_by`), in words
fn sacrifice_text(g: &Game, src: Source) -> Option<String> {
    Some(match sacrificed_by(g, src)? {
        Gives::Treasure => "a Treasure".into(),
        Gives::Itself(m) => g.perm(m).name.to_string(),
        Gives::Food => "a Food (Gilded Goose)".into(),
        Gives::Card(c) => format!("{} (exiled from your hand)", g.db.get(c).name),
        Gives::Artifact | Gives::Land => source_name(g, src),
    })
}

/// `sacrifice`: with what Priest of Yawgmoth could sacrifice for mana; `card` as for `can_tap_inner`
fn auto_plan(g: &Game, p: PlayerId, card: Option<CardId>, generic: u32, pips: &str, sacrifice: bool) -> Option<Auto> {
    let mut pool = gathered(g, p);
    if let Some(c) = card {
        pool.spending = Some(Spending::Card(c));
    }
    let pay_for = match pool.spending {
        Some(Spending::Card(c)) => Some(c),
        _ => None,
    };
    let mut units = pool_units(g, p, pool);
    let pooled = units.len();
    units.extend(auto_units(g, p, pay_for));
    if sacrifice {
        // each Priest of Yawgmoth taps once, for one artifact, and an artifact is sacrificed once
        let mut priests: Vec<Unit> =
            human_sources(g, p).into_iter().filter(|w| matches!(w.src, Source::Priest(..))).collect();
        priests.sort_by_key(|w| std::cmp::Reverse(w.amt));
        let mut taken = vec![];
        for w in priests {
            let Source::Priest(m, a) = w.src else { continue };
            if !crate::engine::mana::restr_ok_for(g, p, pay_for, crate::engine::mana::source_restr(g, w.src)) {
                continue; // (Master of Dark Rites' {B}{B}{B} is for its three creature types)
            }
            if !taken.iter().any(|&(x, y)| x == m || y == a) {
                taken.push((m, a));
                units.push(w);
            }
        }
    }
    // a creature with several mana abilities (Agatha's Soul Cauldron) taps once for one of them: plan with one at a time
    let on = |w: &Unit, m: PermId| w.src == Source::Perm(m);
    let many: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            units.iter().filter(|w| on(w, m)).count() > 1 && crate::impls::t6_legends1::one_tap(g, p, m)
        })
        .collect();
    let mut choices = vec![units];
    for m in many {
        choices = choices
            .into_iter()
            .flat_map(|u| {
                let ways: Vec<usize> = (0..u.len()).filter(|&i| on(&u[i], m)).collect();
                ways.into_iter().map(move |keep| {
                    let kept = u.iter().enumerate().filter(|&(i, w)| i == keep || !on(w, m));
                    kept.map(|(_, w)| *w).collect::<Vec<_>>()
                })
            })
            .take(64)
            .collect();
    }
    choices.into_iter().find_map(|units| {
        let Plan { used, col, price, .. } = plan_priced(g, &units, generic, pips, true)?;
        Some(Auto { units, pooled, used, col, fatal: price.fatal })
    })
}

/// the pool's mana (and the engine's floating mana) that may pay for what is being paid for now, a unit each
fn pool_units(g: &Game, p: PlayerId, pool: ManaPool) -> Vec<Unit> {
    let mut out = vec![];
    // (mana restricted to spells can't pay what activates a "{1}, {T}" source: `Shape::Convoke`)
    let mut add_as = |c: char, n: u32, shape: Shape| {
        let cols = match c {
            'C' => crate::cards::Colors::NONE,
            'A' => crate::cards::Colors::from_letters("WUBRG"),
            c => crate::cards::Colors::from_letters(&c.to_string()),
        };
        out.extend((0..n.min(1000)).map(|_| Unit::shaped(Source::float(Kind::of_letter(c)), cols, 1, shape)));
    };
    let mut add = |c: char, n: u32| add_as(c, n, Shape::Free);
    let buckets = ['W', 'U', 'B', 'R', 'G', 'C', 'A'];
    for (i, &c) in buckets.iter().enumerate() {
        add(c, pool.m[i]);
    }
    if pool.art_ok(g) {
        add('C', pool.art);
    }
    let mut add = |c: char, n: u32| add_as(c, n, Shape::Convoke);
    if matches!(pool.spending, Some(Spending::Card(_))) {
        add('A', pool.spell);
    }
    if pool.k_ok(g, p) {
        for (i, &c) in buckets.iter().take(6).enumerate() {
            add(c, pool.k[i]);
        }
    }
    let creature = |t: Option<&str>| match pool.spending {
        Some(Spending::Card(c)) => {
            g.db.get(c).creature && t.is_none_or(|t| crate::impls::galadriel::card_is(g, p, c, intern(t)))
        }
        _ => false,
    };
    for (i, &c) in buckets.iter().take(5).enumerate() {
        if creature(Some("dragon")) {
            add(c, pool.dragon[i]);
        }
        if creature(None) {
            add(c, pool.creature[i]);
        }
    }
    let (eldrazi, cless) = pool.restricted_ok(g);
    if eldrazi {
        add('C', pool.eldrazi);
    }
    if cless {
        add('C', pool.cless);
    }
    for &(key, n) in pool.held.iter().filter(|h| pool.held_ok(g, p, h.0)) {
        let shape = if key.restr == Restr::NotNonartifact { Shape::Free } else { Shape::Convoke };
        add_as(key.kind.letter().chars().next().unwrap_or('A'), n, shape);
    }
    out
}

/// tap what the plan uses, all the mana each tap makes going to the pool
fn auto_pay(g: &mut Game, p: PlayerId, plan: Auto) -> Res {
    let Auto { units: u, pooled, used, col, .. } = plan;
    let u = crate::engine::mana::as_planned(&u, &col).into_owned();
    let name = g.player(p).name;
    // pool mana that pays an activation's cost is gone
    for i in 0..pooled {
        if let Source::Pool(key) = u[i].src {
            for _ in col[i].chars().filter(|&c| activation_pip(c)) {
                g.player_mut(p).pool.spend_on_activation(key.kind);
            }
        }
    }
    // what the payment leaves floating: all the mana of each tap goes to the pool, which pays what was asked out of it
    let floats = crate::engine::mana::float_plan(g, Some(p), &u, &used, &col);
    let mut keep = [0u32; 7];
    for &(kind, n, _) in floats.iter().flatten() {
        keep[idx(kind.letter().chars().next().unwrap_or('A')).unwrap_or(6)] += n;
    }
    for i in spend_order(g, &u, &used, &col) {
        if i < pooled || used[i] == 0 {
            continue;
        }
        let w = u[i];
        let lent = uses_lent(g, &w, used[i], &col[i]);
        if !matches!(w.src, Source::LandAura(_)) {
            let sn = unit_label(g, w.src);
            spend_unit(g, p, w, used[i], &col[i])?;
            crate::glog!(g, "  {} taps {}", name, sn);
        }
        // (what paid another source's activation is spent: it never reaches the pool)
        for c in col[i].chars().filter(|&c| !activation_pip(c) && c != OWN_FILTER) {
            g.player_mut(p).pool.add(c, 1);
        }
        if !matches!(w.src, Source::Perm(m) if crate::impls::t6_mana::mana_on_demand(g, m)) {
            // (the mana that activated another source is spent: it does not float)
            let spent = col[i].chars().filter(|&c| c != 'F').count() as u32;
            float_made(g, p, &u, &used, &col, i, lent, spent, &col[i], &floats[i]);
        }
    }
    land_aura_taps(g, p, &u, &used, &floats)?;
    gather_floating(g, p);
    g.player_mut(p).pool.keep = keep;
    Ok(())
}

/// Tap p's sources into the pool until the pool can pay `generic` + `pips` (as a person does at the table before a
/// cast the ability itself pays for), by the plan `can_tap_to_pay` found. A plan that sacrifices anything asks first.
/// True if the pool can pay in the end; false, and nothing tapped or sacrificed, if no plan pays or the person says no.
pub fn tap_to_pay(g: &mut Game, p: PlayerId, generic: u32, pips: &str) -> Res<bool> {
    if pool_can_pay(g, p, generic, pips) {
        gather_floating(g, p);
        return Ok(true);
    }
    let Some(plan) = auto_plan(g, p, None, generic, pips, true) else { return Ok(false) };
    let lost: Vec<String> = (plan.pooled..plan.units.len())
        .filter(|&i| plan.used[i] > 0)
        .filter_map(|i| sacrifice_text(g, plan.units[i].src))
        .collect();
    let life = g.player(p).life;
    // (a payment that takes p to 0 or less is legal, and asked first)
    let dies = plan.fatal > 0 && plan.fatal >= life;
    if !lost.is_empty() || dies {
        let cost = cost_text(generic, pips);
        let mut prompt = match lost.is_empty() {
            true => format!("Pay {cost}?"),
            false => format!("Sacrifice {} for mana to pay {cost}?", lost.join(", ")),
        };
        if dies {
            prompt = format!("{prompt} The mana costs {} life and you have {life}.", plan.fatal);
        }
        match super::choices::yes_no(g, p, &prompt) {
            Ok(true) => {}
            Ok(false) | Err(Stop::Cancelled) => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    gather_floating(g, p);
    auto_pay(g, p, plan)?;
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
                        card_extra_problem(g, p, c, crate::engine::mana::symbol_generic(g, p, c, gn, pips, left), left)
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
