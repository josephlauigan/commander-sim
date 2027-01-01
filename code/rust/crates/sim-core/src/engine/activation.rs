//! The mana abilities whose cost includes mana, by card (from the Oracle texts; `tests/fix_mana8.rs` reads them and
//! fails when a card with such an ability has no entry). The table is read once as the cards load (`CardDef::activation`)
//! and `engine::mana` turns each entry into the `Act` of the source's unit.

use crate::engine::pool::Restr;

/// What the activated ability makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Makes {
    /// one of each colour of the pair (the Signets and the lands printed like them)
    Pair(&'static str),
    /// two mana in any mix of the two colours (the hybrid filter lands)
    Either(&'static str),
    /// one mana of any colour
    Any,
    /// this mana of one colour
    Fixed(char, u32),
    /// {B} for each Swamp (Cabal Coffers), or each basic Swamp (Cabal Stronghold)
    Swamps { basic: bool },
    /// mana of one colour equal to the devotion to it (Nykthos)
    Devotion,
    /// mana of one colour equal to the creatures of the chosen type (Three Tree City)
    ChosenType,
    /// mana in any mix of colours equal to the greatest power among your creatures (Selvala)
    GreatestPower,
    /// mana in any mix of the two colours equal to the source's own power (Vivi)
    OwnPower(&'static str),
    /// this many mana of any one colour (Loot)
    OneColour(u32),
    /// {U} for each artifact, once the land has that many charge counters (Uthros)
    Artifacts { charge: i64 },
    /// what the own unit of the permanent it untaps makes, that permanent tapped again (Wirewood Lodge, Voltaic Key:
    /// `engine::mana::untap_units`)
    Untapped,
}

/// The source's plain "{T}: Add", beside the costed ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plain {
    /// it has none
    None,
    /// "{T}: Add {C}"
    Colorless,
    /// what its tags give ({R} for Arena of Glory, {U} for Uthros and Hydro-Channeler)
    Tagged(&'static str),
}

/// One card's mana ability whose cost includes mana.
#[derive(Debug, PartialEq, Eq)]
pub struct Spec {
    pub name: &'static str,
    /// the generic part of the cost
    pub generic: u8,
    /// its coloured pips ("GG")
    pub pips: &'static str,
    /// one hybrid symbol, as its two colours ("WB"), or empty
    pub hybrid: &'static str,
    pub makes: Makes,
    pub plain: Plain,
    /// the cost taps the source ({T}); else it may be paid while the source is tapped or summoning sick
    pub tap: bool,
    /// at most once each turn
    pub once: bool,
    /// only during its controller's turn
    pub own_turn: bool,
    /// how many times it can be activated in one payment (without {T}: Initiates of the Ebon Hand)
    pub times: u8,
    /// the activation of a turn that has the source sacrificed at the next end step (0: none does). Only a person
    /// takes it
    pub dies_at: u8,
    /// what the mana it makes may be spent on
    pub restr: Restr,
    /// gives something up besides mana: sacrificed, exerted, or a card discarded
    pub gives: Gives,
}

/// What activating gives up besides its cost in mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gives {
    Nothing,
    /// the source is sacrificed (Chromatic Star)
    Itself,
    /// the source is exerted: it won't untap at its controller's next untap step (Arena of Glory)
    Untap,
    /// a card is discarded (Bog Witch)
    Card,
    /// an exhaust ability: once for each permanent, ever (Loot)
    Exhaust,
}

const fn spec(name: &'static str, generic: u8, makes: Makes, plain: Plain) -> Spec {
    Spec {
        name,
        generic,
        pips: "",
        hybrid: "",
        makes,
        plain,
        tap: true,
        once: false,
        own_turn: false,
        times: 1,
        dies_at: 0,
        restr: Restr::None,
        gives: Gives::Nothing,
    }
}

const fn pair(name: &'static str, colours: &'static str) -> Spec {
    spec(name, 1, Makes::Pair(colours), Plain::None)
}

const fn either(name: &'static str, colours: &'static str) -> Spec {
    Spec { hybrid: colours, ..spec(name, 0, Makes::Either(colours), Plain::Colorless) }
}

/// "{T}: Add {C}. {1}, {T}: Add one mana of any color."
const fn any(name: &'static str) -> Spec {
    spec(name, 1, Makes::Any, Plain::Colorless)
}

pub static SPECS: [Spec; 48] = [
    pair("Azorius Signet", "WU"),
    pair("Dimir Signet", "UB"),
    pair("Rakdos Signet", "BR"),
    pair("Gruul Signet", "RG"),
    pair("Selesnya Signet", "WG"),
    pair("Orzhov Signet", "WB"),
    pair("Izzet Signet", "UR"),
    pair("Golgari Signet", "BG"),
    pair("Boros Signet", "WR"),
    pair("Simic Signet", "UG"),
    pair("Skycloud Expanse", "WU"),
    pair("Shadowblood Ridge", "BR"),
    pair("Sungrass Prairie", "WG"),
    pair("Ferrous Lake", "UR"),
    pair("Darkwater Catacombs", "UB"),
    either("Mystic Gate", "WU"),
    either("Fetid Heath", "WB"),
    either("Cascade Bluffs", "UR"),
    either("Graven Cairns", "BR"),
    either("Twilight Mire", "BG"),
    either("Rugged Prairie", "WR"),
    either("Flooded Grove", "UG"),
    any("Abstergo Entertainment"),
    any("Talon Gates of Madara"),
    any("The Mycosynth Gardens"),
    any("Conduit Pylons"),
    any("Crystal Grotto"),
    any("Hidden Grotto"),
    any("Surveillance Room"),
    any("Prismatic Lens"),
    spec("Mana Cylix", 1, Makes::Any, Plain::None),
    spec("Giant's Boulder", 1, Makes::Any, Plain::None),
    Spec { gives: Gives::Itself, ..spec("Chromatic Star", 1, Makes::Any, Plain::None) },
    Spec { restr: Restr::InstantSorcery, ..spec("Hydro-Channeler", 1, Makes::Any, Plain::Tagged("U")) },
    Spec { tap: false, once: true, ..spec("Foraging Wickermaw", 1, Makes::Any, Plain::None) },
    Spec { tap: false, once: true, ..spec("Salvaged Manaworker", 1, Makes::Any, Plain::None) },
    // (a fourth activation in a turn has it sacrificed: a person is offered it, the AI stops at three)
    Spec {
        tap: false,
        times: 4,
        dies_at: 4,
        ..spec("Initiates of the Ebon Hand", 1, Makes::Fixed('B', 1), Plain::None)
    },
    Spec { pips: "B", gives: Gives::Card, ..spec("Bog Witch", 0, Makes::Fixed('B', 3), Plain::None) },
    Spec { pips: "R", gives: Gives::Untap, ..spec("Arena of Glory", 0, Makes::Fixed('R', 2), Plain::Tagged("R")) },
    Spec {
        pips: "GG",
        restr: Restr::CreatureSpellOrAbility,
        ..spec("Castle Garenbrig", 2, Makes::Fixed('G', 6), Plain::Tagged("G"))
    },
    spec("Cabal Coffers", 2, Makes::Swamps { basic: false }, Plain::None),
    spec("Cabal Stronghold", 3, Makes::Swamps { basic: true }, Plain::Colorless),
    spec("Nykthos, Shrine to Nyx", 2, Makes::Devotion, Plain::Colorless),
    spec("Three Tree City", 2, Makes::ChosenType, Plain::Colorless),
    Spec { pips: "G", ..spec("Selvala, Heart of the Wilds", 0, Makes::GreatestPower, Plain::None) },
    Spec { pips: "U", ..spec("Uthros, Titanic Godcore", 0, Makes::Artifacts { charge: 12 }, Plain::Tagged("U")) },
    // (Loot's draw and damage exhaust abilities are the card's own; only this one adds mana)
    Spec { pips: "G", gives: Gives::Exhaust, ..spec("Loot, the Pathfinder", 0, Makes::OneColour(3), Plain::None) },
    // ({0}: no {T}, so Vivi may use it summoning sick or tapped)
    Spec { tap: false, once: true, own_turn: true, ..spec("Vivi Ornitier", 0, Makes::OwnPower("UR"), Plain::None) },
];

/// "{G}, {T}: Untap target Elf": the Elf taps again, so the Lodge stands for that second tap
pub static LODGE: Spec = Spec { pips: "G", ..spec("Wirewood Lodge", 0, Makes::Untapped, Plain::Colorless) };
/// "{1}, {T}: Untap target artifact": as the Lodge
pub static KEY: Spec = spec("Voltaic Key", 1, Makes::Untapped, Plain::None);

/// (equal entries share a name, and each name is one string of the table: where it is tells them apart)
impl std::hash::Hash for Spec {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.as_ptr().hash(state);
    }
}

pub fn activation(name: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.name == name).or_else(|| (name == LODGE.name).then_some(&LODGE))
}
