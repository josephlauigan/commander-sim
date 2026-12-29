//! The mana pool (rule 106.4): the mana a player has made and not spent yet, as mana objects. Each object is an
//! amount of one kind of mana (a colour, colourless, or "any colour" for the mana the engine lets you choose as you
//! spend it), with an optional restriction on what it may pay for (106.6) and how long it stays (rule 500.4: the pool
//! empties as each step and phase ends, unless an effect keeps the mana).
//!
//! Objects that differ only in amount are one entry: mana of the same kind, restriction and keep is the same mana. The
//! entries stay sorted by (restriction, kind, keep), so the payment planner sees the floating mana in a fixed order
//! (the order the old `Floating` fields were read in: red, any, blue, colourless, green, black, then restricted mana).
//! An empty pool is an empty `Vec`: copying a game with empty pools allocates nothing.
//!
//! Design: `documents/audit/phase3/mana-design.md`.

use crate::cards::Colors;
use crate::sym::Sym;

/// What colour a mana object is. `Any` is mana of any of the player's colours, chosen as it is spent (the engine's
/// rituals and the ability language's "add one mana of any colour").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    R,
    Any,
    U,
    C,
    G,
    B,
    W,
}

impl Kind {
    /// the colours this mana may pay as (`Any`: every colour)
    pub fn cols(self) -> Colors {
        match self {
            Kind::Any => Colors::ALL,
            Kind::C => Colors::NONE,
            k => Colors::from_letters(k.letter()),
        }
    }

    /// the mana symbol: "W" ... "C", "A" for any colour
    pub fn letter(self) -> &'static str {
        match self {
            Kind::W => "W",
            Kind::U => "U",
            Kind::B => "B",
            Kind::R => "R",
            Kind::G => "G",
            Kind::C => "C",
            Kind::Any => "A",
        }
    }

    /// the kind for a mana symbol ('A' or anything else: any colour)
    pub fn of_letter(c: char) -> Kind {
        match c {
            'W' => Kind::W,
            'U' => Kind::U,
            'B' => Kind::B,
            'R' => Kind::R,
            'G' => Kind::G,
            'C' => Kind::C,
            _ => Kind::Any,
        }
    }

    /// The mana a card prints when it adds `k` mana: `color` is the printed symbols ("BBB", "RRRGGG"; "R" alone is `k`
    /// of {R}, as Brightstone Ritual counts), None or anything else the player's choice of colour as it is spent.
    pub fn printed(color: Option<&str>, k: u32) -> Vec<(Kind, u32)> {
        match color {
            Some(s) if s.chars().count() == 1 => vec![(Kind::of_letter(s.chars().next().unwrap()), k)],
            Some(s) if s.chars().count() as u32 == k => s.chars().map(|c| (Kind::of_letter(c), 1)).collect(),
            _ => vec![(Kind::Any, k)],
        }
    }

    /// The kind that keeps what a source that can make `cols` made beyond what a payment used: one colour floats as
    /// that colour, none as {C}, several as any.
    pub fn of_leftover(cols: Colors) -> Kind {
        match cols.count() {
            0 => Kind::C,
            1 if cols.has('U') => Kind::U,
            1 if cols.has('B') => Kind::B,
            1 if cols.has('R') => Kind::R,
            1 if cols.has('G') => Kind::G,
            1 if cols.has('W') => Kind::W,
            _ => Kind::Any,
        }
    }
}

/// Something the mana does when it is spent (106.6): Cavern of Souls' and Delighted Halfling's coloured mana makes the
/// spell it pays for uncounterable. Read from the source as its unit is spent (`mana::spend_unit`): that mana never
/// floats (one mana, spent at once), so the pool's keys carry no rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Rider {
    #[default]
    None,
    Uncounterable,
}

/// What a mana object may be spent on (rule 106.6). `None`: anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Restr {
    #[default]
    None,
    /// can't be spent to cast nonartifact spells: artifact spells, abilities and other costs (Karn, Legacy Reforged;
    /// Powerstone tokens; The Mightstone and Weakstone)
    NotNonartifact,
    /// only to cast spells (Klauth, Unrivaled Ancient)
    SpellOnly,
    /// only to cast artifact spells (Mishra's Workshop)
    ArtifactSpell,
    /// only to cast instant and sorcery spells (Hydro-Channeler)
    InstantSorcery,
    /// only to cast legendary spells (Plaza of Heroes, Delighted Halfling)
    Legendary,
    /// only to cast Dragon creature spells (Rivaz of the Claw, Haven of the Spirit Dragon)
    DragonCreature,
    /// only to cast a spell of this subtype, a changeling too (Giada: Angels; Voldaren Estate: Vampires; Avengers
    /// Tower: Heroes)
    Subtype(Sym),
    /// only to cast a creature spell of this creature type: a changeling, or any creature under Maskwood Nexus
    /// (Unclaimed Territory, Cavern of Souls, Secluded Courtyard: the type each chose as it entered)
    CreatureType(Sym),
    /// only to cast a creature spell (Herd Heirloom: "spend this mana only to cast a creature spell")
    CreatureSpell,
    /// only to cast a creature spell or activate an ability of a creature (Castle Garenbrig)
    CreatureSpellOrAbility,
    /// only for activating abilities of creature sources (Shang-Chi)
    CreatureAbility,
    /// only to cast Vampire, Cleric and Demon spells (Master of Dark Rites)
    DarkRites,
    /// only to cast a colourless Eldrazi spell (a colourless spell with the Eldrazi type, or a changeling): Eldrazi Temple's
    /// {C}{C}. A person may also spend it on an activated ability of a colourless Eldrazi (`human::mana::ManaPool::eldrazi`)
    ColorlessEldrazi,
    /// only to cast a colourless spell (artifacts included, lands never): Shrine of the Forsaken Gods' {C}{C}
    ColorlessSpell,
}

/// How long a mana object stays in the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Keep {
    /// until the step or phase ends (rule 500.4)
    #[default]
    Step,
    /// until the turn ends ("until end of turn, you don't lose this mana as steps and phases end": Karn, Legacy
    /// Reforged; Birgi; Savage Ventmaw ...)
    Turn,
}

/// Everything about a mana object except its amount: the entries of a pool are keyed by it, and a payment names the
/// entry it takes from (`mana::Source::Pool`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    // field order is the sort order: restriction, kind, keep
    pub restr: Restr,
    pub kind: Kind,
    pub keep: Keep,
}

impl Key {
    /// unrestricted mana of `kind` that empties as the step ends
    pub const fn plain(kind: Kind) -> Key {
        Key { restr: Restr::None, kind, keep: Keep::Step }
    }

    /// Karn, Legacy Reforged's colourless: not for nonartifact spells, kept all turn
    pub const ART: Key = Key { restr: Restr::NotNonartifact, kind: Kind::C, keep: Keep::Turn };
}

/// One entry of a pool: `amt` mana of one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mana {
    pub key: Key,
    pub amt: u32,
}

/// A player's mana pool.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Pool {
    v: Vec<Mana>,
    /// how much of the {R} is Arena of Glory's: a creature spell it pays for gains haste
    haste: u32,
}

impl Pool {
    /// add `n` mana of `key`
    pub fn add_key(&mut self, key: Key, n: u32) {
        if n == 0 {
            return;
        }
        match self.v.binary_search_by(|m| m.key.cmp(&key)) {
            Ok(i) => self.v[i].amt = self.v[i].amt.saturating_add(n),
            Err(i) => self.v.insert(i, Mana { key, amt: n }),
        }
    }

    /// add `n` unrestricted mana of `kind` (it empties as the step ends)
    pub fn add(&mut self, kind: Kind, n: u32) {
        self.add_key(Key::plain(kind), n);
    }

    /// add `n` of Karn, Legacy Reforged's colourless (`Key::ART`)
    pub fn add_art(&mut self, n: u32) {
        self.add_key(Key::ART, n);
    }

    /// Klauth: any-colour mana, only for spells, kept all turn
    pub fn spell(&self) -> u32 {
        self.amount(Key { restr: Restr::SpellOnly, kind: Kind::Any, keep: Keep::Turn })
    }

    /// how much mana of `key` there is
    pub fn amount(&self, key: Key) -> u32 {
        self.v.binary_search_by(|m| m.key.cmp(&key)).map_or(0, |i| self.v[i].amt)
    }

    /// how much unrestricted mana of `kind` there is, however long it stays
    pub fn get(&self, kind: Kind) -> u32 {
        self.v.iter().filter(|m| m.key.restr == Restr::None && m.key.kind == kind).map(|m| m.amt).sum()
    }

    /// the unrestricted mana but white (what the old pool's fields `u b r g c any` held)
    pub fn plain_but_white(&self) -> u32 {
        self.v.iter().filter(|m| m.key.restr == Restr::None && m.key.kind != Kind::W).map(|m| m.amt).sum()
    }

    /// Karn, Legacy Reforged's colourless in the pool
    pub fn art(&self) -> u32 {
        self.amount(Key::ART)
    }

    /// take up to `n` mana of `key` out of the pool (spent, or lost); what is left of it stays
    /// Returns how much of what was taken was Arena of Glory's (`mark_haste`)
    pub fn take(&mut self, key: Key, n: u32) -> u32 {
        self.take_for(key, n, true)
    }

    /// A noncreature payment uses ordinary red before Arena's marked red.
    pub(crate) fn take_for(&mut self, key: Key, n: u32, creature: bool) -> u32 {
        let plain = self.get(Kind::R).saturating_sub(self.haste());
        if let Ok(i) = self.v.binary_search_by(|m| m.key.cmp(&key)) {
            self.v[i].amt = self.v[i].amt.saturating_sub(n);
            if self.v[i].amt == 0 {
                self.v.remove(i);
            }
        }
        let red = if creature { n } else { n.saturating_sub(plain) };
        let hasty = if key.restr == Restr::None && key.kind == Kind::R { self.haste.min(red) } else { 0 };
        self.haste -= hasty;
        hasty
    }

    /// `n` of the {R} here is from exerting Arena of Glory
    pub fn mark_haste(&mut self, n: u32) {
        self.haste += n;
    }

    pub fn haste(&self) -> u32 {
        self.haste.min(self.get(Kind::R))
    }

    /// take up to `n` unrestricted mana of `kind`, the mana that empties soonest first
    pub fn take_kind(&mut self, kind: Kind, mut n: u32) {
        for keep in [Keep::Step, Keep::Turn] {
            let key = Key { restr: Restr::None, kind, keep };
            let k = self.amount(key).min(n);
            self.take(key, k);
            n -= k;
        }
    }

    /// set the unrestricted mana of `kind` to `n` (a test, or a line that gives back what it borrowed)
    pub fn set(&mut self, kind: Kind, n: u32) {
        self.v.retain(|m| !(m.key.restr == Restr::None && m.key.kind == kind));
        self.add(kind, n);
    }

    /// set Karn's colourless to `n`
    pub fn set_art(&mut self, n: u32) {
        self.take(Key::ART, u32::MAX);
        self.add_art(n);
    }

    /// add `n` unrestricted mana of `kind` that stays until the turn ends ("until end of turn, you don't lose this
    /// mana as steps and phases end": Birgi, Savage Ventmaw, Photon, Rousing Refrain)
    pub fn add_kept(&mut self, kind: Kind, n: u32) {
        self.add_key(Key { restr: Restr::None, kind, keep: Keep::Turn }, n);
    }

    /// Add restricted mana that stays until the turn ends.
    pub fn add_kept_restr(&mut self, kind: Kind, restr: Restr, n: u32) {
        self.add_key(Key { restr, kind, keep: Keep::Turn }, n);
    }

    /// a step or phase ends (rule 500.4): the mana not kept all turn empties
    pub fn end_step(&mut self) {
        self.v.retain(|m| m.key.keep == Keep::Turn);
        self.haste = 0;
    }

    /// the pool empties (a new turn; Teferi's Protection)
    pub fn clear(&mut self) {
        self.v.clear();
        self.haste = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.v.is_empty()
    }

    /// all the mana in the pool
    pub fn total(&self) -> u32 {
        self.v.iter().map(|m| m.amt).sum()
    }

    /// the entries, in their fixed order
    pub fn iter(&self) -> impl Iterator<Item = &Mana> {
        self.v.iter()
    }
}
