//! Mana: what a player can tap, the payment planner, paying, and what a card costs (engine.py's "mana" section).
//!
//! A player's mana is a list of `Unit`s (Python's `[source, colours, amount]` lists): each untapped land and mana
//! permanent, each Treasure, each floating mana. `plan_pay` assigns units to a cost, coloured pips first (the
//! scarcest colour first), then generic mana (Treasures last, painful sources late, without wasting a big source on
//! a small cost, keeping the scarcest colours for later), as Python's does.

use crate::cardcode;
use crate::cards::Colors;
use crate::engine::cost::{Cost, Paid};
use crate::engine::hooks;
use crate::engine::life::lose_life;
use crate::engine::pool::{Keep, Key, Kind, Restr, Rider};
use crate::engine::values::has;
use crate::flow::Res;
use crate::hooks::{Call, Event};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

/// Where a unit of mana comes from (Python's first element of a unit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Land(PermId),
    /// the restricted second mana ability of Eldrazi Temple / Shrine of the Forsaken Gods ({T}: Add {C}{C}, only for what
    /// `colourless::restricted_cc` names): the same land as `Land` (one tap, not both), shown to the planner as its own
    /// unit so the restriction is read from it (`source_restr`)
    RestrLand(PermId),
    Perm(PermId),
    /// a Treasure token ('T')
    Treasure,
    /// mana in the pool (`engine::pool`): the entry it is taken from
    Pool(Key),
    /// an Eldrazi Scion or Spawn: sacrifice for {C} ('SC')
    Scion(PermId),
    /// a card in hand that makes mana when exiled (Elvish Spirit Guide: 'H')
    HandCard(CardId),
    /// Quirion Ranger (the first) returns a Forest to hand to untap mana creature `dork` (the second): 'QR'
    Quirion(PermId, PermId),
    /// Wirewood Symbiote (the first) returns an Elf (the third) to hand to untap mana creature `dork` (the second): 'WS'
    Symbiote(PermId, PermId, PermId),
    /// --- card-models-2: Rain of Filth's "Sacrifice this land: Add {B}" (a land of p's, tapped or not), used last
    SacLand(PermId),
    /// Priest of Yawgmoth (the first), sacrificing an artifact (the second): "{T}, Sacrifice an artifact: Add an amount of
    /// {B} equal to the sacrificed artifact's mana value" (`impls::mikaeus_cards`)
    Priest(PermId, crate::impls::mikaeus_cards::Sac),
}

impl Source {
    /// unrestricted floating mana of `kind` that empties as the step ends (a ritual's, a source's leftover)
    pub const fn float(kind: Kind) -> Source {
        Source::Pool(Key::plain(kind))
    }
}

/// How the `amt` mana of one unit divide among the colours in `cols` (one permanent that makes several mana).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    /// each mana is any one of `cols`, chosen separately (a dork, a Treasure, one mana of a land)
    #[default]
    Free,
    /// all `amt` mana are ONE colour of `cols`, chosen as the source is tapped: "three mana of any one color" (Gilded
    /// Lotus, Lotus Field, Black Lotus, Sanctum Weaver; the card tag `oneclr`)
    One,
    /// `amt / cols.count()` whole sets of one mana of EACH colour in `cols` (Karoos {B}{G}, Signets, Faeburrow Elder,
    /// Bloom Tender); the few mana beyond whole sets (Kinnan's extra) are `Free`
    Each,
    /// a land with two alternative mana abilities, only one of which is used per tap: its own (`amt` mana of the
    /// colours in the payload, none = {C}: Ancient Tomb's {C}{C}, Cabal Coffers' {B} per Swamp) or, under Leyline of
    /// the Guildpact (a basic land type: "{T}: add one mana of any color"), ONE mana of any colour. `cols` is
    /// WUBRG then, `amt` the own ability's. Which ability a payment used is read from its amount and pips
    /// (`alt_uses_own`): the own one makes Ancient Tomb's damage.
    Alt(Colors),
    /// a land that makes two coloured mana (`each`: one of each of its two colours, a Karoo; else two of any of `cols`)
    /// and has Emrakul, the Exigent Doom's grant: per tap that, or the granted {C}{C}. A payment that took only {C}
    /// pips, or its mana as generic, used the grant (`granted_use`); coloured pips used its own ability.
    OrC { each: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    pub src: Source,
    /// the colours it can make; empty for colourless
    pub cols: Colors,
    pub amt: u32,
    /// how the mana split among `cols` (`Free` unless it is several mana from one source)
    pub shape: Shape,
    /// a creature tapped for convoke: it pays part of the cost, and is no mana (CR 702.51a)
    pub convoke: bool,
}

impl Unit {
    /// `amt` mana, each any one of `cols`
    pub const fn free(src: Source, cols: Colors, amt: u32) -> Unit {
        Unit { src, cols, amt, shape: Shape::Free, convoke: false }
    }

    /// whole sets of one mana of each colour an `Each` unit makes
    fn sets(&self) -> u32 {
        match self.shape {
            Shape::Each | Shape::OrC { each: true } => self.amt / self.cols.count().max(1),
            _ => 0,
        }
    }
}

/// The shape of the several mana a permanent makes. `printed` is the amount its ability prints (before Nyxbloom,
/// Kinnan or a count), `letters` its colour tag: an explicit set that prints as many mana as it has colours is one of
/// each ({B}{G}); "any one color" (`oneclr`) is all one colour; anything else is free.
fn shape_of(t: &crate::cards::Tags, letters: &str, cols: Colors, printed: u32, amt: u32, rock_or_land: bool) -> Shape {
    if amt < 2 || cols.count() < 2 {
        Shape::Free
    } else if t.has(Tag::Oneclr) {
        Shape::One
    } else if rock_or_land && letters != "A" && printed >= 2 && cols.count() == printed {
        Shape::Each
    } else {
        Shape::Free
    }
}

pub const BASIC_NAMES: [&str; 11] = [
    "Plains",
    "Island",
    "Swamp",
    "Mountain",
    "Forest",
    "Wastes",
    "Snow-Covered Plains",
    "Snow-Covered Island",
    "Snow-Covered Swamp",
    "Snow-Covered Mountain",
    "Snow-Covered Forest",
];

/// colours from a tag value: 'A' is the player's whole identity, 'C' colourless
fn tag_colors(v: &str, ident: Colors) -> Colors {
    match v {
        "A" => ident,
        "C" => Colors::NONE,
        c => Colors::from_letters(c),
    }
}

/// Blood Moon / Magus of the Moon make nonbasic land `l` a plain Mountain: it loses its other land types and every
/// ability (Ancient Tomb's damage, Urza's Saga's chapters, manlands, utility abilities, enters-tapped rules) and
/// taps for {R} only. Cheap: a basic or a game with no hooked card answers at once.
pub fn moon_land(g: &Game, l: PermId) -> bool {
    moon_card(g, g.perm(l).card())
}

/// the same for a land card that is about to enter
pub fn moon_card(g: &Game, cd: CardId) -> bool {
    !g.hooks.is_empty() && !BASIC_NAMES.contains(&&*g.db.get(cd).name) && cardcode::blood_moon(g)
}

/// what land L taps for, the board-wide checks (Blood Moon, Dryad of the Ilysian Grove) already made
fn land_cols(g: &Game, p: PlayerId, l: PermId, anyc: bool, moon: bool, dryad: bool) -> Colors {
    let d = g.db.get(g.perm(l).card());
    let ident = g.player(p).ident;
    if moon && !BASIC_NAMES.contains(&&*d.name) {
        return Colors::from_letters("R");
    }
    if anyc || dryad {
        return ident;
    }
    if let Some(c) = cardcode::land_colors(g, p, l) {
        return c; // Plaza of Heroes, Unclaimed Territory, Vivid lands ...
    }
    tag_colors(d.tags.str(Tag::C).unwrap_or("C"), ident)
}

/// Urborg, Tomb of Yawgmoth / Yavimaya, Cradle of Growth: every land is also a Swamp / Forest, so it has that basic
/// type's mana ability too ({T}: add {B} / {G}). None under Blood Moon (`lands_are` checks it). Read once per call
/// by the callers, not per land. Only a land that makes one mana gets it: a unit is one colour set and one amount, so
/// adding {B} to Ancient Tomb's {C}{C} or Cabal Coffers' count would let it make that much {B}; those keep their
/// bigger ability.
fn granted_cols(g: &Game) -> Colors {
    let mut c = Colors::NONE;
    for (ch, s) in [('B', "B"), ('G', "G")] {
        if crate::engine::chars::lands_are(g, ch) {
            c = c.union(Colors::from_letters(s));
        }
    }
    c
}

/// `granted_cols` plus what p's own Leyline of the Guildpact gives its lands: every basic land type, so one mana of any
/// colour. Not to a land that is a plain Mountain under Blood Moon (`plain`: the engine has no timestamps, so the moon
/// wins; `granted_cols` is empty then, as `lands_are` skips such lands).
fn granted_cols_for(g: &Game, p: PlayerId, granted: Colors, plain: bool) -> Colors {
    if !plain && !g.hooks.is_empty() && crate::engine::chars::leyline(g, p) {
        granted.union(Colors::from_letters("WUBRG"))
    } else {
        granted
    }
}

/// the colours p's land L taps for now (Fellwar Stone reads opponents' lands)
pub fn land_colors_now(g: &Game, p: PlayerId, l: PermId) -> Colors {
    let moon = !g.hooks.is_empty() && cardcode::blood_moon(g);
    let dryad = !g.hooks.is_empty() && cardcode::dryad_colors(g, p);
    let cols = land_cols(g, p, l, false, moon, dryad);
    if g.db.get(g.perm(l).card()).tags.int(Tag::Amt).unwrap_or(1) == 1 {
        cols.union(granted_cols_for(g, p, granted_cols(g), moon_land(g, l)))
    } else if cols.count() <= 1 {
        cols.union(granted_cols_for(g, p, Colors::NONE, moon_land(g, l))) // Leyline: the alternative ability (`Shape::Alt`)
    } else {
        cols
    }
}

/// every mana unit p can use now (Python's `mana_units`)
pub fn mana_units(g: &Game, p: PlayerId, convoke: bool) -> Vec<Unit> {
    units(g, p, convoke, false, paying(g))
}

/// Manual sources include Rivaz outside spell payment; the person's pool keeps its restriction.
pub fn human_sources(g: &Game, p: PlayerId) -> Vec<Unit> {
    units(g, p, false, true, paying(g))
}

/// p's lands have a free "{T}: add one mana of any colour" of their own: Chromatic Lantern, The World Tree
pub fn lands_any_colour(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    has(g, p, Tag::Lantern)
        || (pl.lands.iter().any(|&l| g.db.get(g.perm(l).card()).tag(Tag::Worldtree)) && pl.lands.len() >= 6)
}

/// land l has Emrakul, the Exigent Doom's grant: "{T}: Add {C}{C}" (`DataKey::ExigentGrant`)
pub fn exigent_grant(g: &Game, l: PermId) -> bool {
    g.perm(l).data.get(DataKey::ExigentGrant).is_some()
}

/// land l's units once Emrakul's grant is counted: `own` is the unit its own ability makes for this payment (None: it makes
/// none the payment can use, a restricted land like Mishra's Workshop for a nonartifact spell, or an Ancient Tomb at 2 life
/// or less). The granted ability is an alternative, one per tap: {C}{C}, unrestricted and painless. A land whose own ability
/// makes more than two mana (Urza's Tower with Tron) keeps it; one that makes two coloured mana (a Karoo) is `Shape::OrC`
/// (a person is given the granted {C}{C} as a source of its own, listed first, and the land's own ability as another: tapping
/// either taps the land); a land that makes one coloured mana gets `Shape::Alt` (one mana of its colour, or {C}{C}); the
/// rest tap for {C}{C}. Damping Sphere turns the granted {C}{C} into one {C}.
fn with_exigent_grant(g: &Game, p: PlayerId, l: PermId, own: Option<Unit>, hooked: bool, manual: bool) -> Vec<Unit> {
    if !exigent_grant(g, l) {
        return own.into_iter().collect();
    }
    // an own ability that makes no mana now (Mana Confluence or Mount Doom at 1 life) offers nothing, its colours included
    let own = own.filter(|w| w.amt > 0);
    if let Some(w) = own
        && (w.amt > 2 || (w.amt == 2 && !w.cols.is_empty()))
    {
        if w.amt == 2 && matches!(w.shape, Shape::Each | Shape::Free) {
            if manual {
                let cc = Unit { src: Source::Land(l), cols: Colors::NONE, amt: 2, shape: Shape::Free, convoke: false };
                return vec![cc, w];
            }
            return vec![Unit { shape: Shape::OrC { each: w.shape == Shape::Each }, ..w }];
        }
        return vec![w];
    }
    let mut cc = Unit { src: Source::Land(l), cols: Colors::NONE, amt: 2, shape: Shape::Free, convoke: false };
    if let Some(w) = own
        && !w.cols.is_empty()
    {
        cc = Unit { cols: w.cols, shape: Shape::Alt(Colors::NONE), ..cc };
    }
    if hooked && hooks::land_colorless(g, p, l, 2) {
        // Damping Sphere changes only a tap for two or more mana: the land's own {T}: Add {G} is untouched
        if let Some(w) = own
            && !w.cols.is_empty()
        {
            return vec![w];
        }
        cc = Unit { cols: Colors::NONE, amt: 1, shape: Shape::Free, ..cc };
    }
    vec![cc]
}

fn units(g: &Game, p: PlayerId, convoke: bool, manual: bool, pay_for: Option<CardId>) -> Vec<Unit> {
    let pl = g.player(p);
    let ident = pl.ident;
    let mut u = vec![];
    let anyc = lands_any_colour(g, p);
    let hooked = !g.hooks.is_empty();
    let moon = hooked && cardcode::blood_moon(g);
    let dryad = hooked && cardcode::dryad_colors(g, p);
    let granted = granted_cols(g); // Urborg / Yavimaya
    for &l in
        pl.lands.iter().chain(g.animated.iter().filter(|&&(q, m, _)| q == p && g.perm(m).on_bf).map(|(_, _, l)| l))
    {
        let actual =
            g.animated.iter().find(|&&(q, m, land)| q == p && land == l && g.perm(m).on_bf).map_or(l, |&(_, m, _)| m);
        let land = g.perm(l);
        if g.perm(actual).tapped {
            continue;
        }
        if crate::engine::combat::tap_sick(g, actual) || g.perm(actual).phased {
            continue; // a creature land (Astral Dragon's copy) is summoning sick: no {T} ability, its mana included
        }
        let t = &g.db.get(land.card()).tags;
        // Blood Moon: a plain Mountain with no abilities of its own (the board-wide check was made above)
        let plain = moon && !BASIC_NAMES.contains(&&*g.db.get(land.card()).name);
        if !plain && !restr_ok_for(g, p, pay_for, g.db.get(land.card()).mana_restr) {
            u.extend(with_exigent_grant(g, p, l, None, hooked, manual)); // Emrakul's {C}{C} has no restriction
            continue; // Mishra's Workshop: artifact spells only
        }
        let leyline = !plain && !granted_cols_for(g, p, Colors::NONE, plain).is_empty();
        // a granted "{T}: add one mana of any colour" (Leyline's basic types, a Lantern) that deals no damage and costs no life
        let granted_any = leyline || (anyc && !plain);
        if !plain && t.has(Tag::Tomb) && pl.life <= 2 {
            if granted_any {
                // Ancient Tomb's 2 damage would kill you, but its Leyline ability ({T}: one mana of any colour) deals none
                u.push(Unit {
                    convoke: false,
                    src: Source::Land(l),
                    cols: Colors::from_letters("WUBRG"),
                    amt: 1,
                    shape: Shape::Alt(Colors::NONE),
                });
            } else {
                u.extend(with_exigent_grant(g, p, l, None, hooked, manual)); // Emrakul's {C}{C} deals no damage
            }
            continue;
        }
        let mut amt = if plain { 1 } else { t.int(Tag::Amt).unwrap_or(1) };
        if !plain && let Some(n) = cardcode::dyn_mana_land(g, p, l) {
            amt = n as i32;
        }
        let one = amt == 1; // its own ability makes one mana (before Crypt Ghast's extra and the like)
        if hooked {
            amt += hooks::total_land_mana(g, p, l);
        }
        // a Lantern recolours a land that makes one mana; a land that makes several (Ancient Tomb, the Urza lands) keeps its
        // own ability and gets the Lantern's one mana of any colour as an alternative, like Leyline's (`Shape::Alt` below)
        // (a land with two or more own colours and several mana, a Karoo, keeps the old reading: any one colour, free)
        let keep_old = anyc && !one && land_cols(g, p, l, false, moon, dryad).count() > 1;
        let mut cols = land_cols(g, p, l, anyc && (one || keep_old), moon, dryad);
        if one {
            // Urborg / Yavimaya: also {B} / {G} (see granted_cols); Leyline of the Guildpact: any colour
            cols = cols.union(granted_cols_for(g, p, granted, plain));
        }
        if hooked && amt >= 2 && hooks::land_colorless(g, p, l, amt as u32) {
            cols = Colors::NONE; // Damping Sphere: one {C} instead of any other type and amount
            amt = 1;
        }
        let amt = amt.max(0) as u32;
        // several mana from one land: all one colour (Lotus Field), or one of each colour of its pair (a Karoo). Only
        // its own tagged colours: a land turned any-colour by a Lantern, Dryad or a card's rule stays free
        let mut shape = if amt >= 2 && !keep_old && !dryad && !plain && cardcode::land_colors(g, p, l).is_none() {
            let printed = t.int(Tag::Amt).unwrap_or(1).max(0) as u32;
            shape_of(t, t.str(Tag::C).unwrap_or("C"), cols, printed, amt, true)
        } else {
            Shape::Free
        };
        if granted_any && !one && !dryad && amt >= 2 && shape == Shape::Free && cols.count() <= 1 {
            // Leyline of the Guildpact: Ancient Tomb, Cabal Coffers, Gaea's Cradle, Mishra's Workshop also have the
            // basic types' ability, one mana of any colour: an alternative to their own, never both in one tap
            if cardcode::land_colors(g, p, l).is_none() {
                shape = Shape::Alt(cols);
                cols = Colors::from_letters("WUBRG");
            }
        }
        let own = Unit { src: Source::Land(l), cols, amt, shape, convoke: false };
        // Eldrazi Temple, Shrine of the Forsaken Gods: a second ability, {T}: Add {C}{C}, spent only on what it names. Not
        // under Blood Moon (`plain`), with Emrakul's grant (an unrestricted {C}{C} already), under Damping Sphere (one {C},
        // no better than the first ability: E3-L7), or while the Shrine's seven lands are not there. The AI taps the land
        // once, for the restricted {C}{C} when it pays for something it may, else the plain {C}; a person is offered both
        if !plain
            && !exigent_grant(g, l)
            && let Some((r, need)) = crate::impls::colourless::restricted_cc(&g.db.get(land.card()).name)
            && pl.lands.len() >= need
            && !(hooked && hooks::land_colorless(g, p, l, 2))
        {
            let n = 2 + if hooked { hooks::total_land_mana(g, p, l) } else { 0 };
            let cc = Unit::free(Source::RestrLand(l), Colors::NONE, n.max(0) as u32);
            if manual {
                u.push(own);
                u.push(cc);
                continue;
            }
            if restr_ok_for(g, p, pay_for, r) {
                u.push(cc);
                continue;
            }
        }
        u.extend(with_exigent_grant(g, p, l, Some(own), hooked, manual));
    }
    let rite = has(g, p, Tag::Rite);
    let no_art_mana = hooked && hooks::total_count(g, Event::NoArtifactMana, p) != 0;
    for &m in &pl.perms {
        let x = g.perm(m);
        if x.tapped || x.phased {
            continue;
        }
        if !g.auras.is_empty() && cardcode::locked(g, m, "noact") {
            continue; // Arrest, Encrust: no mana abilities either
        }
        let Some(c) = x.cd else {
            if rite && !crate::engine::combat::tap_sick(g, m) {
                u.push(Unit::free(Source::Perm(m), ident, 1));
            } else if let Some(Val::Str(cols)) =
                x.data.get(DataKey::Manatok).filter(|_| !crate::engine::combat::tap_sick(g, m))
            {
                u.push(Unit::free(Source::Perm(m), Colors::from_letters(cols), 1));
            } else if x.ttypes.contains(&"scion") || x.ttypes.contains(&"spawn") {
                u.push(Unit::free(Source::Scion(m), Colors::NONE, 1));
            }
            continue;
        };
        let d = g.db.get(c);
        let t = &d.tags;
        if t.has(Tag::Chromemox) {
            // Chrome Mox: one mana of the imprinted card's colours (none if nothing imprinted)
            if !x.colors.is_empty() {
                u.push(Unit::free(Source::Perm(m), x.colors, 1));
            }
            continue;
        }
        if let Some(rock) = t.str(Tag::Rock) {
            if no_art_mana && d.types.has(crate::cards::Types::ARTIFACT) {
                continue;
            }
            if !restr_ok_for(g, p, pay_for, d.mana_restr) && !(manual && d.mana_restr == Restr::CreatureSpell) {
                continue; // Powerstone, The Mightstone and Weakstone: not for nonartifact spells; Herd Heirloom: creature spells
            }
            let (a, col) = rock.split_once(':').unwrap_or((rock, "C"));
            let amt = cardcode::dyn_mana_perm(g, p, m).unwrap_or_else(|| a.parse().unwrap_or(1));
            let mut cols = tag_colors(col, ident);
            if &*d.name == "Star Compass" {
                cols = crate::impls::tymna_cards::star_compass_cols(g, p);
                if cols.is_empty() {
                    continue; // no basic land to copy
                }
            }
            if &*d.name == "Fellwar Stone" {
                cols = Colors::NONE;
                for q in g.opps(p) {
                    for &l in &g.player(q).lands {
                        cols = cols.union(land_colors_now(g, q, l));
                    }
                }
            }
            if amt > 0 {
                // Gilded Lotus: all of it one colour; a Signet: one of each colour of its pair
                let shape = shape_of(t, col, cols, a.parse().unwrap_or(1), amt, true);
                u.push(Unit { src: Source::Perm(m), cols, amt, shape, convoke: false });
            }
        } else if let Some(dork) = t.str(Tag::Dork).filter(|_| !crate::engine::combat::tap_sick(g, m)) {
            if d.mana_restr == Restr::DragonCreature && x.neutered {
                continue;
            }
            if !restr_ok_for(g, p, pay_for, d.mana_restr) && !(manual && d.mana_restr == Restr::DragonCreature) {
                continue; // Giada (Angel spells), Hydro-Channeler (instants and sorceries), Rivaz (Dragon creatures)
            }
            let amt = cardcode::dyn_mana_perm(g, p, m).unwrap_or(1);
            let mut each = false;
            let cols = if &*d.name == "Delighted Halfling" {
                cardcode::halfling_colors(g, p).unwrap_or(Colors::NONE)
            } else if &*d.name == "Bloom Tender" {
                // one mana of each colour among your permanents (never more than those colours: `amt` counts them)
                each = true;
                let c = crate::impls::t5::bloom_tender_colours(g, p);
                if c.is_empty() { tag_colors(dork, ident) } else { c }
            } else {
                tag_colors(dork, ident)
            };
            if amt > 0 {
                // Sanctum Weaver, Wirewood Channeler: X mana of any one colour
                let shape = if each && cols.count() == amt && amt >= 2 {
                    Shape::Each
                } else {
                    shape_of(t, dork, cols, 1, amt, false)
                };
                u.push(Unit { src: Source::Perm(m), cols, amt, shape, convoke: false });
            }
        } else if &*d.name == crate::impls::mikaeus_cards::PRIEST
            && !x.neutered
            && !crate::engine::combat::tap_sick(g, m)
            && (manual || !crate::human::is_human(g, p))
        {
            // a person is offered one unit per artifact they could sacrifice; the AI one for the artifact it can spare
            // (an artifact is sacrificed once: a second Priest of the AI's takes the next one)
            let taken: Vec<_> = u
                .iter()
                .filter_map(|w| match w.src {
                    Source::Priest(_, s) => Some(s),
                    _ => None,
                })
                .collect();
            for (a, mv) in crate::impls::mikaeus_cards::priest_fodder(g, p, m, manual, &taken) {
                u.push(Unit::free(Source::Priest(m, a), Colors::from_letters("B"), mv));
            }
        } else if &*d.name == crate::impls::newcards_b::MARVIN && !crate::engine::combat::tap_sick(g, m) {
            if let Some(unit) = marvin_mana(g, p, m) {
                u.push(unit);
            }
        } else if rite && d.creature && x.noatk && !crate::engine::combat::tap_sick(g, m) {
            u.push(Unit::free(Source::Perm(m), ident, 1));
        }
    }
    if crate::impls::t6_blue::rain_of_filth_active(g, p) {
        // --- card-models-2: Rain of Filth: every land p controls, tapped or not, can be sacrificed for {B}
        for &l in &pl.lands {
            u.push(Unit::free(Source::SacLand(l), Colors::from_letters("B"), 1));
        }
    }
    let held = crate::engine::reserve::held_by(g, p);
    let tre = if no_art_mana { 0 } else { pl.live_treasures().saturating_sub(held.map_or(0, |h| h.treasures)) };
    let bonus = if hooked { hooks::total_count(g, Event::TreasureBonus, p) } else { 0 };
    // one unit per Treasure, at most 1000: a doubling loop (Miirym t5: Thrakkus copies doubling the power of Old
    // Gnawbone copies) can make billions, and a unit each ran the game out of memory; 1000 mana pays for anything
    let tre_amt = (1 + bonus).max(0) as u32;
    // Goldspan Dragon: "two mana of any one color", not two single mana
    let tre_shape = if tre_amt >= 2 && ident.count() >= 2 { Shape::One } else { Shape::Free };
    for _ in 0..tre.min(1000) {
        u.push(Unit { src: Source::Treasure, cols: ident, amt: tre_amt, shape: tre_shape, convoke: false });
    }
    if hooked {
        u = adjust_mana(g, p, u);
    } else {
        u.extend(cardcode::hand_mana(g, p)); // Spirit Guides need no hooked permanent
    }
    // floating mana, at most 1000 of each entry (the same doubling boards float billions); restricted mana only where
    // it may be spent
    for m in pl.mana.iter() {
        if restr_ok_for(g, p, pay_for, m.key.restr) {
            let cols = m.key.kind.cols(ident);
            u.extend((0..m.amt.min(1000)).map(|_| Unit::free(Source::Pool(m.key), cols, 1)));
        }
    }
    if convoke {
        // each untapped creature pays for {1} or one pip of its own colours (CR 702.51a)
        for &m in &pl.perms {
            let x = g.perm(m);
            if g.is_creature(m)
                && !x.tapped
                && !x.phased
                && !u.iter().any(|w| {
                    // (a Priest that taps for mana is not tapped for convoke too, and the artifact it sacrifices is gone)
                    w.src == Source::Perm(m)
                        || matches!(w.src, Source::Land(l) | Source::RestrLand(l) if g.animated.iter().any(|&(_, a, b)| a == m && b == l))
                        || matches!(w.src, Source::Priest(pm, s) if pm == m || s == crate::impls::mikaeus_cards::Sac::Perm(m))
                })
            {
                let cols = crate::engine::values::colors_of(g, m);
                u.push(Unit { convoke: true, ..Unit::free(Source::Perm(m), cols, 1) });
            }
        }
    }
    if !g.keep_untapped.is_empty() {
        // a combo piece that must stay untapped is no mana source, by its own ability or another's (Relic of Legends,
        // Enduring Vitality add theirs through `extra_mana`)
        u.retain(|w| !matches!(w.src, Source::Perm(m) | Source::Scion(m) | Source::Priest(m, _) if g.keep_untapped.contains(&m)));
    }
    // what another cost of the cast takes (a card it discards, a creature it taps) is no mana (`engine::cast::holding`)
    if let Some(h) = held {
        u.retain(|w| match w.src {
            Source::HandCard(c) => !h.cards.contains(&c),
            Source::Perm(m) | Source::Scion(m) => !h.perms.contains(&m),
            Source::Priest(m, a) => {
                !h.perms.contains(&m) && !matches!(a, crate::impls::mikaeus_cards::Sac::Perm(x) if h.perms.contains(&x))
            }
            Source::SacLand(l) => !h.perms.contains(&l),
            Source::Land(l) | Source::RestrLand(l) => !h.tapped.contains(&l),
            _ => true,
        });
    }
    // a card being cast is no mana for itself (a Spirit Guide paid for as a creature spell)
    if let Some(c) = pay_for {
        u.retain(|w| w.src != Source::HandCard(c));
    }
    u
}

/// May mana with restriction `r` pay for what p is paying for now (rule 106.6)? `Game::pay_for` is the spell being
/// cast; `None` is an ability or another cost (a tax, a ward payment), which only `None` and `NotNonartifact` mana
/// may pay.
#[inline]
pub fn restr_ok(g: &Game, p: PlayerId, r: Restr) -> bool {
    restr_ok_for(g, p, paying(g), r)
}

thread_local! {
    /// what a read-only affordability check asks about: a spell (`can_pay_spell`, `total_mana_spell`, `units_for`), or
    /// Some(None), a cost that is no spell. The colour hooks of
    /// lands and creatures (Plaza of Heroes, Cavern of Souls, Haven of the Spirit Dragon ...) read it through
    /// `paying`, so the check sees the same colours `pay_spell` will (which sets `Game::pay_for` itself)
    static PAY_PEEK: std::cell::Cell<Option<Option<CardId>>> = const { std::cell::Cell::new(None) };
}

/// puts the peeked spell back when the check ends, even by a panic
struct PeekGuard(Option<Option<CardId>>);

impl Drop for PeekGuard {
    fn drop(&mut self) {
        PAY_PEEK.with(|c| c.set(self.0));
    }
}

fn peek(c: CardId) -> PeekGuard {
    peek_for(Some(c))
}

/// a check that asks about spell `c`, or (None) about a cost that is no spell, whatever is being paid for now
fn peek_for(c: Option<CardId>) -> PeekGuard {
    PeekGuard(PAY_PEEK.with(|x| x.replace(Some(c))))
}

/// The spell being paid for, as the mana colour hooks see it: the one a read-only check is asking about, else
/// `Game::pay_for`.
#[inline]
pub fn paying(g: &Game) -> Option<CardId> {
    PAY_PEEK.with(|c| c.get()).unwrap_or(g.pay_for)
}

pub(crate) fn restr_ok_for(g: &Game, p: PlayerId, pay_for: Option<CardId>, r: Restr) -> bool {
    let spell = || pay_for.map(|c| g.db.get(c));
    match r {
        Restr::None => true,
        Restr::SpellOnly => pay_for.is_some(),
        Restr::NotNonartifact => spell().is_none_or(|d| d.types.has(crate::cards::Types::ARTIFACT)),
        Restr::ArtifactSpell => spell().is_some_and(|d| d.types.has(crate::cards::Types::ARTIFACT)),
        Restr::InstantSorcery => spell().is_some_and(|d| d.instant || d.sorcery),
        Restr::Legendary => spell().is_some_and(|d| d.tag(Tag::Leg)),
        Restr::DragonCreature => {
            spell().is_some_and(|d| d.creature && (d.has_subtype("dragon") || d.has_kw("changeling")))
        }
        Restr::Subtype(t) => spell().is_some_and(|d| d.has_subtype(t) || d.has_kw("changeling")),
        Restr::CreatureType(t) => {
            pay_for.is_some_and(|c| g.db.get(c).creature && crate::impls::galadriel::card_is(g, p, c, t))
        }
        Restr::CreatureSpell => spell().is_some_and(|d| d.creature),
        Restr::ColorlessEldrazi => spell().is_some_and(crate::impls::colourless::colourless_eldrazi),
        Restr::ColorlessSpell => spell().is_some_and(crate::impls::colourless::colourless_spell),
    }
}

/// The restriction on the mana a card's own mana ability makes (`CardDef::mana_restr`, looked up once at load): its
/// tags (Mishra's Workshop, the Powerstones) or its name. Lands that make {C} or restricted coloured mana (Plaza of
/// Heroes, Unclaimed Territory ...) choose their colours by `restr_ok` in their colour code instead.
/// the rider on the mana a card's own mana ability makes (`CardDef::mana_rider`, at load)
pub fn rider_of(name: &str) -> Rider {
    match name {
        "Cavern of Souls" | "Delighted Halfling" => Rider::Uncounterable,
        _ => Rider::None,
    }
}

pub fn restr_of(name: &str, tags: &crate::cards::Tags) -> Restr {
    if tags.has(Tag::Workshop) {
        return Restr::ArtifactSpell;
    }
    if tags.has(Tag::Pstone) {
        return Restr::NotNonartifact;
    }
    match name {
        "Giada, Font of Hope" => Restr::Subtype("angel"),
        "Hydro-Channeler" => Restr::InstantSorcery,
        "Rivaz of the Claw" => Restr::DragonCreature,
        "Herd Heirloom" => Restr::CreatureSpell,
        _ => Restr::None,
    }
}

/// mana locks and bonuses from card code (Karn + Lattice, Collector Ouphe, Cursed Totem, Kinnan, Urza), and
/// Elvish Spirit Guide in hand. Python's `CI.adjust_mana`.
fn adjust_mana(g: &Game, p: PlayerId, mut u: Vec<Unit>) -> Vec<Unit> {
    if hooks::total_count(g, Event::ManaLock, p) != 0 {
        return vec![];
    }
    if hooks::total_count(g, Event::NoCreatureMana, p) != 0 {
        u.retain(|w| !matches!(w.src, Source::Perm(m) | Source::Priest(m, _) if g.is_creature(m)));
    }
    // --- Tiers 4/5 (chulane-kinnan): Nyxbloom Ancient triples what a tapped permanent makes (before Kinnan's extra)
    let nyx = crate::impls::t45_chulane_kinnan::nyxbloom_factor(g, p);
    let triple = |w: &mut Unit| {
        if nyx > 1
            && (crate::impls::t45_chulane_kinnan::tapped_source(w.src)
                || matches!(w.src, Source::Priest(..) | Source::RestrLand(_)))
        {
            w.amt *= nyx;
        }
    };
    u.iter_mut().for_each(triple);
    let bonus = hooks::total_count(g, Event::NonlandManaBonus, p);
    if bonus != 0 {
        for w in &mut u {
            // (Kinnan adds one mana of a type the permanent produced: a sacrifice that made none triggers nothing, CR 106.12a)
            if matches!(w.src, Source::Priest(..)) && w.amt == 0 {
                continue;
            }
            if matches!(w.src, Source::Perm(_) | Source::Priest(..) | Source::Treasure) {
                w.amt = (w.amt as i32 + bonus).max(0) as u32;
            }
        }
    }
    // Forsaken Monument: "Whenever you tap a permanent for {C}, add an additional {C}." A triggered mana ability, so once per
    // tap whatever the amount made, after Nyxbloom (which replaces only the tapped permanent's own mana: the extra is never
    // tripled) and beside Kinnan's extra (a separate trigger off the same tap). Not for a unit that makes nothing (Dark
    // Depths), a source that can make a colour (a painland, an `Alt` or `OrC` unit: proposed limit E3-L3), a Treasure or
    // Priest, a sacrifice (Scion, Spawn) or convoke
    let monuments = crate::impls::colourless::monument_count(g, p);
    if monuments > 0 {
        for w in &mut u {
            if w.amt > 0
                && matches!(w.src, Source::Land(_) | Source::Perm(_) | Source::RestrLand(_))
                && w.cols.is_empty()
                && matches!(w.shape, Shape::Free | Shape::One | Shape::Each)
                && crate::impls::colourless::makes_colourless(g, w)
            {
                w.amt += monuments;
            }
        }
    }
    for (src, imp) in hooks::hooked(g, Event::ExtraMana) {
        if g.perm(src).owner == p {
            let mut extra = (imp.extra_mana.unwrap())(g, src, p, &u);
            extra.iter_mut().for_each(triple); // --- Tiers 4/5 (chulane-kinnan): Nyxbloom Ancient
            u.extend(extra);
        }
    }
    // --- model-gaps-a3: Marvin, Murderous Mimic has Quirion Ranger's and Wirewood Symbiote's untap abilities (their
    // units, with Marvin as the source: it is Marvin that may use it once each turn)
    for &m in &g.player(p).perms {
        let x = g.perm(m);
        if x.on_bf
            && !x.phased
            && !x.neutered
            && x.cd.is_some_and(|c| &*g.db.get(c).name == crate::impls::newcards_b::MARVIN)
        {
            for donor in ["Quirion Ranger", "Wirewood Symbiote"] {
                let cd = g.player(p).perms.iter().copied().find_map(|d| {
                    let y = g.perm(d);
                    (y.on_bf && !y.phased && !y.neutered && g.is_creature(d) && y.name == donor)
                        .then_some(y.cd)
                        .flatten()
                });
                if let Some(f) = cd.and_then(|c| g.registry.get(c)).and_then(|c| c.extra_mana) {
                    let mut extra = f(g, m, p, &u);
                    extra.iter_mut().for_each(triple);
                    u.extend(extra);
                }
            }
        }
    }
    u.extend(cardcode::hand_mana(g, p)); // Spirit Guides (also added in `units` when nothing is hooked)
    u
}

/// restricted mana in the pool (Karn's): the planner spends it first, while it may
fn restricted_float(src: Source) -> bool {
    matches!(src, Source::Pool(k) if k.restr != Restr::None)
}

fn is_pain(g: &Game, src: Source) -> bool {
    match src {
        Source::Land(l) => {
            let d = g.db.get(g.perm(l).card());
            // Mana Confluence (1 life per tap) and City of Brass (1 damage per tap) hurt like a painland: tapped late
            let hurts = (d.tags.has(Tag::Tomb) && !exigent_grant(g, l)) // (a granted Tomb taps for the painless {C}{C})
                || d.tags.has(Tag::Pain)
                || matches!(&*d.name, "Mana Confluence" | "City of Brass");
            hurts && !moon_land(g, l)
        }
        Source::Perm(m) => mana_card(g, m).is_some_and(|c| g.db.get(c).tag(Tag::Pain)),
        _ => false,
    }
}

const WUBRG: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// How many of each unit pay `generic` + `pips` (None if they can't), and which coloured pips each paid for.
/// Python's `plan_pay`, with the same tie-breaking (the first best unit wins).
/// a unit paid with only when nothing else can: a Treasure, a land sacrificed (Rain of Filth), an artifact sacrificed
/// (Priest of Yawgmoth)
fn last_resort(s: Source) -> bool {
    matches!(s, Source::Treasure | Source::SacLand(_) | Source::Priest(..))
}

/// May a unit that is `Shape::One` or `Each`, which has paid pips `col` already, pay one more pip of colour `c`
/// (which it can make)? `One`: only the colour it is paying. `Each`: at most one of each colour per whole set, the few
/// mana beyond whole sets standing in for any of its colours.
/// `Shape::Alt(a)`: did a payment that took `n` of the unit's mana for the coloured pips `col` (and generic mana) use
/// the land's own ability (`a`, `amt` mana) and not Leyline's one mana of any colour? Pips its own ability can make
/// ({C} for a colourless one, its colour) mean its own; any other coloured pip means Leyline's. With no pips: one mana
/// is Leyline's (no damage) unless the own ability makes a colour (a free choice, the leftover floats), two or more
/// are its own.
fn alt_uses_own(a: Colors, n: u32, col: &str) -> bool {
    if col.is_empty() { n >= 2 || !a.is_empty() } else { col.chars().all(|x| x == 'C' || a.has(x)) }
}

/// May an `Alt(a)` unit, which has paid pips `col` already, pay one more pip `c`? A fresh unit pays any colour (Leyline's
/// ability: one mana), or {C} when its own ability is colourless and makes more than one; once it has paid, only its
/// own ability goes on (more of its colours, more {C}).
fn alt_fits(w: &Unit, a: Colors, col: &str, c: char) -> bool {
    let own = if c == 'C' { a.is_empty() && w.amt >= 2 } else { a.has(c) };
    if col.is_empty() { c != 'C' || own } else { own && alt_uses_own(a, 0, col) }
}

/// May an `Each` unit (or the coloured side of an `OrC { each: true }` one), which has paid pips `col` already, pay one more pip `c`?
fn each_fits(w: &Unit, col: &str, c: char) -> bool {
    let (k, spare) = (w.sets(), w.amt - w.sets() * w.cols.count());
    let over: u32 = WUBRG
        .iter()
        .filter(|&&x| w.cols.has(x))
        .map(|&x| (col.chars().filter(|&y| y == x).count() as u32 + u32::from(x == c)).saturating_sub(k))
        .sum();
    over <= spare
}

fn fits_shape(w: &Unit, col: &str, c: char) -> bool {
    match w.shape {
        Shape::Free => true,
        Shape::One => col.is_empty() || col.starts_with(c),
        Shape::Alt(a) => alt_fits(w, a, col, c),
        Shape::Each => each_fits(w, col, c),
        // the first pip picks the ability: {C} pips are the granted {C}{C}, coloured ones the land's own
        Shape::OrC { each } => {
            if col.is_empty() {
                true
            } else if col.chars().all(|x| x == 'C') {
                c == 'C'
            } else {
                c != 'C' && (!each || each_fits(w, col, c))
            }
        }
    }
}

/// unit `i` of `u` is a creature already used the other way: a Scion is tapped for convoke as the cost is paid, after
/// every mana ability, or it was sacrificed for its mana (CR 601.2g-h, 702.51a), not both for one cost
pub(crate) fn taken(u: &[Unit], used: &[u32], i: usize) -> bool {
    let other = match u[i].src {
        Source::Scion(m) => u.iter().position(|w| w.convoke && w.src == Source::Perm(m)),
        Source::Perm(m) if u[i].convoke => u.iter().position(|w| w.src == Source::Scion(m)),
        _ => None,
    };
    other.is_some_and(|j| used[j] > 0)
}

pub fn plan_pay(g: &Game, u: &[Unit], generic: u32, pips: &str) -> Option<(Vec<u32>, Vec<String>)> {
    plan_greedy(g, u, generic, pips)
        .or_else(|| u.iter().any(|w| w.convoke).then(|| match_payment(g, u, generic, pips)).flatten())
}

fn plan_greedy(g: &Game, u: &[Unit], generic: u32, pips: &str) -> Option<(Vec<u32>, Vec<String>)> {
    let mut rem: Vec<u32> = u.iter().map(|w| w.amt).collect();
    let mut used = vec![0u32; u.len()];
    let mut col = vec![String::new(); u.len()];
    let mut order: Vec<char> = pips.chars().collect();
    // --- thanos: a {C} pip (colourless mana, not generic: Thanos's power-up) is paid only by a colourless unit, and one whose
    // mana really is {C}: a unit with no colours that stands for "any colour" in a colourless-identity deck (Mox Diamond, a
    // Treasure, floating `Kind::Any`) is coloured mana (E3a)
    let fits = |w: &Unit, c: char| match w.shape {
        // Leyline's any colour (`cols` is WUBRG then; a granted coloured land's own colours), or its own {C}{C}
        Shape::Alt(a) => {
            (c != 'C' && (w.cols.has(c) || w.cols.count() == 5)) || (c == 'C' && a.is_empty() && w.amt >= 2)
        }
        Shape::OrC { .. } => c == 'C' || w.cols.has(c), // the granted {C}{C}, or its own coloured mana
        // (a filter land taps for {C} by itself, whatever colours its filter ability is read to make)
        _ if c == 'C' => crate::impls::colourless::makes_colourless(g, w),
        _ => w.cols.has(c),
    };
    order.sort_by_key(|&c| (0..u.len()).filter(|&i| fits(&u[i], c)).map(|i| rem[i]).sum::<u32>()); // stable
    for c in order {
        let mut best: Option<(usize, (bool, bool, u32, bool))> = None;
        for (i, w) in u.iter().enumerate() {
            // a unit of several mana pays only the colours it can make together (`Shape`): one colour for a Lotus, one
            // of each for a Karoo; the plain case (the common one) is just `fits`
            if rem[i] > 0 && !taken(u, &used, i) && fits(w, c) && (w.shape == Shape::Free || fits_shape(w, &col[i], c))
            {
                // a Lotus already paying a colour is that colour only
                let colours = if w.shape == Shape::One && !col[i].is_empty() { 1 } else { w.cols.count() };
                // on a tie, a land's Leyline ability (one mana, the land's own is lost) goes after a plain source
                let alt_one = matches!(w.shape, Shape::Alt(a) if c != 'C' && !a.has(c));
                let k = (!restricted_float(w.src), last_resort(w.src), colours, alt_one);
                if best.is_none_or(|b| k < b.1) {
                    best = Some((i, k));
                }
            }
        }
        let (i, _) = best?;
        rem[i] -= 1;
        used[i] += 1;
        col[i].push(c);
        if let Shape::Alt(a) = u[i].shape
            && c != 'C'
            && !a.has(c)
        {
            rem[i] = 0; // Leyline's ability made one mana for this pip; the land's own ability was not used
        }
    }
    let mut need = generic;
    while need > 0 {
        let avail: Vec<(char, u32)> = WUBRG
            .iter()
            .map(|&c| (c, (0..u.len()).filter(|&i| u[i].cols.has(c)).map(|i| rem[i]).sum::<u32>()))
            .collect();
        // Emrakul, the Exigent Doom: its cast untaps the lands, so they pay first (after the painless ones, before the pain)
        let lands_first = g.pay_for.is_some_and(|c| &*g.db.get(c).name == "Emrakul, the Exigent Doom");
        type Key = (bool, bool, bool, bool, u32, u32, i64); // Karn's mana first, Treasure last, pain late, rocks after lands (Emrakul), waste, colours, scarcity
        let mut best: Option<(usize, Key)> = None;
        for (i, w) in u.iter().enumerate() {
            if rem[i] == 0 || taken(u, &used, i) {
                continue;
            }
            // an untouched Alt land with a colourless own ability pays one generic mana with Leyline's ability: no waste, no damage
            let leyline_one = need == 1 && used[i] == 0 && matches!(w.shape, Shape::Alt(a) if a.is_empty());
            let waste = if used[i] > 0 || leyline_one { 0 } else { rem[i].saturating_sub(need) };
            let scarce = avail.iter().filter(|(c, _)| w.cols.has(*c)).map(|x| x.1).min().unwrap_or(0);
            let k = (
                !restricted_float(w.src),
                last_resort(w.src),
                is_pain(g, w.src) && !leyline_one,
                lands_first && !matches!(w.src, Source::Land(_) | Source::RestrLand(_)),
                waste,
                w.cols.count(),
                -(scarce as i64),
            );
            if best.is_none_or(|b| k < b.1) {
                best = Some((i, k));
            }
        }
        let (i, _) = best?;
        let take = rem[i].min(need);
        rem[i] -= take;
        used[i] += take;
        need -= take;
        if take == 1 && used[i] == 1 && col[i].is_empty() && matches!(u[i].shape, Shape::Alt(a) if a.is_empty()) {
            rem[i] = 0; // paid with Leyline's one mana: the own {C}{C} was not made
        }
    }
    Some((used, col))
}

/// Capacitated bipartite matching for independent mana and convoke choices. An augmenting path can move an earlier
/// pip to another creature; neither source order nor the order of the pips can lose a complete assignment.
/// Coupled multi-mana abilities keep the existing shape planner.
pub(crate) fn match_payment(g: &Game, u: &[Unit], generic: u32, pips: &str) -> Option<(Vec<u32>, Vec<String>)> {
    let independent = |w: &Unit| {
        w.amt <= 1
            || !matches!(w.shape, Shape::Alt(_) | Shape::OrC { .. }) && (w.cols.count() <= 1 || w.shape == Shape::Free)
    };
    let mut groups: Vec<Vec<usize>> = vec![];
    for (i, w) in u.iter().enumerate() {
        let paired = match w.src {
            Source::Scion(m) => {
                groups.iter().position(|xs| xs.iter().any(|&j| u[j].convoke && u[j].src == Source::Perm(m)))
            }
            Source::Perm(m) if w.convoke => {
                groups.iter().position(|xs| xs.iter().any(|&j| u[j].src == Source::Scion(m)))
            }
            _ => None,
        };
        if let Some(k) = paired {
            groups[k].push(i);
        } else {
            groups.push(vec![i]);
        }
    }
    let letters = ['W', 'U', 'B', 'R', 'G', 'C', '*'];
    let mut need = [0u32; 7];
    need[6] = generic;
    for c in pips.chars() {
        let i = letters.iter().position(|&x| x == c)?;
        need[i] = need[i].checked_add(1)?;
    }
    let total = need.iter().try_fold(0u32, |n, &x| n.checked_add(x))?;
    let fits =
        |i: usize, c: char| c == '*' || independent(&u[i]) && plan_greedy(g, &u[i..i + 1], 0, &c.to_string()).is_some();
    #[derive(Clone)]
    struct Edge {
        to: usize,
        rev: usize,
        cap: u32,
    }
    fn edge(graph: &mut [Vec<Edge>], a: usize, b: usize, cap: u32) -> usize {
        let (i, j) = (graph[a].len(), graph[b].len());
        graph[a].push(Edge { to: b, rev: j, cap });
        graph[b].push(Edge { to: a, rev: i, cap: 0 });
        i
    }
    let source = groups.len() + 7;
    let sink = source + 1;
    let mut graph = vec![vec![]; sink + 1];
    let mut links = vec![[None; 7]; groups.len()];
    for (k, xs) in groups.iter().enumerate() {
        let cap = if xs.len() > 1 { 1 } else { u[xs[0]].amt };
        edge(&mut graph, source, k, cap);
        for (c, &letter) in letters.iter().enumerate() {
            if need[c] > 0 && xs.iter().any(|&i| fits(i, letter)) {
                links[k][c] = Some(edge(&mut graph, k, groups.len() + c, cap));
            }
        }
    }
    for (c, &n) in need.iter().enumerate() {
        edge(&mut graph, groups.len() + c, sink, n);
    }
    let mut flow = 0;
    while flow < total {
        let mut prev = vec![None; graph.len()];
        let mut queue = std::collections::VecDeque::from([source]);
        prev[source] = Some((source, 0));
        while let Some(a) = queue.pop_front() {
            for (i, e) in graph[a].iter().enumerate() {
                if e.cap > 0 && prev[e.to].is_none() {
                    prev[e.to] = Some((a, i));
                    queue.push_back(e.to);
                }
            }
        }
        prev[sink]?;
        let mut n = total - flow;
        let mut b = sink;
        while b != source {
            let (a, i) = prev[b]?;
            n = n.min(graph[a][i].cap);
            b = a;
        }
        let mut b = sink;
        while b != source {
            let (a, i) = prev[b]?;
            let rev = graph[a][i].rev;
            graph[a][i].cap -= n;
            graph[b][rev].cap += n;
            b = a;
        }
        flow += n;
    }
    let mut used = vec![0; u.len()];
    let mut col = vec![String::new(); u.len()];
    for (k, xs) in groups.iter().enumerate() {
        for (c, &letter) in letters.iter().enumerate() {
            if let Some(e) = links[k][c] {
                let edge = &graph[k][e];
                let n = graph[edge.to][edge.rev].cap;
                if n > 0 {
                    let i = *xs.iter().find(|&&i| fits(i, letter))?;
                    used[i] += n;
                    if letter != '*' {
                        col[i].extend(std::iter::repeat_n(letter, n as usize));
                    }
                }
            }
        }
    }
    Some((used, col))
}

pub fn can_pay(g: &Game, p: PlayerId, generic: u32, pips: &str, convoke: bool) -> bool {
    if crate::human::is_human(g, p) {
        return crate::human::mana::pool_can_pay(g, p, generic, pips); // practice mode: from the person's pool
    }
    let u = mana_units(g, p, convoke);
    plan_pay(g, &u, generic, pips).is_some()
}

/// `can_pay` for an ability that taps `perms` as part of its cost ({T}): none of them is among the mana
/// (`reserve::pay_tapping` pays it so)
pub fn can_pay_tapping(g: &Game, p: PlayerId, perms: &[PermId], generic: u32, pips: &str) -> bool {
    if crate::human::is_human(g, p) {
        return crate::human::mana::pool_can_pay(g, p, generic, pips);
    }
    let mut u = mana_units(g, p, false);
    u.retain(|w| match w.src {
        Source::Land(m) | Source::RestrLand(m) => !perms.contains(&m),
        Source::Perm(m) | Source::Scion(m) | Source::SacLand(m) => !perms.contains(&m),
        Source::Priest(m, a) => {
            !perms.contains(&m) && !matches!(a, crate::impls::mikaeus_cards::Sac::Perm(x) if perms.contains(&x))
        }
        _ => true,
    });
    plan_pay(g, &u, generic, pips).is_some()
}

/// could p pay for spell `c` and still have the permanent `fodder`, or a Treasure, to sacrifice for it? What makes
/// mana by being sacrificed is gone once it has paid; what only taps may pay and then be sacrificed (CR 601.2g-h)
pub(crate) fn can_pay_leaving(
    g: &Game,
    p: PlayerId,
    c: CardId,
    cost: &Cost,
    fodder: crate::engine::cast::Fodder,
) -> bool {
    use crate::engine::cast::Fodder;
    let mut u = units_for(g, p, Some(c), false);
    match fodder {
        Fodder::Perm(x) => u.retain(|w| match w.src {
            Source::Scion(m) | Source::SacLand(m) => m != x,
            Source::Perm(m) if matches!(g.perm(m).name, "Lotus Petal" | "Black Lotus") => m != x,
            Source::Priest(_, a) => !matches!(a, crate::impls::mikaeus_cards::Sac::Perm(m) if m == x),
            _ => true,
        }),
        Fodder::Treasure => {
            if g.player(p).treasures == 0 {
                return false;
            }
            // (a tapped Treasure is no mana and is as good to sacrifice)
            if g.player(p).tapped_treasures == 0
                && let Some(i) = u.iter().position(|w| w.src == Source::Treasure)
            {
                u.remove(i);
            }
        }
    }
    plan_pay(g, &u, cost.generic(), cost.pips()).is_some()
}

/// Affordability for a spell, including sources restricted to casting it and the colours its mana hooks give for it.
pub fn can_pay_spell(g: &Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> bool {
    let (generic, pips) = (cost.generic(), cost.pips());
    if crate::human::is_human(g, p) {
        return crate::human::mana::card_cost_problem(g, p, c, cost).is_none();
    }
    if forbidden_where_held(g, p, c) {
        return false; // as `pay_spell`, so that a check and its payment agree
    }
    if crate::engine::cast::extra_held_from_mana(g, c) {
        return crate::engine::reserve::leaving_extra(&mut g.clone(), p, c, cost, convoke).unwrap_or(None).is_some();
    }
    let _peek = peek(c);
    plan_pay(g, &units(g, p, convoke, false, Some(c)), generic, pips).is_some()
}

/// `can_pay_spell` of the mana alone, whatever else the cost takes (`reserve::hold_for` asks that itself)
pub(crate) fn can_pay_spell_bare(g: &Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> bool {
    if crate::human::is_human(g, p) {
        return crate::human::mana::card_cost_problem(g, p, c, cost).is_none();
    }
    if forbidden_where_held(g, p, c) {
        return false;
    }
    let _peek = peek(c);
    plan_pay(g, &units(g, p, convoke, false, Some(c)), cost.generic(), cost.pips()).is_some()
}

/// a spell p may not cast from the zone it sits in now is not paid for (a card in no such zone, as one cast from the
/// library, is its caller's question)
fn forbidden_where_held(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    let zone = if pl.hand.contains(&c) {
        "hand"
    } else if pl.cmds_in_zone().any(|x| x == c) {
        "cmd"
    } else if pl.gy.contains(&c) {
        "gy"
    } else if pl.exile.contains(&c) {
        "exile"
    } else {
        return false;
    };
    crate::engine::cast::cast_forbidden(g, p, c, zone)
}

/// Pay a spell's cost, restoring both payment contexts even if payment is interrupted.
pub fn pay_spell(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> Res<Paid> {
    if forbidden_where_held(g, p, c) {
        return Ok(Paid(false));
    }
    // the mana leaves what the spell's additional cost takes (the only creature is not the Scion spent for mana)
    if crate::engine::cast::extra_held_from_mana(g, c) && !crate::human::is_human(g, p) {
        let Some(held) = crate::engine::reserve::leaving_extra(g, p, c, cost, convoke)? else {
            return Ok(Paid(false));
        };
        return crate::engine::reserve::holding(g, p, held, |g| pay_spell_bare(g, p, c, cost, convoke));
    }
    pay_spell_bare(g, p, c, cost, convoke)
}

/// `pay_spell` without the hold for the spell's additional cost
pub(crate) fn pay_spell_bare(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> Res<Paid> {
    if forbidden_where_held(g, p, c) {
        return Ok(Paid(false));
    }
    let (generic, pips) = (cost.generic(), cost.pips());
    let prev = g.pay_for.replace(c);
    let spending = g.player_mut(p).pool.spending.replace(crate::human::mana::Spending::Card(c));
    let result = pay(g, p, generic, pips, convoke);
    g.player_mut(p).pool.spending = spending;
    g.pay_for = prev;
    result
}

/// Can p pay for casting c by a cost card code names (a flash line, a blitz, an evoke or an adventure, a protector's
/// cast, another face)? The cost increases and reductions apply to it as to any cast (CR 601.2f)
pub fn can_pay_cast(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> bool {
    can_pay_spell(g, p, c, &named_cost(g, p, c, generic, pips), false)
}

/// pay it (`can_pay_cast`); false (nothing paid) if p can't
pub fn pay_cast(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Res<Paid> {
    let cost = named_cost(g, p, c, generic, pips);
    pay_spell(g, p, c, &cost, false)
}

/// `cost_of_alt` with a Phyrexian symbol the caller named kept as mana: card code that offers 2 life for it asks for the
/// cost without it
pub fn named_cost(g: &Game, p: PlayerId, c: CardId, generic: u32, named: &str) -> Cost {
    let cost = cost_of_alt(g, p, c, generic, named);
    let mut pips = cost.pips().to_string();
    let mut seen = String::new();
    for col in g.db.get(c).phyrexian.chars() {
        if !seen.contains(col) {
            seen.push(col);
            for _ in pips.matches(col).count()..named.matches(col).count() {
                pips.push(col);
            }
        }
    }
    cost.with_pips(pips)
}

/// Mana usable for this spell, for X and other cast-affordability estimates.
pub fn total_mana_spell(g: &Game, p: PlayerId, c: CardId, convoke: bool) -> u32 {
    let _peek = peek(c);
    units(g, p, convoke, false, Some(c)).iter().map(|w| w.amt).sum()
}

/// the sources that may pay for spell `c` (None: an ability or another cost), as `pay_spell` would read them
pub(crate) fn units_for(g: &Game, p: PlayerId, c: Option<CardId>, convoke: bool) -> Vec<Unit> {
    let _peek = peek_for(c);
    units(g, p, convoke, false, c)
}

/// p pays the cost; false (nothing paid) if it can't
pub fn pay(g: &mut Game, p: PlayerId, generic: u32, pips: &str, convoke: bool) -> Res<Paid> {
    if crate::human::is_human(g, p) {
        let ok = crate::human::mana::pay_from_pool(g, p, generic, pips).is_none();
        if ok {
            if !g.spent_keep {
                g.mana_spent = 0;
                g.mana_colored = false;
            }
            g.mana_spent += generic + pips.chars().count() as u32; // the pool does not say which mana paid
            g.mana_colored |= pips.chars().any(|c| c != 'C'); // a {C} pip is colourless mana
        }
        return Ok(Paid(ok));
    }
    if !g.spent_keep {
        crate::engine::cast::clear_mana_record(g);
    }
    crate::engine::reserve::float_first(g, p, generic, pips, convoke)?;
    let u = mana_units(g, p, convoke);
    // while more of a plan is still to be paid, the sources are picked so that it can be (`engine::reserve`)
    let held = crate::engine::reserve::choose(g, p, &u, generic, pips, convoke);
    let (used, col, keep) = match held {
        Some(x) => (x.used, x.col, x.keep),
        None => {
            let Some((used, col)) = plan_pay(g, &u, generic, pips) else { return Ok(Paid(false)) };
            (used, col, vec![])
        }
    };
    for (i, w) in u.iter().enumerate() {
        if used[i] > 0 {
            spend_unit(g, p, *w, used[i], &col[i])?;
            let keep = keep.get(i).copied().unwrap_or(Colors::NONE);
            for (key, n) in leftover_floats(g, p, &u, &used, i, &col[i], keep) {
                g.player_mut(p).mana.add_key(key, n);
            }
        }
    }
    Ok(Paid(true))
}

/// The mana a land or permanent made beyond what the payment used stays in the pool, as in the rules: Gaea's Cradle
/// tapped for four paid one {G} of Sisay's {W}{U}{B}{R}{G} and the other three were lost, so a line that was
/// affordable stopped after its first step. It empties as the step ends (rule 500.4). One colour floats as that
/// colour, none as {C}, several as any; mana of a restricted source keeps its restriction (Mishra's Workshop's
/// {C}{C} after a one-mana artifact still pays only for artifact spells). A source of several mana floats what it could
/// really make: a Lotus tapped for {U}{U}{U} floats blue, a Karoo that paid its {B} floats the {G} (`leftover_groups`).
/// `keep`: the colours a later cost of the same plan needs from this source, chosen for the leftover where the source
/// leaves a choice
pub(crate) fn leftover_floats(
    g: &Game,
    p: PlayerId,
    u: &[Unit],
    used: &[u32],
    i: usize,
    pips: &str,
    keep: Colors,
) -> Vec<(Key, u32)> {
    let w = &u[i];
    let on_demand = matches!(w.src, Source::Perm(m) if crate::impls::t6_mana::mana_on_demand(g, m));
    if used[i] == 0
        || used[i] >= w.amt
        || !matches!(
            w.src,
            Source::Land(_) | Source::RestrLand(_) | Source::Perm(_) | Source::Priest(..) | Source::Treasure
        )
        || on_demand
    {
        return vec![];
    }
    let restr = source_restr(g, w.src);
    // how much of each colour the player still has from the other units: a Lotus's free choice keeps the scarcer colour
    let elsewhere = |c: char| -> u32 {
        let n = (0..u.len()).filter(|&j| j != i && u[j].cols.has(c)).map(|j| u[j].amt - used[j].min(u[j].amt)).sum();
        // (a colour the plan needs later counts as the scarcest: the one colour of a Lotus is chosen for it, and a
        // Karoo's generic mana takes its other colour)
        match keep {
            k if k.is_empty() || k.has(c) => n,
            _ => n + 10_000,
        }
    };
    // Mana of any colour in a colourless-identity deck has an empty colour set (the identity is empty), but it is not
    // {C}: a Lotus's two leftover mana float as `Kind::Any`, which pays no {C} pip. Real {C} (`makes_colourless`) floats as {C}.
    let any_colour =
        g.player(p).ident.is_empty() && w.cols.is_empty() && !crate::impls::colourless::makes_colourless(g, w);
    leftover_groups(w, used[i], pips, elsewhere)
        .into_iter()
        .map(|(cols, n)| {
            let kind = if any_colour && cols.is_empty() { Kind::Any } else { Kind::of_leftover(cols) };
            (Key { restr, kind, keep: Keep::Step }, n)
        })
        .collect()
}

/// What unit `w` has left once `n` of its mana paid the coloured `pips` and generic mana, as groups of mana each
/// of which can make `Colors` (a group of one colour is that colour; several colours, any of them): for a unit
/// of several mana only what it could make. `elsewhere(c)`: how much mana of colour `c` the player has from other
/// units, to choose among colours the payment left open.
fn leftover_groups(w: &Unit, n: u32, pips: &str, elsewhere: impl Fn(char) -> u32) -> Vec<(Colors, u32)> {
    let left = w.amt.saturating_sub(n);
    if left == 0 {
        return vec![];
    }
    let one = |c: char| Colors::from_letters(&c.to_string());
    match w.shape {
        Shape::Free => vec![(w.cols, left)],
        // the own ability's mana left over (a colourless one, or its colour); Leyline's one mana has none
        Shape::Alt(a) => {
            if alt_uses_own(a, n, pips) {
                vec![(a, left)]
            } else {
                vec![]
            }
        }
        // the granted {C}{C} (only {C} pips paid), else what its own ability has left
        Shape::OrC { each } => {
            if !pips.is_empty() && pips.chars().all(|c| c == 'C') {
                vec![(Colors::NONE, left)]
            } else if each {
                leftover_groups(&Unit { shape: Shape::Each, ..*w }, n, pips, elsewhere)
            } else {
                vec![(w.cols, left)]
            }
        }
        Shape::One => {
            // the colour it was tapped for: the colour of the pips it paid, else the scarcest the player has elsewhere
            let c = pips
                .chars()
                .next()
                .filter(|&c| c != 'C')
                .or_else(|| WUBRG.iter().copied().filter(|&c| w.cols.has(c)).min_by_key(|&c| elsewhere(c)));
            vec![(c.map_or(Colors::NONE, one), left)]
        }
        Shape::Each => {
            let sets = w.sets();
            let mut spare = w.amt - sets * w.cols.count(); // mana beyond whole sets: any of the colours
            let mut rem: Vec<(char, u32)> =
                WUBRG.iter().copied().filter(|&c| w.cols.has(c)).map(|c| (c, sets)).collect();
            for pip in pips.chars() {
                if let Some(r) = rem.iter_mut().find(|r| r.0 == pip && r.1 > 0) {
                    r.1 -= 1;
                } else {
                    spare = spare.saturating_sub(1); // a pip past its colour's set was paid by a spare mana
                }
            }
            // generic mana took the spare first, then colours the player has most of elsewhere
            let mut generic = n.saturating_sub(pips.chars().count() as u32);
            let took = generic.min(spare);
            spare -= took;
            generic -= took;
            while generic > 0 {
                let Some(r) = rem.iter_mut().filter(|r| r.1 > 0).max_by_key(|r| elsewhere(r.0)) else { break };
                r.1 -= 1;
                generic -= 1;
            }
            let mut out: Vec<(Colors, u32)> = rem.into_iter().filter(|r| r.1 > 0).map(|r| (one(r.0), r.1)).collect();
            if spare > 0 {
                out.push((w.cols, spare));
            }
            out
        }
    }
}

/// The units left once a payment `plan_pay` planned is made (for a look ahead; `pay` floats the same mana): a unit it
/// did not touch stays as it is, one it used keeps what it could still make (`leftover_groups`).
fn units_left(u: &[Unit], used: &[u32], col: &[String]) -> Vec<Unit> {
    let mut v = Vec::with_capacity(u.len());
    for (i, w) in u.iter().enumerate() {
        if used[i] == 0 {
            v.push(*w);
            continue;
        }
        let elsewhere = |c: char| -> u32 {
            (0..u.len()).filter(|&j| j != i && u[j].cols.has(c)).map(|j| u[j].amt - used[j].min(u[j].amt)).sum()
        };
        for (cols, amt) in leftover_groups(w, used[i], &col[i], elsewhere) {
            v.push(Unit { src: w.src, cols, amt, shape: Shape::Free, convoke: false });
        }
    }
    v
}

/// the restriction on the mana a land or permanent makes by its own ability (none for a land under Blood Moon: a
/// plain Mountain)
fn source_restr(g: &Game, src: Source) -> Restr {
    match src {
        Source::Land(l) if !moon_land(g, l) => g.db.get(g.perm(l).card()).mana_restr,
        Source::RestrLand(l) => {
            crate::impls::colourless::restricted_cc(&g.db.get(g.perm(l).card()).name).map_or(Restr::None, |(r, _)| r)
        }
        Source::Perm(m) => mana_card(g, m).map_or(Restr::None, |c| g.db.get(c).mana_restr),
        _ => Restr::None,
    }
}

/// Cavern of Souls' and Delighted Halfling's rider: their coloured mana (made only for the spell it may pay for)
/// makes that spell uncounterable (`Game::unc_cast`, read by `stack::counterable`)
fn mana_rider(g: &mut Game, src: Source, w: Unit) {
    let cd = match src {
        Source::Land(l) if !moon_land(g, l) => Some(g.perm(l).card()),
        Source::Perm(m) => mana_card(g, m),
        _ => None,
    };
    if let Some(cd) = cd
        && g.db.get(cd).mana_rider == Rider::Uncounterable
        && !w.cols.is_empty()
        && let Some(c) = g.pay_for
    {
        g.unc_cast = Some((c, g.turn_stamp()));
    }
}

/// the lands whose `on_tap_land` is a triggered ability ("whenever this becomes tapped"), not a cost of their own mana
/// ability: it happens whichever ability tapped the land, Emrakul's granted one included
const TAP_TRIGGER_LANDS: [&str; 2] = ["City of Brass", "Forbidden Orchard"];

/// did a payment of n mana of unit w (coloured pips `col`) from land l use Emrakul's granted {C}{C}, not the land's own
/// ability: the unit is the grant alone (colourless, the land's own mana replaced), the {C}{C} side of an `Alt` unit, or an
/// `OrC` unit paid with {C} pips or generic mana only
fn granted_use(g: &Game, l: PermId, w: Unit, n: u32, col: &str) -> bool {
    if !exigent_grant(g, l) {
        return false;
    }
    match w.shape {
        Shape::Free => w.cols.is_empty() && w.amt <= 2,
        Shape::Alt(a) => a.is_empty() && alt_uses_own(a, n, col),
        Shape::OrC { .. } => n >= 2 && col.chars().all(|c| c == 'C'),
        _ => false,
    }
}

/// Use unit w for n mana; col: the coloured pips it paid for (painlands hurt only then). Taps or sacrifices the
/// source and runs its side effects: Treasures, floating mana, on-tap triggers, pain. Python's `spend_unit`.
pub fn spend_unit(g: &mut Game, p: PlayerId, w: Unit, n: u32, col: &str) -> Res {
    if w.convoke {
        // no mana is spent and no mana ability used; the creature becomes tapped
        if let Source::Perm(m) = w.src {
            g.perm_mut(m).tapped = true;
            crate::impls::t0_captain::became_tapped(g, m);
            crate::impls::t3_marwyn::on_tapped(g, m)?;
        }
        return Ok(());
    }
    g.mana_spent += n; // the record of mana spent on the spell being paid for
    // Emrakul's granted {C}{C} is colourless mana even from a land whose own ability makes coloured mana (Void Mirror)
    let grant_paid = matches!(w.src, Source::Land(l) if granted_use(g, l, w, n, col));
    // (a unit with no colours that stands for "any colour" in a colourless-identity deck is coloured mana: E3a)
    g.mana_colored |=
        (!w.cols.is_empty() && col != "C" || !crate::impls::colourless::makes_colourless(g, &w)) && !grant_paid;
    crate::t6stats::flow_spent(g, p, n); // --- ai-flow
    crate::holdstats::spent(g, p, n);
    if w.src == Source::Treasure {
        g.treasure_paid += 1;
    }
    // what tapping or sacrificing the source sets off can pay costs and cast spells of its own (Trail of Crumbs off a
    // sacrificed Food): this spell's record of what was spent stays as it is
    let record = (g.mana_spent, g.mana_colored, g.pool_colored, g.treasure_paid, g.spent_keep, g.pay_for);
    let used = use_source(g, p, w, n, col, grant_paid);
    (g.mana_spent, g.mana_colored, g.pool_colored, g.treasure_paid, g.spent_keep, g.pay_for) = record;
    used
}

/// what using unit w does to its source (`spend_unit`)
fn use_source(g: &mut Game, p: PlayerId, w: Unit, n: u32, col: &str, grant_paid: bool) -> Res {
    match w.src {
        Source::Treasure => {
            let st = g.turn_stamp();
            let pl = g.player_mut(p);
            // a trigger during the payment (Gilded Goose's Food sacrificed: Trail of Crumbs pays {1}) may have spent
            // the Treasure this plan counted on: Python's count goes negative, an unsigned one stays at 0
            pl.treasures = pl.treasures.saturating_sub(1);
            pl.left_turn = Some(st);
            if !g.hooks.is_empty() {
                hooks::fire_trigger(
                    g,
                    Event::Sacrifice,
                    Call::Sacrifice { p, what: crate::hooks::Sacrificed::Token("Treasure") },
                )?;
            }
        }
        Source::Pool(k) => g.player_mut(p).mana.take(k, n),
        Source::SacLand(l) => {
            if g.player(p).lands.contains(&l) {
                crate::glog!(g, "    {} sacrifices {} for {{B}} (Rain of Filth)", g.player(p).name, g.perm(l).name);
                crate::impls::lands::sac_land(g, p, l)?;
            }
        }
        Source::Scion(_) | Source::HandCard(_) | Source::Quirion(..) | Source::Symbiote(..) => {
            cardcode::special_unit_paid(g, p, w)?
        }
        Source::Land(l) | Source::RestrLand(l) => {
            // Emrakul's granted {T}: Add {C}{C} has none of the land's printed costs (Mana Confluence's life, Gemstone
            // Mine's counter) or rider (Cavern of Souls: only its own coloured mana makes the spell uncounterable); what
            // triggers when it becomes tapped still does (City of Brass, Forbidden Orchard)
            let granted = grant_paid;
            if !granted {
                mana_rider(g, w.src, w);
            }
            g.perm_mut(l).tapped = true;
            if let Some((_, m, _)) =
                g.animated.iter().copied().find(|&(q, m, land)| q == p && land == l && g.perm(m).on_bf)
            {
                g.perm_mut(m).tapped = true;
            }
            g.tap_cols = Colors::from_letters(col);
            if !moon_land(g, l) && (!granted || TAP_TRIGGER_LANDS.contains(&&*g.db.get(g.perm(l).card()).name)) {
                cardcode::on_tap_land(g, p, l, n)?;
            }
            let t = &g.db.get(g.perm(l).card()).tags;
            let plain = moon_land(g, l); // Blood Moon: no Tomb damage, no pain
            // Leyline's one mana of any colour from Ancient Tomb deals no damage (`Shape::Alt`)
            let own = !matches!(w.shape, Shape::Alt(a) if !alt_uses_own(a, n, col));
            let (tomb, pain) =
                (!plain && own && t.has(Tag::Tomb) && !exigent_grant(g, l), !plain && t.has(Tag::Pain) && !granted);
            if tomb {
                lose_life(g, p, 2, Some(p), "other", Some(true))?; // Ancient Tomb deals 2 damage to you
            }
            if col.chars().any(|c| c != 'C') && pain {
                lose_life(g, p, 1, Some(p), "other", Some(true))?; // painlands
            }
        }
        Source::Perm(m) | Source::Priest(m, _) => {
            mana_rider(g, w.src, w);
            g.perm_mut(m).tapped = true;
            crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
            crate::impls::t3_marwyn::on_tapped(g, m)?; // --- Tier 3 (marwyn): Dionus, Legolas
            g.tap_cols = Colors::from_letters(col);
            cardcode::on_tap_perm(g, p, m, n)?;
            if !g.hooks.is_empty() {
                for (src, imp) in hooks::hooked(g, Event::ManaTapped) {
                    (imp.mana_tapped.unwrap())(g, src, p, m, n)?;
                }
            }
            if col.chars().any(|c| c != 'C') && mana_card(g, m).is_some_and(|c| g.db.get(c).tag(Tag::Pain)) {
                lose_life(g, p, 1, Some(p), "other", Some(true))?; // Talismans
            }
            if let Source::Priest(_, s) = w.src {
                crate::impls::mikaeus_cards::priest_sacrifice(g, p, s)?; // the artifact is part of the cost
            }
        }
    }
    Ok(())
}

pub fn total_mana(g: &Game, p: PlayerId, convoke: bool) -> u32 {
    mana_units(g, p, convoke).iter().map(|w| w.amt).sum()
}

/// life a cast of c paid for Phyrexian symbols, given the pips it paid with mana (cost_of)
pub fn phyrexian_life(g: &Game, p: PlayerId, c: CardId, pips: &str) -> i32 {
    let d = g.db.get(c);
    let mut seen = vec![];
    let mut life = 0;
    let phys = crate::impls::krrik::life_pips(g, p, c); // K'rrik: every {B} of a black spell too
    for col in phys.chars() {
        if seen.contains(&col) {
            continue;
        }
        seen.push(col);
        let phy = phys.chars().filter(|&x| x == col).count() as i32;
        let printed = d.pips.chars().filter(|&x| x == col).count() as i32;
        let paid = pips.chars().filter(|&x| x == col).count() as i32;
        life += 2 * phy.min((printed - paid).max(0));
    }
    life
}

/// The AI pays 2 life for a Phyrexian symbol only while its life is above this total before that payment, so at 11 it
/// pays and ends at 9 (PROVISIONAL: it names the 10 the loop always used).
pub const PHYREXIAN_LIFE_FLOOR: i32 = 10;

/// CR 119.4 and 119.8: p can pay n life as a cost when its life total can change and is at least n; 0 life is always
/// payable.
pub fn can_pay_life(g: &Game, p: PlayerId, n: i32) -> bool {
    n <= 0 || (!g.player(p).life_locked && g.player(p).life >= n)
}

/// The AI's rule for Phyrexian symbols (CR 107.4f): each symbol of `phy` that its colour in `pips` can't pay (`can`, asked
/// with the generic part `gn` and the pips left) is dropped from `pips` and paid with 2 life, while p's life, less
/// the life paid so far, is above `PHYREXIAN_LIFE_FLOOR` before that payment (Python checked the starting life for every
/// pip, so three pips at 12 life went to 6) and its life total can change. Returns the life to pay; the caller pays it with the mana.
pub fn phyrexian_split(
    g: &Game,
    p: PlayerId,
    gn: u32,
    pips: &mut String,
    phy: &str,
    can: impl Fn(u32, &str) -> bool,
) -> i32 {
    let life = g.player(p).life;
    let mut paid_life = 0;
    for col in phy.chars() {
        // {B/P}: 2 life instead of its colour (paid by the caster), when the mana isn't there
        if life - paid_life > PHYREXIAN_LIFE_FLOOR
            && can_pay_life(g, p, paid_life + 2)
            && pips.contains(col)
            && !can(gn, pips)
        {
            *pips = pips.replacen(col, "", 1);
            paid_life += 2;
        }
    }
    paid_life
}

/// The mana and life of an activated ability's or another cost's Phyrexian symbols (not a spell's: those are priced by
/// `cost_of` and paid by the cast): `gn` generic and `pips`, whose Phyrexian symbols are `phy` (their colours). The mana
/// is paid first and the life after it, so a payment that fails costs no life (CR 601.2h, 602.2b). An AI seat pays the
/// colour when it can and 2 life for each symbol it can't pay (`phyrexian_split`, Treasures and Priest sacrifices counted
/// as mana, convoke not); a person is asked ("mana or life", `human::mana::pay_phyrexian_ask`). Some(life paid), or None
/// when nothing was paid.
pub fn pay_phyrexian(g: &mut Game, p: PlayerId, gn: u32, pips: &str, phy: &str, what: &str) -> Res<Option<i32>> {
    if crate::human::is_human(g, p) {
        return crate::human::mana::pay_phyrexian_ask(g, p, gn, pips, phy, what);
    }
    let mut left = pips.to_string();
    let life = phyrexian_split(g, p, gn, &mut left, phy, |gn, pips| can_pay(g, p, gn, pips, false));
    if !can_pay(g, p, gn, &left, false) || !pay(g, p, gn, &left, false)?.ok() {
        return Ok(None);
    }
    if life > 0 {
        lose_life(g, p, life, Some(p), "life", None)?;
    }
    Ok(Some(life))
}

/// Can p pay `gn` generic and `pips` with `phy` symbols paid with colour or 2 life (`pay_phyrexian` would pay)?
pub fn can_pay_phyrexian(g: &Game, p: PlayerId, gn: u32, pips: &str, phy: &str) -> bool {
    if crate::human::is_human(g, p) {
        return !crate::human::mana::phyrexian_ways_cost(g, p, gn, pips, phy, None).is_empty();
    }
    let mut left = pips.to_string();
    phyrexian_split(g, p, gn, &mut left, phy, |gn, pips| can_pay(g, p, gn, pips, false));
    can_pay(g, p, gn, &left, false)
}

/// what card c costs p now: (generic, coloured pips). Python's `cost_of`: `cost_of_x` at x = 0, except a card whose X the
/// AI picks itself when it prices the cast (`CardImpl::auto_x`: Hangarback Walker, Chalice of the Void, {X}{X}): that card
/// is priced at that X, so what `cost_of` says is what the cast pays. A card without a usable X on an AI seat gets 99
/// more generic mana (uncastable) unless its cost is the same whatever X is (Tamiyo's emblem, `x_free`). A person's seat
/// is priced at x = 0: practice mode asks for X and charges it as it is cast (`human::cast_inner`).
pub fn cost_of(g: &Game, p: PlayerId, c: CardId) -> Cost {
    let xcount = g.db.get(c).xcount;
    if xcount > 0 && !crate::human::is_human(g, p) {
        // (one field read for every other card; the slot is looked up only for an {X} card)
        match cardcode::auto_x(g, p, c) {
            Some(Some(x)) => return cost_of_x(g, p, c, x.max(0).saturating_mul(xcount as i32)),
            Some(None) if !x_free(g, p, c) => {
                let cost = cost_of_x(g, p, c, 0);
                // (a marker that the card can't be cast, not an addition a reduction could take some of)
                return Cost::new(cost.generic().saturating_add(99), cost.pips().to_string());
            }
            _ => {}
        }
    }
    cost_of_x(g, p, c, 0)
}

/// does the cast of c cost the same whatever X is (Tamiyo's emblem from the hand, Dracogenesis: no mana cost)? Its X is
/// then 0 (107.3b). A price that reducers brought down to nothing at one X is not this: it differs at a large X. Probed
/// the way `brain::max_x` probes it
pub fn x_free(g: &Game, p: PlayerId, c: CardId) -> bool {
    cost_of_x(g, p, c, 0) == cost_of_x(g, p, c, 1 << 16)
}

/// what card c costs p now when cast with X = x: the printed cost with x added to the generic part, then every
/// reduction, tax, floor and minimum `cost_of` applies, in the same order (a generic reducer such as Jet Medallion
/// takes its {1} off the generic part that includes X, and off a tax; every increase and reduction is summed and the
/// generic cost floored at 0 once, see `cost_of_base`). The Trinisphere minimum comes after every reduction and tax and counts every symbol (rule 601.2f); delve, a way of
/// paying, and the choices to pay life for a Phyrexian or K'rrik {B} come after it. `cost_of` is this at x = 0 (for a
/// card whose own code picks X, see there). Never reads `CardImpl::auto_x`: it is the price at the X it is given.
/// K'rrik's life payment stays with `phyrexian_life`.
///
/// x is added to the generic part exactly once, whatever the card. A card without {X} must be given x = 0 (`cost_of`
/// does), and a card with several {X} symbols needs the caller to pass x times the symbol count. A negative x counts
/// as 0. The arithmetic is done in i64, so any i32 x is safe; the result is the true generic cost, saturating at
/// `u32::MAX`.
pub fn cost_of_x(g: &Game, p: PlayerId, c: CardId, x: i32) -> Cost {
    cost_of_with(g, p, c, x, &g.db.get(c).pips)
}

/// `cost_of_x` for a cast whose coloured part is not the printed one: an alternative cost (harmonize's {X}{G}{G}{G}{G}) or
/// the printed cost with symbols added (strive's {R} for each target beyond the first). The base generic part is still the
/// printed `generic`, so any difference from it (strive's {2} per extra target, an alternative cost's own generic) must
/// be passed in x. Every step that reads the cost's symbols works on `pips`, not the printed ones: the Trinisphere
/// minimum counts them, Opposition Agent, hybrid and Morophon see them, and so do the Phyrexian and K'rrik choices (those
/// two look at the printed card's own Phyrexian symbols, `d.phyrexian`, and at its black pips in the string).
pub fn cost_of_with(g: &Game, p: PlayerId, c: CardId, x: i32, pips: &str) -> Cost {
    let hybrid = &g.db.get(c).hybrid;
    if !hybrid.is_empty() && hybrid.contains('2') {
        return crate::engine::hybrid::mono_cost(g, p, c, x, pips); // {2/W}: the {2} is chosen first (engine::hybrid)
    }
    cost_of_base(g, p, c, x, pips)
}

/// `cost_of_with` for the printed symbols as they stand: the pipeline itself (`engine::hybrid::mono_cost` runs it once per
/// choice of {2} for a card with {2/X} symbols).
///
/// Rule 601.2f: the total cost is the mana cost or an alternative cost, plus every increase (the commander tax, Disruptor
/// Flute's {3}, Thalia-style taxes), minus every reduction, never below {0}; only then do effects such as Trinisphere's
/// minimum apply. So the pipeline picks one base (Tamiyo's emblem, Dracogenesis and spectacle are alternative costs of
/// {0}, {0} and {R}; otherwise the printed generic part plus X), sums every increase and reduction of the generic part
/// into ONE signed running total with no floor between steps, and floors that once at 0. A reduction larger than the
/// generic part therefore takes from the commander tax and from Disruptor Flute's {3} as from any generic mana.
///
/// Temporary shadow probe: with the environment variable `PRICE_SHADOW=1` every call also runs `cost_of_base_legacy`
/// (the previous body, which floored at 0 after each step) and prints each distinct (deck key, card, old, new) to stderr
/// once per thread, only where the two differ. The coordinator records that table; a later commit deletes the legacy body
/// and this switch. Without the variable the legacy body never runs and the switch costs one cached atomic load.
pub(crate) fn cost_of_base(g: &Game, p: PlayerId, c: CardId, x: i32, pips: &str) -> Cost {
    cost_of_base_probed(g, p, c, x, pips, price_shadow_on())
}

/// `cost_of_base` with the shadow probe switched by `shadow` (the environment switch is read once, so a test passes it
/// here). The probe must not change the game: the legacy body runs FIRST and the colours `hybrid::resolve` records in
/// `Game::hybrid_paid` are put back afterwards, so the real run's hybrid choice is the new body's. Temporary, see
/// `cost_of_base`.
#[doc(hidden)]
pub fn cost_of_base_probed(g: &Game, p: PlayerId, c: CardId, x: i32, pips: &str, shadow: bool) -> Cost {
    let old = shadow.then(|| {
        let kept = g.hybrid_paid.borrow().clone();
        let old = cost_of_base_legacy(g, p, c, x, pips);
        *g.hybrid_paid.borrow_mut() = kept;
        old
    });
    let new = cost_of_pipeline(g, p, c, x, pips, None, false, false);
    if let Some(old) = old
        && new != old
    {
        price_shadow_report(g, p, c, &old, &(new.generic(), new.pips().to_string()));
    }
    new
}

/// what a card cast from the hand under Tamiyo's emblem costs when the cast also has an additional cost of `generic`
/// and `pips` (Twinflame's strive: {2}{R} for each target beyond the first). The emblem's alternative cost is {0}, the
/// additional cost is added to it, and every increase and reduction, the Trinisphere minimum (counting these symbols)
/// and the rest apply as to any cost. Only for a card cast from the hand under Tamiyo's emblem (the caller checks); it prices
/// the emblem's {0} base whatever the card's own cost is.
pub fn cost_of_free_with_extra(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Cost {
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), false, false)
}

/// what a spell cast for an alternative cost of `generic` and `pips` costs p (601.2f): that cost is the base, then every
/// increase and reduction applies (Jet Medallion takes {1} off madness {1}{B}) with the Trinisphere minimum and the
/// rest. The card may be in any zone (a madness card in exile). X is 0; the card's own mana cost is not looked at.
pub fn cost_of_alt(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Cost {
    // a card's own hybrid symbols keep their choice when the cost passed is its mana cost; any other cost names its colours
    let fixed = pips != &*g.db.get(c).pips;
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), true, fixed)
}

/// `cost_of_alt` for a mode that is one way of paying a hybrid cost, with exactly these colours: Vibrance evoked with
/// {R}{R}, whose 3 damage asks what was spent. A cost increase adds generic mana and changes none of them
pub fn cost_of_mode(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Cost {
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), true, true)
}

/// what a spell cast without paying its mana cost still costs p (rule 118.9c, 601.2f): the {0} base with every increase and
/// reduction applied and the Trinisphere minimum (a cost increase such as Grand Arbiter Augustin IV's {1}, Aura of
/// Silence's {2} or Thalia's {1} is paid even for a free cast; Eminence, Urza's Incubator and the like still take theirs off).
/// The card may be in any zone (a card Cosmic Cube cast from the library). X is 0; no additional cost is counted. Only the
/// Cosmic Cube's code calls it (`impls::t45_urdragon::cube_attack`): every other free cast pays nothing, as before
pub fn cost_of_free(g: &Game, p: PlayerId, c: CardId) -> Cost {
    cost_of_pipeline(g, p, c, 0, "", None, true, false)
}

/// `PRICE_SHADOW=1` (read once): compare `cost_of_base` with `cost_of_base_legacy`. Temporary, see `cost_of_base`.
fn price_shadow_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("PRICE_SHADOW").is_ok_and(|v| v == "1"))
}

/// print one `PRICE_SHADOW` line per distinct (deck key or seat index, card, old, new) on this thread. Temporary.
fn price_shadow_report(g: &Game, p: PlayerId, c: CardId, old: &(u32, String), new: &(u32, String)) {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(Default::default());
    }
    let key = g.player(p).key.to_string();
    let who = if key.is_empty() { format!("seat{}", p.0) } else { key };
    let line = format!(
        "PRICE_SHADOW deck={} card={} old=({}, {:?}) new=({}, {:?})",
        who,
        g.db.get(c).name,
        old.0,
        old.1,
        new.0,
        new.1
    );
    if SEEN.with(|s| s.borrow_mut().insert(line.clone())) {
        eprintln!("{line}");
    }
}

/// the pipeline of rule 601.2f (see `cost_of_base`): one base, one signed running total of every increase and reduction
/// of the generic part, one floor at 0, then the Trinisphere minimum, delve, Phyrexian life, K'rrik, Opposition Agent and
/// hybrid, all unchanged
///
/// `extra` is an additional cost (generic, coloured symbols) added to Tamiyo's emblem's {0} base and to nothing else
/// (`cost_of_free_with_extra`); every other caller passes `None`. `free` takes the {0} base whatever the card's zone
/// (`cost_of_free`); every other caller passes `false`
fn cost_of_pipeline(
    g: &Game,
    p: PlayerId,
    c: CardId,
    x: i32,
    pips: &str,
    extra: Option<(i64, &str)>,
    free: bool,
    fixed: bool,
) -> Cost {
    let d = g.db.get(c);
    let pl = g.player(p);
    let t = &d.tags;
    // 1. the mana cost or an alternative cost (601.2b)
    let (mut gn, mut pips): (i64, String) = if free || (pl.emblems.contains(&"tamiyo") && pl.hand.contains(&c)) {
        // Tamiyo's emblem: cast without paying its mana cost (an additional cost is still paid, 118.9d)
        extra.map_or((0, String::new()), |(n, s)| (n, s.to_string()))
    } else if pl.miracle.is_some() && crate::impls::partials::miracle_free(g, p, c) {
        // Molecule Man's miracle {0} (the cast window of the revealed card): an alternative cost; taxes still apply
        (0, String::new())
    } else if crate::impls::t45_urdragon::free_dragon(g, p, c) {
        (0, String::new()) // --- Tiers 4/5 (urdragon): Dracogenesis: no mana cost (the commander tax is still paid)
    } else if t.has(Tag::Spectacle) && pl.hit_turn == pl.turns as i32 {
        // spectacle's cost (X is not added, as before). Moving this base before the card's own reductions is equivalent to
        // the old order only because no spectacle card has PerCreature, Eris or Dawning (only Light Up the Stage has spectacle)
        (0, "R".into())
    } else {
        (d.generic as i64 + x.max(0) as i64, pips.to_string())
    };
    // 2. every increase (+) and reduction (-) of the generic part, summed with no floor between them (601.2f)
    let mut delta: i64 = 0;
    if t.has(Tag::PerCreature) {
        // Blasphemous Act, Vanquish the Horde
        let n = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter())
            .filter(|&&m| g.is_creature(m) && !g.perm(m).phased)
            .count() as i64;
        delta -= n;
    }
    if t.has(Tag::Eris) {
        // -2 per distinct mana value among instants and sorceries in the graveyard
        let mut mvs: Vec<u32> =
            pl.gy.iter().map(|&x| g.db.get(x)).filter(|x| x.instant || x.sorcery).map(|x| x.cmc).collect();
        mvs.sort();
        mvs.dedup();
        delta -= 2 * mvs.len() as i64;
    }
    if t.has(Tag::Dawning) {
        delta -= pl.gy.iter().filter(|&&x| g.db.get(x).instant || g.db.get(x).sorcery).count() as i64;
    }
    let off = crate::impls::t45_urdragon::morophon_pips(g, p, c, &mut pips); // --- Tiers 4/5 (urdragon): Morophon
    delta += crate::impls::t45_urdragon::eminence(g, p, c) as i64; // --- Tiers 4/5 (urdragon): The Ur-Dragon's eminence
    delta += crate::dsl::cost_delta(g, p, c) as i64; // Medallions, The Fire Crystal, compiled taxes and reductions
    delta += crate::impls::t0_stella::kaza_delta(g, p, c) as i64; // Kaza, Roil Chaser
    if !g.hooks.is_empty() {
        delta += hooks::total_cost(g, p, c) as i64;
        if crate::impls::blue_cards::defiler_discount(g, p, c) {
            pips = pips.replacen('U', "", 1); // Defiler of Dreams: pay 2 life for {U} less
        }
    }
    // a card's own reduction (Draco's domain, Emry's affinity, Shadow of Mortality...); delve is a way of paying the total,
    // not a reduction of it (702.66a), so it comes after the minimum
    let delve = crate::impls::partials::is_delve_card(&d.name);
    if !delve {
        delta += cardcode::self_cost(g, p, c) as i64;
    }
    if crate::engine::values::stopped(g, &d.name) {
        delta += 3; // Disruptor Flute tax
    }
    if pl.is_commander(c) && !pl.hand.contains(&c) && &*d.name != "Liesa, Shroud of Dusk" {
        delta += pl.tax_of(c) as i64; // no tax from hand
    }
    // 3. the one floor
    // (the sum itself is kept: a reduction with nothing left to take covers that much of a cost added later)
    let mut raw = gn.saturating_add(delta);
    gn = raw.max(0);
    // 4. after the floor: Trinisphere's minimum, delve, Phyrexian life, K'rrik, Opposition Agent, hybrid (as before)
    let mut min = 0;
    if !g.hooks.is_empty() {
        // Trinisphere: the minimum applies to the total cost, every symbol counted (the pips a player may later pay with
        // life are part of it), after every reduction and tax (601.2f)
        let floor = hooks::max_min_cost(g, p, c);
        min = to_u32(floor as i64);
        gn = gn.max(floor as i64 - pips.chars().count() as i64);
    }
    if delve {
        // (delve pays the total, the minimum included: what is left of it is the total from here on)
        raw = gn + cardcode::self_cost(g, p, c) as i64;
        gn = raw.max(0);
        min = 0;
    }
    let symbols = pips.chars().count();
    // Paying life for a coloured pip is decided against the generic cost as it now stands, after every reduction and tax
    // above (a reducer such as Jet Medallion may make the mana enough, so no life is paid) and before Opposition Agent
    phyrexian_split(g, p, to_u32(gn), &mut pips, &d.phyrexian, |gn, pips| {
        can_pay_spell(g, p, c, &Cost::new(gn, pips.to_string()), false)
    });
    // K'rrik: 2 life for a {B}. Not for an alternative cost (`cost_of_alt`: flashback, escape, madness): `phyrexian_life` counts
    // K'rrik's life against the card's printed mana-cost pips, so a pip dropped from another cost would be paid for nothing
    if !(free && extra.is_some()) {
        crate::impls::krrik::drop_black(g, p, c, &mut pips, |pips| {
            can_pay_spell(g, p, c, &Cost::new(to_u32(gn), pips.to_string()), false)
        });
    }
    let life = (symbols - pips.chars().count()) as u32;
    let mut any = 0;
    // "mana of any type" lasts as long as the permission it came with (a card taken, or one playable for a while)
    let typed = pl.any_type_ids.contains(&c) && (pl.agent_ids.contains(&c) || pl.impulse_long.iter().any(|x| x.0 == c));
    if typed || pl.agent_ids.contains(&c) {
        // Opposition Agent and the like: spend mana as though it were mana of any colour (a pip turned into generic
        // keeps the total the same, so the minimum above is unaffected). A {C} is no colour: only "mana of any type"
        let off = |x: char| !pl.ident.has(x) && (x != 'C' || typed);
        any = pips.chars().filter(|&x| off(x)).count() as u32;
        if any > 0 {
            gn += any as i64;
            pips.retain(|x| !off(x));
        }
    }
    if !fixed {
        crate::engine::hybrid::resolve(g, p, c, to_u32(gn), &mut pips); // {G/W}: the other colour when the first can't be paid
    }
    Cost::parted(raw, any, pips, min, life, off)
}

/// The body `cost_of_base` had before the 601.2f restructure, verbatim: every step floored the generic part at 0 before the
/// next (so a reduction larger than the generic part was lost before the commander tax or Disruptor Flute was added).
/// Kept only for the `PRICE_SHADOW=1` probe (see `cost_of_base`); a later commit deletes it and the switch.
fn cost_of_base_legacy(g: &Game, p: PlayerId, c: CardId, x: i32, pips: &str) -> (u32, String) {
    let d = g.db.get(c);
    let pl = g.player(p);
    let t = &d.tags;
    let mut gn = d.generic as i64 + x.max(0) as i64;
    let mut pips: String = pips.to_string();
    if t.has(Tag::PerCreature) {
        // Blasphemous Act, Vanquish the Horde
        let n = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter())
            .filter(|&&m| g.is_creature(m) && !g.perm(m).phased)
            .count() as i64;
        gn = (gn - n).max(0);
    }
    if t.has(Tag::Eris) {
        // -2 per distinct mana value among instants and sorceries in the graveyard
        let mut mvs: Vec<u32> =
            pl.gy.iter().map(|&x| g.db.get(x)).filter(|x| x.instant || x.sorcery).map(|x| x.cmc).collect();
        mvs.sort();
        mvs.dedup();
        gn = (gn - 2 * mvs.len() as i64).max(0);
    }
    if t.has(Tag::Dawning) {
        gn = (gn - pl.gy.iter().filter(|&&x| g.db.get(x).instant || g.db.get(x).sorcery).count() as i64).max(0);
    }
    if t.has(Tag::Spectacle) && pl.hit_turn == pl.turns as i32 {
        gn = 0;
        pips = "R".into();
    }
    crate::impls::t45_urdragon::morophon_pips(g, p, c, &mut pips); // --- Tiers 4/5 (urdragon): Morophon
    gn += crate::impls::t45_urdragon::eminence(g, p, c) as i64; // --- Tiers 4/5 (urdragon): The Ur-Dragon's eminence
    gn = (gn + crate::dsl::cost_delta(g, p, c) as i64).max(0);
    gn = (gn + crate::impls::t0_stella::kaza_delta(g, p, c) as i64).max(0); // Kaza, Roil Chaser
    if !g.hooks.is_empty() {
        gn = (gn + hooks::total_cost(g, p, c) as i64).max(0);
        if crate::impls::blue_cards::defiler_discount(g, p, c) {
            pips = pips.replacen('U', "", 1); // Defiler of Dreams: pay 2 life for {U} less
        }
    }
    // a card's own reduction (Draco's domain, Emry's affinity, Shadow of Mortality...) comes before the minimum; delve is a way
    // of paying the total, not a reduction of it (702.66a), so it comes after the minimum
    let delve = crate::impls::partials::is_delve_card(&d.name);
    if !delve {
        gn = (gn + cardcode::self_cost(g, p, c) as i64).max(0);
    }
    if pl.emblems.contains(&"tamiyo") && pl.hand.contains(&c) {
        return (0, String::new());
    }
    if crate::impls::t45_urdragon::free_dragon(g, p, c) {
        // --- Tiers 4/5 (urdragon): Dracogenesis: no mana cost (the commander tax below is still paid)
        gn = 0;
        pips.clear();
    }
    if crate::engine::values::stopped(g, &d.name) {
        gn += 3; // Disruptor Flute tax
    }
    if pl.is_commander(c) && !pl.hand.contains(&c) && &*d.name != "Liesa, Shroud of Dusk" {
        gn += pl.tax_of(c) as i64; // no tax from hand
    }
    if !g.hooks.is_empty() {
        // Trinisphere: the minimum applies to the total cost, every symbol counted (the pips a player may later pay with
        // life are part of it), after every reduction and tax (601.2f)
        let floor = hooks::max_min_cost(g, p, c);
        gn = gn.max(floor as i64 - pips.chars().count() as i64);
    }
    if delve {
        gn = (gn + cardcode::self_cost(g, p, c) as i64).max(0);
    }
    // Paying life for a coloured pip is decided against the generic cost as it now stands, after every reduction and tax
    // above (a reducer such as Jet Medallion may make the mana enough, so no life is paid) and before Opposition Agent
    let mut paid_life = 0;
    for col in d.phyrexian.chars() {
        // {B/P}: 2 life instead of its colour (paid by the caster), when the mana isn't there. The life check counts the
        // pips already paid with life (Python checked the starting life for every pip, so three pips at 12 life went to 6).
        // The one change since: CR 119.8, no life is paid while the life total can't change (`can_pay_life`), so the
        // PRICE_SHADOW comparison stays about the 601.2f restructure only.
        if pl.life - paid_life > 10
            && can_pay_life(g, p, paid_life + 2)
            && pips.contains(col)
            && !can_pay_spell(g, p, c, &Cost::new(to_u32(gn), pips.clone()), false)
        {
            pips = pips.replacen(col, "", 1);
            paid_life += 2;
        }
    }
    crate::impls::krrik::drop_black(g, p, c, &mut pips, |pips| {
        can_pay_spell(g, p, c, &Cost::new(to_u32(gn), pips.to_string()), false)
    }); // K'rrik: 2 life for a {B}
    if pl.agent_ids.contains(&c) {
        // Opposition Agent: spend mana as though it were mana of any type (a pip turned into generic keeps the total
        // the same, so the minimum above is unaffected)
        let off: String = pips.chars().filter(|&x| !pl.ident.has(x)).collect();
        if !off.is_empty() {
            gn += off.chars().count() as i64;
            pips = pips.chars().filter(|&x| pl.ident.has(x)).collect();
        }
    }
    crate::engine::hybrid::resolve(g, p, c, to_u32(gn), &mut pips); // {G/W}: the other colour when the first can't be paid
    (to_u32(gn), pips)
}

/// a working generic cost as the u32 the callers pay with: 0 below zero, `u32::MAX` above
fn to_u32(gn: i64) -> u32 {
    gn.clamp(0, u32::MAX as i64) as u32
}

/// what casting these cards one after another costs in all: each one's `cost_of` now, with the Damping Sphere's {1} for
/// every spell cast before it in the line priced through the pipeline (see `seq_cost_x`). The AI checks a combo or a
/// sequence against this, not the printed costs
pub fn seq_cost(g: &Game, p: PlayerId, cards: &[CardId]) -> (u32, String) {
    seq_cost_x(g, p, &cards.iter().map(|&c| (c, 0)).collect::<Vec<_>>())
}

/// `seq_cost` with the X each card is cast for (0: `cost_of`, whatever the card's own X choice; above 0: `cost_of_x` with
/// that X, already times the card's {X} symbol count as `cost_of_x` wants it).
///
/// Damping Sphere counts the spells cast this turn, and `cost_of` sees only those already cast. When a Sphere is out,
/// every card after a spell of the line is priced on a copy of the game that has the line's earlier spells in this turn's
/// casts, so the Sphere's tax meets the reducers, floors and the Trinisphere minimum in the engine's own order (the
/// same copy `combos::casts_castable` makes). With no Sphere out nothing is copied.
pub fn seq_cost_x(g: &Game, p: PlayerId, cards: &[(CardId, i32)]) -> (u32, String) {
    let sphere = !g.hooks.is_empty()
        && hooks::hooked(g, Event::Cost)
            .iter()
            .any(|(m, _)| g.perm(*m).cd.is_some_and(|c| &*g.db.get(c).name == "Damping Sphere"));
    let price = |g: &Game, c: CardId, x: i32| if x > 0 { cost_of_x(g, p, c, x) } else { cost_of(g, p, c) };
    let (mut gn, mut pips) = (0, String::new());
    for (i, &(c, x)) in cards.iter().enumerate() {
        let before: Vec<CardId> = cards[..i].iter().map(|&(b, _)| b).filter(|&b| !g.db.get(b).land).collect();
        let cost = if sphere && !before.is_empty() {
            let mut g2 = g.clone();
            let st = g2.turn_stamp();
            let mut done: Vec<CardId> = match &g2.player(p).turn_casts {
                Some((s, cs)) if *s == st => cs.clone(),
                _ => vec![],
            };
            done.extend(before);
            g2.player_mut(p).turn_casts = Some((st, done));
            price(&g2, c, x)
        } else {
            price(g, c, x)
        };
        gn += cost.generic();
        pips.push_str(cost.pips());
    }
    (gn, pips)
}

// --- ai-fix: C: rituals in hand counted as mana
/// The mana ritual `c` adds as it resolves, as the kinds it floats (an amount of each): the colours the card prints. A
/// ritual is an instant or sorcery whose only effect adds mana and that needs no additional cost (Culling the Weak's
/// sacrifice is left out), or one of the hand-written ones: Cabal Ritual ({B}{B}{B}, five with threshold), Rite of Flame
/// (two {R}, plus one for each in a graveyard), Desperate Ritual ({R}{R}{R}). Dark Ritual's mana is black: it pays {B}
/// and generic costs, never {U}. `Kind::Any` is only what a card lets the player choose (none of these does).
pub fn ritual_mana(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<(Kind, u32)>> {
    use crate::dsl::model::{Ability, Num};
    let d = g.db.get(c);
    if d.land || !(d.instant || d.sorcery) {
        return None;
    }
    match &*d.name {
        "Cabal Ritual" => return Some(vec![(Kind::B, if g.player(p).gy.len() >= 7 { 5 } else { 3 })]),
        "Rite of Flame" => {
            let copies = g.players.iter().flat_map(|q| q.gy.iter()).filter(|&&x| &*g.db.get(x).name == "Rite of Flame");
            return Some(vec![(Kind::R, 2 + copies.count() as u32)]);
        }
        "Desperate Ritual" => return Some(vec![(Kind::R, 3)]),
        _ => {}
    }
    if g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return None; // another hand-written spell
    }
    let mut out = None;
    for a in d.abilities.iter() {
        match a {
            Ability::AdditionalCost { .. } => return None,
            Ability::Spell { effects } => {
                if effects.is_empty() || !effects.iter().all(|e| e.kind == "add_mana") {
                    return None;
                }
                let mut v: Vec<(Kind, u32)> = vec![];
                for e in effects {
                    let k = if let Some(Num::Int(k)) = &e.n { *k } else { 0 };
                    if k > 0 {
                        v.extend(Kind::printed(e.color.as_deref(), k as u32));
                    }
                }
                if v.is_empty() {
                    return None;
                }
                out = Some(v);
            }
            _ => {}
        }
    }
    out
}

/// The mana ritual `c` adds as it resolves: (amount, the colours it can pay as). See `ritual_mana`.
pub fn ritual_out(g: &Game, p: PlayerId, c: CardId) -> Option<(u32, Colors)> {
    let v = ritual_mana(g, p, c)?;
    let ident = g.player(p).ident;
    Some((v.iter().map(|x| x.1).sum(), v.iter().fold(Colors::NONE, |a, x| a.union(x.0.cols(ident)))))
}

/// what a ritual nets: the mana it adds less its cost now (0 for a card that is no ritual)
pub fn ritual_net(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let Some((out, _)) = ritual_out(g, p, c) else { return 0 };
    out as i32 - cost_of(g, p, c).total() as i32
}

/// p's mana units once ritual `c` is cast from `u`: its cost paid, its mana added. None: no ritual, or `u` can't pay
/// for it. A source that made more than the cost used keeps the rest (it floats, as `pay` leaves it).
pub fn units_after_ritual(g: &Game, p: PlayerId, c: CardId, u: &[Unit]) -> Option<Vec<Unit>> {
    let made = ritual_mana(g, p, c)?;
    let cost = cost_of(g, p, c);
    let (used, col) = plan_pay(g, u, cost.generic(), cost.pips())?;
    let mut v: Vec<Unit> = units_left(u, &used, &col);
    // each kind floats as that colour (the same units `mana_units` makes of the pool)
    let ident = g.player(p).ident;
    for (kind, k) in made {
        v.extend((0..k).map(|_| Unit::free(Source::float(kind), kind.cols(ident), 1)));
    }
    Some(v)
}

/// the rituals in p's hand that net mana and can be cast now, the biggest net first; never one in `skip` (a piece of
/// the line being paid for, or a card it casts)
pub fn rituals_in_hand(g: &Game, p: PlayerId, skip: &[CardId]) -> Vec<CardId> {
    let mut v: Vec<CardId> = g
        .player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| !skip.contains(&c) && ritual_net(g, p, c) > 0 && crate::engine::cast::castable(g, p, c, "hand"))
        .collect();
    v.sort_by_key(|&c| -ritual_net(g, p, c)); // stable: hand order breaks ties
    v
}

/// can p pay `generic` + `pips` now, casting rituals from its hand first if it must? Each ritual counts once, and only
/// in the order `rituals_in_hand` gives (the one that nets most first). A person's pool is never stretched this way.
pub fn can_pay_with_rituals(g: &Game, p: PlayerId, generic: u32, pips: &str, skip: &[CardId]) -> bool {
    if crate::human::is_human(g, p) {
        return can_pay(g, p, generic, pips, false);
    }
    let mut u = mana_units(g, p, false);
    if plan_pay(g, &u, generic, pips).is_some() {
        return true;
    }
    for c in rituals_in_hand(g, p, skip) {
        if let Some(v) = units_after_ritual(g, p, c, &u) {
            u = v;
            if plan_pay(g, &u, generic, pips).is_some() {
                return true;
            }
        }
    }
    false
}

// --- ai-fix: D
/// p's mana units once card `c` is cast from `u`: its cost paid, and the mana it makes this turn added (a ritual's, or
/// a noncreature rock's: it can tap as it enters; a dork is summoning sick, Chrome Mox's colour is unknown, so neither
/// adds any). None if `u` can't pay for it. A dork adds none even where haste would let it tap (The Fire Crystal, Lightning
/// Greaves): the creature is not on the battlefield yet, so `combat::tap_sick` has nothing to read, and the AI's same-turn
/// "cast a dork, then pay with it" planning stays conservative (it under-counts, never over-counts).
pub fn units_after_cast(g: &Game, p: PlayerId, c: CardId, u: &[Unit]) -> Option<Vec<Unit>> {
    if ritual_out(g, p, c).is_some() {
        return units_after_ritual(g, p, c, u);
    }
    let cost = cost_of(g, p, c);
    let (used, col) = plan_pay(g, u, cost.generic(), cost.pips())?;
    let mut v: Vec<Unit> = units_left(u, &used, &col);
    let d = g.db.get(c);
    if !d.creature
        && let Some(rock) = d.tags.str(Tag::Rock)
    {
        let (a, col) = rock.split_once(':').unwrap_or((rock, "C"));
        let amt: u32 = a.parse().unwrap_or(1);
        let cols = tag_colors(col, g.player(p).ident);
        v.push(Unit {
            src: Source::float(Kind::Any),
            cols,
            amt,
            shape: shape_of(&d.tags, col, cols, amt, amt, true),
            convoke: false,
        });
    }
    Some(v)
}

/// can units `u` pay `generic` + `pips`, with p's rituals in hand cast first if they must (as `can_pay_with_rituals`)?
pub fn units_pay_with_rituals(g: &Game, p: PlayerId, u: &[Unit], generic: u32, pips: &str, skip: &[CardId]) -> bool {
    if plan_pay(g, u, generic, pips).is_some() {
        return true;
    }
    let mut u = u.to_vec();
    for c in rituals_in_hand(g, p, skip) {
        if let Some(v) = units_after_ritual(g, p, c, &u) {
            u = v;
            if plan_pay(g, &u, generic, pips).is_some() {
                return true;
            }
        }
    }
    false
}

/// The one colour p picks for "add N mana of any one color" (Carpet of Flowers, The Aetherspark): all N mana are that
/// colour, never split. The colour of p's identity that makes the most cards in hand (and its commander) payable that
/// can't be paid now, then the one the unpayable cards ask for most, then the first colour of the identity. A colourless
/// identity makes {C}. This is the AI's choice; a person's seat goes through `pick_one_colour`, which asks.
pub fn choose_one_colour(g: &Game, p: PlayerId, n: u32) -> Kind {
    let ident = g.player(p).ident;
    if ident.is_empty() {
        return Kind::C;
    }
    let u = mana_units(g, p, false);
    let pl = g.player(p);
    let cards: Vec<CardId> = pl.hand.iter().copied().filter(|&c| !g.db.get(c).land).chain(pl.cmds_in_zone()).collect();
    let want: Vec<(u32, String, bool)> = cards
        .iter()
        .map(|&c| {
            let cost = cost_of(g, p, c);
            let now = plan_pay(g, &u, cost.generic(), cost.pips()).is_some();
            (cost.generic(), cost.pips().to_string(), now)
        })
        .collect();
    let mut best: Option<(Kind, (u32, u32))> = None;
    for ch in WUBRG {
        if !ident.has(ch) {
            continue;
        }
        let k = Kind::of_letter(ch);
        let mut v = u.clone();
        v.extend((0..n.min(60)).map(|_| Unit::free(Source::float(k), k.cols(ident), 1)));
        let (mut enabled, mut asked) = (0, 0);
        for (gn, pips, now) in &want {
            if *now {
                continue;
            }
            if plan_pay(g, &v, *gn, pips).is_some() {
                enabled += 1;
            }
            asked += pips.chars().filter(|&x| x == ch).count() as u32;
        }
        if best.is_none_or(|b| (enabled, asked) > b.1) {
            best = Some((k, (enabled, asked)));
        }
    }
    best.map_or(Kind::C, |b| b.0)
}

/// The colour of "add N mana of any one color" (Carpet of Flowers, The Aetherspark, Photon) for the seat that makes it:
/// the AI's choice (`choose_one_colour`), or, in practice mode, the person's own, asked here among the colours of their
/// identity (no question when they have one colour or none). All N mana are then that colour.
pub fn pick_one_colour(g: &mut Game, p: PlayerId, n: u32) -> Res<Kind> {
    if !crate::human::is_human(g, p) {
        return Ok(choose_one_colour(g, p, n));
    }
    let ident = g.player(p).ident;
    let cols: Vec<char> = WUBRG.iter().copied().filter(|&c| ident.has(c)).collect();
    match cols.len() {
        0 => return Ok(Kind::C),
        1 => return Ok(Kind::of_letter(cols[0])),
        _ => {}
    }
    let name = |c: char| match c {
        'W' => "white",
        'U' => "blue",
        'B' => "black",
        'R' => "red",
        _ => "green",
    };
    let labels: Vec<String> = cols.iter().map(|&c| name(c).to_string()).collect();
    let prompt = format!("Add {n} mana of one colour: which colour?");
    let i = crate::human::choices::choose_one(g, p, "choose", &prompt, &labels)?;
    Ok(Kind::of_letter(cols[i.min(cols.len() - 1)]))
}

// --- ai-fix: B
/// the mana a land card would add once played, as a unit: its tagged colours (`A`: p's identity) and amount. A guess
/// for a card not yet on the battlefield: no Blood Moon, no enters-tapped rule.
pub fn land_card_unit(g: &Game, p: PlayerId, c: CardId) -> Unit {
    let t = &g.db.get(c).tags;
    let amt = t.int(Tag::Amt).unwrap_or(1).max(0) as u32;
    let letters = t.str(Tag::C).unwrap_or("C");
    let mut cols = tag_colors(letters, g.player(p).ident);
    let leyline = granted_cols_for(g, p, Colors::NONE, false);
    if amt == 1 {
        cols = cols.union(leyline); // Leyline of the Guildpact: any colour
    } else if amt >= 2 && cols.count() <= 1 && !leyline.is_empty() {
        return Unit { src: Source::float(Kind::Any), cols: leyline, amt, shape: Shape::Alt(cols), convoke: false }; // `Shape::Alt`
    }
    Unit { src: Source::float(Kind::Any), cols, amt, shape: shape_of(t, letters, cols, amt, amt, true), convoke: false }
}

// --- ai-fix: B
/// About how much mana p will have on its next turn: every land and mana permanent untapped (Mana Vault and its kind
/// too), a dork no longer summoning sick, and one more land if it holds one. Colours are not counted.
pub fn next_turn_mana(g: &Game, p: PlayerId) -> u32 {
    let pl = g.player(p);
    let lands: u32 = pl
        .lands
        .iter()
        .filter(|&&l| g.perm(l).on_bf)
        .map(|&l| g.db.get(g.perm(l).card()).tags.int(Tag::Amt).unwrap_or(1).max(0) as u32)
        .sum();
    let perms: u32 = pl
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased)
        .filter_map(|&m| g.perm(m).cd)
        .map(|c| {
            let t = &g.db.get(c).tags;
            if let Some(r) = t.str(Tag::Rock) {
                r.split_once(':').map_or(r, |x| x.0).parse().unwrap_or(1)
            } else if t.has(Tag::Dork) || t.has(Tag::Chromemox) {
                1
            } else {
                0
            }
        })
        .sum();
    let drop = u32::from(pl.hand.iter().any(|&c| g.db.get(c).land));
    lands + perms + drop
}

/// The mana units of p's mana permanents that `mana_units` leaves out now but p has on its next turn: a tapped Rock,
/// Dork or Chrome Mox (it untaps) and an untapped Dork still summoning sick without haste (it will not be). Colours and amounts as
/// `units` makes them. A permanent with a special rule (Star Compass, Fellwar Stone, Bloom Tender, Delighted Halfling,
/// restricted mana, a lock, no mana from artifacts) is left out, and so is a tapped permanent that will not untap
/// (`nountap`: Mana Vault, Grim Monolith; a "frozen" lock), so the list errs towards less mana. Not handled, so it can
/// err the other way: a stun counter, Winter Orb, Static Orb and the like keeping a permanent tapped. A pure read.
pub fn next_turn_perm_units(g: &Game, p: PlayerId) -> Vec<Unit> {
    let pl = g.player(p);
    let ident = pl.ident;
    let hooked = !g.hooks.is_empty();
    let no_art_mana = hooked && hooks::total_count(g, Event::NoArtifactMana, p) != 0;
    let mut u = vec![];
    for &m in &pl.perms {
        let x = g.perm(m);
        let Some(c) = x.cd else { continue };
        if x.phased || (!g.auras.is_empty() && cardcode::locked(g, m, "noact")) {
            continue;
        }
        let d = g.db.get(c);
        let t = &d.tags;
        // the untap step's own test (engine/turn.rs): a tapped Mana Vault or a frozen permanent stays tapped
        if x.tapped && (d.tag(Tag::Nountap) || (!g.auras.is_empty() && cardcode::locked(g, m, "frozen"))) {
            continue;
        }
        if t.has(Tag::Chromemox) {
            if x.tapped && !x.colors.is_empty() {
                u.push(Unit::free(Source::Perm(m), x.colors, 1));
            }
        } else if let Some(rock) = t.str(Tag::Rock) {
            let special = matches!(&*d.name, "Star Compass" | "Fellwar Stone");
            if !x.tapped
                || special
                || d.mana_restr != Restr::None
                || (no_art_mana && d.types.has(crate::cards::Types::ARTIFACT))
            {
                continue;
            }
            let (a, col) = rock.split_once(':').unwrap_or((rock, "C"));
            let amt = cardcode::dyn_mana_perm(g, p, m).unwrap_or_else(|| a.parse().unwrap_or(1));
            let cols = tag_colors(col, ident);
            if amt > 0 {
                let shape = shape_of(t, col, cols, a.parse().unwrap_or(1), amt, true);
                u.push(Unit { src: Source::Perm(m), cols, amt, shape, convoke: false });
            }
        } else if let Some(dork) = t.str(Tag::Dork) {
            let counted_now = !x.tapped && !crate::engine::combat::tap_sick(g, m);
            let special = matches!(&*d.name, "Delighted Halfling" | "Bloom Tender");
            if counted_now || special || d.mana_restr != Restr::None {
                continue;
            }
            let amt = cardcode::dyn_mana_perm(g, p, m).unwrap_or(1);
            let cols = tag_colors(dork, ident);
            if amt > 0 {
                u.push(Unit {
                    src: Source::Perm(m),
                    cols,
                    amt,
                    shape: shape_of(t, dork, cols, 1, amt, false),
                    convoke: false,
                });
            }
        }
    }
    u
}

/// --- model-gaps-a3: Marvin, Murderous Mimic has the mana abilities of the mana creatures its controller has under
/// another name ("{T}: Add {G}" ...): it taps for the best one (the most mana, then the most colours), as that
/// creature would make it (`dyn_mana_perm`: the mana of Priest of Titania counts Elves ...). None if there is none.
fn marvin_mana(g: &Game, p: PlayerId, marvin: PermId) -> Option<Unit> {
    marvin_donor(g, p, marvin).map(|b| b.0)
}

/// the unit Marvin taps for and the card whose mana ability it is (its restriction, rider and pain count)
fn marvin_donor(g: &Game, p: PlayerId, marvin: PermId) -> Option<(Unit, crate::ids::CardId)> {
    let ident = g.player(p).ident;
    let me = g.perm(marvin).name;
    let mut best: Option<(Unit, crate::ids::CardId)> = None;
    for &c in &g.player(p).perms {
        let y = g.perm(c);
        let Some(cd) = y.cd else { continue };
        if c == marvin || y.name == me || !y.on_bf || y.phased || y.neutered || !g.is_creature(c) {
            continue;
        }
        let d = g.db.get(cd);
        let Some(dork) = d.tags.str(Tag::Dork) else { continue };
        if !restr_ok(g, p, d.mana_restr) || crate::engine::values::stopped(g, &d.name) {
            continue;
        }
        let amt = cardcode::dyn_mana_perm(g, p, c).unwrap_or(1);
        let cols = if &*d.name == "Delighted Halfling" {
            cardcode::halfling_colors(g, p).unwrap_or(Colors::NONE)
        } else {
            tag_colors(dork, ident)
        };
        let better = best.as_ref().is_none_or(|b| (amt, cols.count()) > (b.0.amt, b.0.cols.count()));
        if amt > 0 && better {
            best = Some((Unit::free(Source::Perm(marvin), cols, amt), cd));
        }
    }
    best
}

/// the card whose mana ability permanent m taps for: its own, or (Marvin) the creature whose ability it uses
pub(crate) fn mana_card(g: &Game, m: PermId) -> Option<crate::ids::CardId> {
    let cd = g.perm(m).cd?;
    if &*g.db.get(cd).name != crate::impls::newcards_b::MARVIN {
        return Some(cd);
    }
    let p = g.players.iter().find(|q| q.perms.contains(&m))?.id;
    Some(marvin_donor(g, p, m).map_or(cd, |b| b.1))
}
