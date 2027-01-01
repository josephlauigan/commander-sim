//! A spell's total cost (CR 601.2f) and what became of a payment.
//!
//! A [`Cost`] is final: every increase, reduction and minimum is in it. Only a `Cost` pays for a spell
//! (`mana::pay_spell`); the printed cost and the costs card code names (a flash, warp or evoke cost) are bare numbers
//! and go through `mana::pay_cast`, which makes the `Cost` from them. The two are different types, so a final cost
//! cannot be increased a second time and a printed one cannot be paid without its increases.

/// What a spell costs now. `mana::cost_of` and its kin make it, and nothing outside the engine can. It keeps the parts
/// of the total (CR 601.2f) apart, so that an additional cost chosen afterwards (`plus`) is priced as if it had been
/// there from the start: increases and reductions are one sum of generic mana, a reduction takes generic mana only, and
/// a minimum (Trinisphere) is applied to the whole.
#[derive(Clone, Debug, Default)]
pub struct Cost {
    /// the generic part after every increase and reduction, before the floor at 0: below 0 it is a reduction not used up
    raw: i64,
    /// symbols that mana of any colour or type may pay, and that no reduction takes off (they were coloured)
    any: u32,
    pips: String,
    /// the least the total may be
    min: u32,
    /// symbols K'rrik lets life pay: not in `pips`, still counted by the minimum
    life: u32,
    /// coloured symbols a reduction can still take off an addition (Morophon, one of each colour)
    off: String,
}

impl Cost {
    /// a total with nothing kept back: `generic` and `pips` as they are
    pub(in crate::engine) fn new(generic: u32, pips: String) -> Self {
        Cost { raw: generic as i64, pips, ..Cost::default() }
    }

    /// the parts of a total, from the cost pipeline
    pub(in crate::engine) fn parted(raw: i64, any: u32, pips: String, min: u32, life: u32, off: String) -> Self {
        Cost { raw, any, pips, min, life, off }
    }

    /// the total once `pips` is what mana pays of its symbols and life the rest (`mana::symbol_cost`): `floor` is the
    /// generic mana a minimum still asks for beside them
    pub(in crate::engine) fn chosen(&self, floor: u32, pips: String) -> Cost {
        Cost::new(self.generic().max(floor), pips)
    }

    /// the generic mana
    pub fn generic(&self) -> u32 {
        let generic = u32::try_from(self.raw.max(0)).unwrap_or(u32::MAX).saturating_add(self.any);
        generic.max(self.min.saturating_sub(self.pips.chars().count() as u32 + self.life))
    }

    /// the coloured (and {C}) symbols
    pub fn pips(&self) -> &str {
        &self.pips
    }

    /// the mana in all
    pub fn total(&self) -> u32 {
        self.generic().saturating_add(self.pips.chars().count() as u32)
    }

    /// the same total with these coloured symbols in place of its own: what is left to pay with mana once K'rrik's {B}
    /// is paid with life (still counted by a minimum), or one the price had dropped is paid with mana after all. Not
    /// for a printed Phyrexian symbol: price that again by life (`mana::cost_of_choosing`)
    pub fn with_pips(&self, pips: String) -> Cost {
        let life = (self.life + self.pips.chars().count() as u32).saturating_sub(pips.chars().count() as u32);
        Cost { pips, life, ..self.clone() }
    }

    /// this cost with an additional cost chosen as the spell is cast (a kicker, an {X}, a target beyond the first): part
    /// of the one total (601.2f)
    pub fn plus(&self, generic: u32, pips: &str) -> Cost {
        let mut off = self.off.clone();
        let mut all = self.pips.clone();
        for c in pips.chars() {
            match off.find(c) {
                Some(i) => {
                    off.remove(i);
                }
                None => all.push(c),
            }
        }
        Cost { raw: self.raw.saturating_add(generic as i64), pips: all, off, ..self.clone() }
    }

    /// this total with nothing left over to cover an addition (an alternative cost was paid in its place, or what is
    /// added is the cost of something else)
    pub fn no_slack(&self) -> Cost {
        Cost::new(self.generic(), self.pips.clone())
    }

    /// the same total, its coloured symbols payable with mana of any colour ("spend mana as though it were mana of any
    /// colour"). A {C} stays: colourless is no colour (CR 105.1, 107.4c)
    pub fn any_colour(&self) -> Cost {
        let kept: String = self.pips.chars().filter(|&c| c == 'C').collect();
        let any = self.any + (self.pips.chars().count() - kept.chars().count()) as u32;
        Cost { any, pips: kept, ..self.clone() }
    }

    /// what mana has to pay when other things pay the rest (convoke: tapped creatures): never more than the cost
    pub fn left(&self, generic: u32, pips: String) -> Cost {
        Cost::new(generic.min(self.generic()), pips)
    }

    /// what of this total is still paid when the card is cast without paying its mana cost `own` (CR 118.9d): the cost
    /// increases (`tax`) and what is added to the mana cost
    pub(crate) fn beyond(&self, own: &Cost, tax: &Cost) -> Cost {
        let mut more = self.pips.clone();
        for x in own.pips.chars() {
            if let Some(i) = more.find(x) {
                more.remove(i);
            }
        }
        Cost::new(tax.total() + self.generic().saturating_sub(own.generic()), more)
    }

    /// the same total with these colours asked of as much of its generic mana (converge: which colours pay it)
    pub(crate) fn coloured(&self, colours: &str) -> Cost {
        let n = colours.chars().count() as u32;
        Cost::new(self.generic().saturating_sub(n), format!("{}{colours}", self.pips))
    }

    /// a further reduction of the generic part only (Emet-Selch off a card cast from a graveyard through another
    /// card's cost), never below a minimum total (Trinisphere)
    pub fn reduced(mut self, off: u32, floor: u32) -> Cost {
        self.raw = self.raw.saturating_sub(off as i64);
        if off > 0 {
            self.min = self.min.max(floor);
        }
        self
    }

    /// the numbers, for a test or a sum that is only checked. Never to be paid from: that would apply the increases a
    /// second time
    #[doc(hidden)]
    pub fn parts(&self) -> (u32, String) {
        (self.generic(), self.pips.clone())
    }

    /// a cost as a test states it. Never in the engine: see `tests/fix_choices7.rs`
    #[doc(hidden)]
    pub fn stated(generic: u32, pips: &str) -> Cost {
        Cost::new(generic, pips.to_string())
    }
}

impl PartialEq for Cost {
    fn eq(&self, o: &Cost) -> bool {
        self.generic() == o.generic() && self.pips == o.pips
    }
}

impl PartialEq<(u32, String)> for Cost {
    fn eq(&self, o: &(u32, String)) -> bool {
        self.generic() == o.0 && self.pips == o.1
    }
}

/// Whether the mana was paid. When it was not, nothing was spent, and the caller stops: nothing is cast.
#[must_use = "a payment that was not made stops the cast or the ability"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paid(pub bool);

impl Paid {
    pub fn ok(self) -> bool {
        self.0
    }

    /// The caller asked first whether it could be paid, and nothing moved since: not paying it now is a bug.
    #[track_caller]
    pub fn checked(self) -> bool {
        debug_assert!(self.0, "a payment failed after its check passed");
        self.0
    }
}
