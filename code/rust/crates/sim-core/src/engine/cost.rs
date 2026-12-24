//! A spell's total cost (CR 601.2f) and what became of a payment.
//!
//! A [`Cost`] is final: every increase, reduction and minimum is in it. Only a `Cost` pays for a spell
//! (`mana::pay_spell`); the printed cost and the costs card code names (a flash, warp or evoke cost) are bare numbers
//! and go through `mana::pay_cast`, which makes the `Cost` from them. The two are different types, so a final cost
//! cannot be increased a second time and a printed one cannot be paid without its increases.

/// What a spell costs now. `mana::cost_of` and its kin make it, and nothing outside the engine can.
#[derive(Clone, Debug)]
pub struct Cost {
    generic: u32,
    pips: String,
    /// the part of an additional cost this total already covers: what a reduction had left over, or what a minimum
    /// (Trinisphere) raised the total by
    slack: u32,
}

impl Cost {
    pub(in crate::engine) fn new(generic: u32, pips: String, slack: u32) -> Self {
        Cost { generic, pips, slack }
    }

    /// the generic mana
    pub fn generic(&self) -> u32 {
        self.generic
    }

    /// the coloured (and {C}) symbols
    pub fn pips(&self) -> &str {
        &self.pips
    }

    /// the mana in all
    pub fn total(&self) -> u32 {
        self.generic + self.pips.chars().count() as u32
    }

    /// the same total with these coloured symbols in place of its own: what is left to pay with mana once a Phyrexian
    /// symbol is paid with life, or one the price had dropped is paid with mana after all
    pub fn with_pips(&self, pips: String) -> Cost {
        Cost { generic: self.generic, pips, slack: self.slack }
    }

    /// this cost with an additional cost chosen as the spell is cast (a kicker, an {X}, a target beyond the first).
    /// It is part of the total (601.2f): what a reduction or a minimum left over covers its share
    pub fn plus(&self, generic: u32, pips: &str) -> Cost {
        let add = generic + pips.chars().count() as u32;
        let covered = self.slack.min(add);
        Cost {
            generic: (self.generic + generic).saturating_sub(covered),
            pips: format!("{}{pips}", self.pips),
            slack: self.slack - covered,
        }
    }

    /// what is still to pay for an additional cost chosen after this cost was paid (an {X} or a kicker paid apart)
    pub fn still_due(&self, generic: u32, pips: &str) -> Cost {
        let covered = self.slack.min(generic + pips.chars().count() as u32);
        Cost { generic: generic.saturating_sub(covered), pips: pips.to_string(), slack: 0 }
    }

    /// this cost with nothing left over to cover an addition (an alternative cost was paid in its place)
    pub fn no_slack(&self) -> Cost {
        Cost { generic: self.generic, pips: self.pips.clone(), slack: 0 }
    }

    /// the same total, payable with mana of any colour ("spend mana as though it were mana of any colour")
    pub fn any_colour(&self) -> Cost {
        Cost { generic: self.total(), pips: String::new(), slack: self.slack }
    }

    /// what mana has to pay when other things pay the rest (convoke: tapped creatures): never more than the cost
    pub fn left(&self, generic: u32, pips: String) -> Cost {
        Cost { generic: generic.min(self.generic), pips, slack: self.slack }
    }

    /// a further reduction of the generic part only (Emet-Selch off a card cast from a graveyard through another
    /// card's cost), never below a minimum total (Trinisphere)
    pub fn reduced(mut self, off: u32, floor: u32) -> Cost {
        self.generic = self.generic.saturating_sub(off);
        if off > 0 {
            self.generic = self.generic.max(floor.saturating_sub(self.pips.chars().count() as u32));
        }
        self
    }

    /// the numbers, for a test or a sum that is only checked. Never to be paid from: that would apply the increases a
    /// second time
    #[doc(hidden)]
    pub fn parts(&self) -> (u32, String) {
        (self.generic, self.pips.clone())
    }

    /// a cost as a test states it. Never in the engine: see `tests/fix_choices7.rs`
    #[doc(hidden)]
    pub fn stated(generic: u32, pips: &str) -> Cost {
        Cost { generic, pips: pips.to_string(), slack: 0 }
    }
}

impl PartialEq for Cost {
    fn eq(&self, o: &Cost) -> bool {
        self.generic == o.generic && self.pips == o.pips
    }
}

impl PartialEq<(u32, String)> for Cost {
    fn eq(&self, o: &(u32, String)) -> bool {
        self.generic == o.0 && self.pips == o.1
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
