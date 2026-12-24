//! The tokens the engine keeps as numbers: Treasure, Food, Clue, Blood, and the Incubator (its +1/+1 counters: one token
//! while there are any). A phased-out token does not exist (702.26), so what is there and what is phased out are kept
//! apart, and both are private: everything outside reads what is there (`there`), and changes it through the verbs here,
//! which never reach a token that is phased out.

/// counts of the counted tokens
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenCounts {
    pub treasures: u32,
    /// how many of `treasures` are tapped (Tataru Taru, "artifacts enter tapped"): they untap in the owner's untap step,
    /// make no mana until then (the ability needs {T}) but can still be sacrificed to a cost
    pub tapped_treasures: u32,
    pub foods: u32,
    pub clues: u32,
    /// Blood tokens (Restless Bloodseeker; impls/sheoldred.rs)
    pub bloods: u32,
    /// Sunfall's Incubator: its +1/+1 counters (0: none)
    pub incubator: i32,
}

impl TokenCounts {
    /// the tokens of this kind ('Treasure', 'Food', 'Clue', 'Blood')
    pub fn of(&self, kind: &str) -> u32 {
        match kind {
            "Treasure" => self.treasures,
            "Food" => self.foods,
            "Clue" => self.clues,
            "Blood" => self.bloods,
            "Incubator" => u32::from(self.incubator > 0),
            _ => 0,
        }
    }

    /// how many tokens these are
    pub fn total(&self) -> u32 {
        [self.treasures, self.foods, self.clues, self.bloods, u32::from(self.incubator > 0)]
            .into_iter()
            .fold(0, u32::saturating_add)
    }

    fn of_mut(&mut self, kind: &str) -> &mut u32 {
        match kind {
            "Treasure" => &mut self.treasures,
            "Food" => &mut self.foods,
            "Clue" => &mut self.clues,
            "Blood" => &mut self.bloods,
            _ => panic!("no counted token of kind {kind}"),
        }
    }

    fn add(&mut self, o: TokenCounts) {
        self.treasures = self.treasures.saturating_add(o.treasures);
        self.tapped_treasures = self.tapped_treasures.saturating_add(o.tapped_treasures);
        self.foods = self.foods.saturating_add(o.foods);
        self.clues = self.clues.saturating_add(o.clues);
        self.bloods = self.bloods.saturating_add(o.bloods);
        self.incubator = self.incubator.saturating_add(o.incubator);
    }
}

/// a player's counted tokens
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CountedTokens {
    there: TokenCounts,
    /// phased out with their controller's permanents (Teferi's Protection), until that player's untap step
    out: TokenCounts,
}

impl CountedTokens {
    /// the tokens that are there
    pub fn there(&self) -> TokenCounts {
        self.there
    }

    /// make n tokens of `kind`; `tapped` (Treasure alone is ever read as tapped): they come in tapped
    pub fn make(&mut self, kind: &str, n: u32, tapped: bool) {
        let c = self.there.of_mut(kind);
        *c = c.saturating_add(n);
        if tapped && kind == "Treasure" {
            self.there.tapped_treasures = self.there.tapped_treasures.saturating_add(n);
        }
    }

    /// the Incubator token gets k more +1/+1 counters, the first ones making it (Sunfall)
    pub fn incubate(&mut self, k: i32) {
        self.there.incubator = self.there.incubator.saturating_add(k);
    }

    /// k more +1/+1 counters on the Incubator token, if there is one (proliferate, Doubling Season)
    pub fn grow_incubator(&mut self, k: i32) {
        if self.there.incubator > 0 {
            self.incubate(k);
        }
    }

    /// the Incubator token transforms: it is a creature now; returns its counters
    pub fn hatch_incubator(&mut self) -> i32 {
        std::mem::take(&mut self.there.incubator)
    }

    /// a Treasure's mana ability: tap it and sacrifice it (an untapped one). False if none is left.
    pub fn spend_treasure(&mut self) -> bool {
        let had = self.there.treasures > 0;
        self.there.treasures = self.there.treasures.saturating_sub(1);
        self.there.tapped_treasures = self.there.tapped_treasures.min(self.there.treasures);
        had
    }

    /// up to n tokens of `kind` go as a cost or by an effect that takes them one by one (sacrificed, returned to a hand):
    /// a tapped Treasure first, it can't make mana anyway. Returns how many went.
    pub fn sacrifice(&mut self, kind: &str, n: u32) -> u32 {
        let c = self.there.of_mut(kind);
        let n = n.min(*c);
        *c -= n;
        if kind == "Treasure" {
            self.there.tapped_treasures = self.there.tapped_treasures.saturating_sub(n);
        }
        n
    }

    /// every token that is there is destroyed, exiled or otherwise gone at once; returns them
    pub fn destroy_all(&mut self) -> TokenCounts {
        std::mem::take(&mut self.there)
    }

    /// `from`'s Treasure, Food, Clue and Blood tokens (the Incubator is no part of this) come under this player's control
    pub fn steal(&mut self, from: &mut CountedTokens) -> TokenCounts {
        let mut t = from.destroy_all();
        from.there.incubator = std::mem::take(&mut t.incubator);
        self.there.add(t);
        t
    }

    /// these tokens phase out (702.26)
    pub fn phase_out(&mut self) {
        let t = self.destroy_all();
        self.out.add(t);
    }

    /// the phased-out tokens phase in, tapped as they left
    pub fn phase_in(&mut self) {
        let t = std::mem::take(&mut self.out);
        self.there.add(t);
    }

    /// untap every Treasure that is there
    pub fn untap(&mut self) {
        self.there.tapped_treasures = 0;
    }

    /// of the Treasures that are there, n are tapped and the others untapped (Winter Orb, Static Orb)
    pub fn set_tapped(&mut self, n: u32) {
        self.there.tapped_treasures = n.min(self.there.treasures);
    }

    /// set up a board: exactly n tokens of `kind` are there ('Incubator': one with n counters). For tests and set-ups
    /// only; the game's own changes are the verbs above.
    pub fn put(&mut self, kind: &str, n: u32) {
        if kind == "Incubator" {
            self.there.incubator = n as i32;
            return;
        }
        *self.there.of_mut(kind) = n;
        self.there.tapped_treasures = self.there.tapped_treasures.min(self.there.treasures);
    }
}
