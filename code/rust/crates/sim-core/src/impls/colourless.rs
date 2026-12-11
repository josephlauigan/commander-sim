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

use crate::cards::{CardDb, CardDef};
use crate::engine::mana::{Source, Unit};
use crate::engine::pool::{Kind, Restr};
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PlayerId};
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

/// The restricted second ability of a land: its restriction, and how many lands its controller needs for it (0: none).
/// Eldrazi Temple and Shrine of the Forsaken Gods only.
pub fn restricted_cc(name: &str) -> Option<(Restr, usize)> {
    match name {
        TEMPLE => Some((Restr::ColorlessEldrazi, 0)),
        SHRINE => Some((Restr::ColorlessSpell, SHRINE_LANDS)),
        _ => None,
    }
}

/// Is the mana of unit `w` really {C}, when tapped or sacrificed? A unit whose colour set is empty is colourless mana
/// except where the engine used the player's colour identity for "any colour" (empty in a colourless-identity deck):
/// - a land or the restricted land ability: yes (a land that makes any colour but is no colourless source (Mana Confluence)
///   keeps today's reading, proposed limit E3-L1);
/// - a permanent with a card: its rock tag colour (`rock = n:X`) or dork tag is exactly "C" (Sol Ring, Ur-Golem's Eye,
///   Basalt Monolith, Mana Vault); a token made with a mana ability of its own, its `Manatok` colours name 'C';
/// - an Eldrazi Scion or Spawn token: yes ({C});
/// - floating mana: `Kind::C` only (a ritual's "any colour" is `Kind::Any`);
/// - a Treasure, a hand card, Priest of Yawgmoth, a land sacrificed (Rain of Filth), Quirion Ranger, Wirewood Symbiote:
///   never.
pub fn makes_colourless(g: &Game, w: &Unit) -> bool {
    match w.src {
        Source::Land(_) | Source::RestrLand(_) => w.cols.is_empty(),
        Source::Perm(m) => match g.perm(m).cd {
            Some(c) => {
                let t = &g.db.get(c).tags;
                match (t.str(Tag::Rock), t.str(Tag::Dork)) {
                    (Some(rock), _) => rock.split_once(':').map_or("C", |(_, col)| col) == "C",
                    (None, Some(dork)) => dork == "C",
                    _ => false,
                }
            }
            None => matches!(g.perm(m).data.get(DataKey::Manatok), Some(Val::Str(s)) if s.contains('C')),
        },
        Source::Scion(_) => true,
        Source::Pool(k) => k.kind == Kind::C,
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
