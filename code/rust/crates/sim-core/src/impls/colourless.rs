//! Colourless mana (E3a): the {C} pip, mana that is really coloured in a colourless-identity deck, Eldrazi Temple and
//! Shrine of the Forsaken Gods (a second, restricted {C}{C} ability) and Forsaken Monument. The AI numbers here are rules
//! text, not tuning; the only PROVISIONAL choices (the planner's use of the restricted ability) are in `engine::mana`.
//!
//! - **{C} pips.** cardgen keeps a `{C}` in a card's cost as a `'C'` pip (Kozilek's Command is `{X}{C}{C}`: generic 0, pips
//!   `CC`, mana value 2). Only mana that really is {C} pays one (`makes_colourless`): a Wastes, Sol Ring, Ur-Golem's Eye,
//!   Eldrazi Temple's mana; never "one mana of any colour" (Mox Diamond, Lotus Petal, a Treasure, floating `Kind::Any`),
//!   even in a deck whose colour identity is empty (CR 106.1, 903.4f: that identity limits the colours a card may use, and
//!   the sim kept it as the colour set of the card's "any colour" mana).
//! - **Eldrazi Temple** ({T}: Add {C}. {T}: Add {C}{C}: only for colourless Eldrazi spells and abilities of colourless
//!   Eldrazi) and **Shrine of the Forsaken Gods** (the same for colourless spells, with seven or more lands): the
//!   restricted ability is `Source::RestrLand` in the planner (`engine::mana::units`) and a bucket of the person's pool
//!   (`human::mana::ManaPool::eldrazi` and `cless`).
//! - **Forsaken Monument.** "Colorless creatures you control get +2/+2" (compiled, `dsl::matches` reads `subtype =
//!   "colorless"` as a colourless creature); "Whenever you tap a permanent for {C}, add an additional {C}" (`adjust_mana`
//!   reads `monument_count`: a triggered mana ability, once per tap, never multiplied by Nyxbloom); "Whenever you cast a
//!   colorless spell, you gain 2 life" (`monument_cast`, a registry `cast` hook).

use crate::cards::{CardDb, CardDef, Types};
use crate::engine::mana::{Source, Unit, exigent_grant};
use crate::engine::pool::{Kind, Restr};
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

pub const TEMPLE: &str = "Eldrazi Temple";
pub const SHRINE: &str = "Shrine of the Forsaken Gods";
pub const MONUMENT: &str = "Forsaken Monument";
/// "you gain 2 life" (Oracle text, not tuning)
pub const MONUMENT_LIFE: i32 = 2;
/// the Shrine's {C}{C} needs "seven or more lands" (Oracle text)
pub const SHRINE_LANDS: usize = 7;

/// A colourless spell (CR 105.2): a nonland card with no colour, and no Phyrexian symbol (a Phyrexian mana symbol is a
/// coloured one). Artifacts count: the Shrine pays for Sol Ring. A card with devoid has no colour (`CardDef::colors` is
/// empty for it).
pub fn colourless_spell(d: &CardDef) -> bool {
    !d.land && d.colors.is_empty() && d.phyrexian.is_empty()
}

/// A colourless Eldrazi spell: a colourless spell with the Eldrazi subtype, or a changeling (every creature type).
pub fn colourless_eldrazi(d: &CardDef) -> bool {
    colourless_spell(d) && (d.has_subtype("eldrazi") || d.has_kw("changeling"))
}

/// a colourless Eldrazi permanent: its abilities may be paid with Eldrazi Temple's {C}{C}
pub(crate) fn eldrazi_permanent(g: &Game, m: PermId) -> bool {
    crate::engine::chars::colors(g, m).is_empty() && crate::engine::values::has_type(g, m, "eldrazi")
}

/// The restricted second ability of a land: its restriction, and how many lands its controller needs for it (0: none).
/// Eldrazi Temple and Shrine of the Forsaken Gods only.
pub fn restricted_cc(name: &str) -> Option<(Restr, usize)> {
    match name {
        TEMPLE => Some((Restr::ColorlessEldrazi, 0)),
        SHRINE => Some((Restr::ColorlessSpell, SHRINE_LANDS)),
        _ => None,
    }
}

/// The lands tagged `c=A` ("any colour of the identity") that also have a {C} ability of their own (Cavern of Souls,
/// Spire of Industry, Gemstone Caverns, the Haven and Maelstrom of the Spirit Dragon, a fetch that makes {C}...): from
/// Scryfall's `produced_mana`, which lists {C} for each, plus Reflecting Pool ("any type" includes colourless, which
/// Scryfall omits; the one named exception in `tests/cards_colourless_mana.rs`, `any_colour_and_c_lands_match_scryfall`).
/// Every other `c=A` land (Mana Confluence, City of Brass, Exotic Orchard, Command Tower) makes mana of any colour
/// only, never {C}.
pub const ANY_COLOUR_AND_C_LANDS: [&str; 24] = [
    "Abstergo Entertainment",
    "Aether Hub",
    "Avengers Tower",
    "Blighted Woodland",
    "Cavern of Souls",
    "Gemstone Caverns",
    "Grand Coliseum",
    "Haven of the Spirit Dragon",
    "Krosan Verge",
    "Maelstrom of the Spirit Dragon",
    "Mirrex",
    "Myriad Landscape",
    "Nykthos, Shrine to Nyx",
    "Reflecting Pool",
    "Secluded Courtyard",
    "Shattered Landscape",
    "Spire of Industry",
    "Starting Town",
    "Talon Gates of Madara",
    "Tarnished Citadel",
    "Terminal Moraine",
    "The Mycosynth Gardens",
    "Three Tree City",
    "Voldaren Estate",
];

/// Does the land card `cd` make {C}? Every land does but one tagged `c=A` that makes mana of any colour only.
fn land_has_c_ability(g: &Game, cd: CardId) -> bool {
    let d = g.db.get(cd);
    !matches!(d.tags.str(Tag::C), Some("A" | "I")) || ANY_COLOUR_AND_C_LANDS.contains(&&*d.name)
}

/// The rock or dork that makes the mana of permanent `m`'s ability: Marvin's is the creature it copies.
fn mana_card_of(g: &Game, m: PermId) -> Option<CardId> {
    crate::engine::mana::mana_card(g, m)
}

/// Is the mana of unit `w` really {C}, when tapped or sacrificed? A unit whose colour set is empty is colourless mana
/// except where the engine used the player's colour identity for "any colour" (empty in a colourless-identity deck):
/// - a permanent of a player with a coloured identity: an empty colour set is {C} (as before E3a), whatever its card;
/// - a land or the restricted land ability: yes when the land has a {C} ability of its own (`land_has_c_ability`: a Wastes,
///   a Temple, Cavern of Souls) or Emrakul's grant gave it {C}{C}; no for a land that makes any colour only (Mana
///   Confluence, City of Brass, Exotic Orchard);
/// - a permanent with a card: its rock tag colour (`rock = n:X`) or dork tag is exactly "C" (Sol Ring, Ur-Golem's Eye,
///   Basalt Monolith, Mana Vault); Marvin reads the creature it copies; a token made with a mana ability of its own, its
///   `Manatok` colours name 'C'; a card with neither tag by name (`tagless_perm_colourless`: Voltaic Key, Jeweled Amulet);
/// - an Eldrazi Scion or Spawn token: yes ({C});
/// - floating mana: `Kind::C` only (a ritual's "any colour" is `Kind::Any`);
/// - a Treasure, a hand card, Priest of Yawgmoth, a land sacrificed (Rain of Filth), Quirion Ranger, Wirewood Symbiote:
///   never.
pub fn makes_colourless(g: &Game, w: &Unit) -> bool {
    if w.shape == crate::engine::mana::Shape::Convoke {
        return false; // a creature tapped for convoke is no mana: it pays {1} or a pip of its colour, never {C}
    }
    if matches!(w.src, Source::Perm(m) if mana_card_of(g,m).is_some_and(|c| g.db.get(c).tag(Tag::Pain))) {
        return true; // Talismans also have an unrestricted {T}: Add {C} ability.
    }
    // a permanent whose owner has a coloured identity: an empty colour set is {C}, exactly as before E3a (Exotic Orchard
    // against opponents that share none of its colours, Fellwar Stone, Lotus Field under Damping Sphere)
    let coloured_owner = |x: PermId| !g.player(g.perm(x).owner).ident.is_empty();
    match w.src {
        Source::Land(l) | Source::RestrLand(l) => {
            w.cols.is_empty() && (coloured_owner(l) || exigent_grant(g, l) || land_has_c_ability(g, g.perm(l).card()))
        }
        Source::Perm(m) if coloured_owner(m) => w.cols.is_empty(),
        Source::Perm(m) => match mana_card_of(g, m) {
            Some(c) => {
                let t = &g.db.get(c).tags;
                match (t.str(Tag::Rock), t.str(Tag::Dork)) {
                    (Some(rock), _) => rock.split_once(':').map_or("C", |(_, col)| col) == "C",
                    (None, Some(dork)) => dork == "C",
                    _ => tagless_perm_colourless(g, m, &g.db.get(c).name),
                }
            }
            None => matches!(g.perm(m).data.get(DataKey::Manatok), Some(Val::Str(s)) if s.contains('C')),
        },
        Source::Scion(_) => true,
        Source::Pool(k) => k.kind == Kind::C,
        _ => false,
    }
}

/// A permanent with a mana unit but no `rock` or `dork` tag, with an empty colour set. Voltaic Key ({1},{T}: untap an
/// artifact) makes the net mana of the best rock it untaps: {C} when every best rock makes {C} (Sol Ring, Mana Vault).
/// Jeweled Amulet's unit has an empty colour set only when its noted type is {C}. Any other card: not colourless.
fn tagless_perm_colourless(g: &Game, m: PermId, name: &str) -> bool {
    match name {
        "Jeweled Amulet" => true,
        "Voltaic Key" => {
            let rocks: Vec<(u32, bool)> = g
                .player(g.perm(m).owner)
                .perms
                .iter()
                .filter(|&&x| x != m)
                .filter_map(|&x| {
                    let d = g.db.get(g.perm(x).cd?);
                    if !crate::engine::values::ptypes(g, x).has(Types::ARTIFACT) {
                        return None;
                    }
                    let rock = d.tags.str(Tag::Rock)?;
                    let (n, col) = rock.split_once(':').unwrap_or((rock, "C"));
                    Some((n.parse().ok()?, col == "C"))
                })
                .collect();
            let best = rocks.iter().map(|r| r.0).max().unwrap_or(0);
            best > 0 && rocks.iter().filter(|r| r.0 == best).all(|r| r.1)
        }
        _ => false,
    }
}

/// How many Forsaken Monuments p controls that are working (on the battlefield, phased in, with their abilities): each adds
/// one {C} to every tap of a permanent for {C}. Found by card id among the hooked permanents, as `nyxbloom_factor` finds
/// its cards.
pub fn monument_count(g: &Game, p: PlayerId) -> u32 {
    let Some(mon) = g.db.id(MONUMENT) else { return 0 };
    g.hooks
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            x.cd == Some(mon) && x.owner == p && x.on_bf && !x.phased && !x.neutered
        })
        .count() as u32
}

// ================================================================== Forsaken Monument
/// "Whenever you cast a colorless spell, you gain 2 life." Fires through the cast event, so a stack window and a person's
/// ordering come with it; a copy of a spell is not cast and never reaches it.
fn monument_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster != g.perm(src).owner || !colourless_spell(g.db.get(c)) {
        return Ok(());
    }
    crate::engine::life::gain(g, caster, MONUMENT_LIFE)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, MONUMENT)?.cast = Some(monument_cast);
    Ok(())
}
