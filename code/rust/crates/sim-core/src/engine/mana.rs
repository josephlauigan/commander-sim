//! Mana: what a player can tap, the payment planner, paying, and what a card costs (engine.py's "mana" section).
//!
//! A player's mana is a list of `Unit`s (Python's `[source, colours, amount]` lists): each untapped land and mana
//! permanent, each Treasure, each floating mana. `plan_pay` assigns units to a cost, coloured pips first (the
//! scarcest colour first), then generic mana (Treasures last, painful sources late, without wasting a big source on
//! a small cost, keeping the scarcest colours for later), as Python's does.

use std::collections::HashSet;

use crate::cardcode;
use crate::cards::Colors;
use crate::engine::activation::{Gives as ActGives, Makes, Plain, Spec};
use crate::engine::cost::{Cost, Paid};
use crate::engine::hooks;
use crate::engine::life::lose_life;
use crate::engine::pool::{Keep, Key, Kind, Restr, Rider};
use crate::engine::values::{has, is_artifact_perm};
use crate::flow::Res;
use crate::hooks::{Call, Event};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::common::LandMana;
use crate::state::{DataKey, Game, Step, Val};
use crate::sym::intern;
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
    /// the mana an Aura on a land adds when that land is tapped for mana (Wild Growth): its own unit so its colours stay
    /// apart from the land's. Spending it taps the land, and spending the land's unit makes it (`land_aura_taps`)
    LandAura(PermId),
}

impl Source {
    /// unrestricted floating mana of `kind` that empties as the step ends (a ritual's, a source's leftover)
    pub const fn float(kind: Kind) -> Source {
        Source::Pool(Key::plain(kind))
    }
}

/// How the `amt` mana of one unit divide among the colours in `cols` (one permanent that makes several mana).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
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
    /// a land that makes two coloured mana (`each`: one of each of its two colours, a Karoo; else two of any of `cols`)
    /// and has Emrakul, the Exigent Doom's grant: per tap that, or the granted {C}{C}. A payment that took only {C}
    /// pips, or its mana as generic, used the grant (`own_used`); coloured pips used its own ability.
    OrC { each: bool },
    /// the source has no ability of its own it can use now, only one another card lends it (Cryptolith Rite, Urborg,
    /// a Lantern): `amt` mana of one colour of `cols`, with none of the source's own costs or restrictions
    Lent,
    /// "{1}, {T}: add two" (a Signet, Skycloud Expanse): `Each`, but one mana from elsewhere must pay to activate it
    Filter,
    /// a creature that helps cast a spell (convoke): like `Free`, but its help pays no activation cost
    Convoke,
}

/// One source of mana and what a tap of it can make. It taps once: for its own ability (`cols`, `amt`, `shape`) or,
/// where another card lends it a second one, for `lent_n` mana of one colour of `lent` (`uses_lent` says which a
/// payment used).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    pub src: Source,
    /// the colours its own ability can make; empty for colourless
    pub cols: Colors,
    pub amt: u32,
    /// how the mana split among `cols` (`Free` unless it is several mana from one source)
    pub shape: Shape,
    /// the colours of the second ability lent to it; empty with lent_n > 0: colourless
    pub lent: Colors,
    /// what that ability makes: 1, plus what triggers on the tap
    pub lent_n: u32,
    /// the part of `amt` (and of `lent_n`) that triggered abilities add to a tap, whichever ability was tapped
    pub extra: Extra,
    /// using it gives something up for good (`sacrificed_by`): a last resort, paid with only when nothing else can
    pub last: bool,
    /// the source's mana ability whose cost includes mana. A tap is for one ability: a unit whose shape is `Filter`
    /// shows this one (`activated`), with `cols`, `amt` and `last` its own; any other shows the plain one
    /// (kept by reference: a unit is copied far more often than such an ability is read, and most have none)
    pub act: Option<&'static Act>,
}

/// The mana ability of a source whose cost includes mana (`engine::activation`), as the board makes it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Act {
    /// the generic part of the cost, and its coloured pips (WUBRG)
    pub generic: u8,
    pub pips: [u8; 5],
    /// one hybrid symbol of the cost, as its two colours; none left once a plan chose one
    pub hybrid: Colors,
    /// the colours it can make, how much (triggers' extra mana aside) and how that divides
    pub cols: Colors,
    pub amt: u32,
    pub shape: Shape,
    /// Nykthos: the amount for each colour (all zero: `amt` whatever the colour)
    pub per: [u8; 5],
    pub spec: &'static crate::engine::activation::Spec,
    /// the permanent it untaps to be tapped again, and whether it is untapped now: then its own unit must pay in the
    /// same payment (untapping it first would waste that tap)
    pub untaps: Option<(PermId, bool)>,
}

/// a multiply-and-fold hash: these keys are a few small numbers, hashed once for every unit listed
#[derive(Default)]
struct Fold(u64);

impl std::hash::Hasher for Fold {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
}

type Acts = std::collections::HashMap<Act, &'static Act, std::hash::BuildHasherDefault<Fold>>;

thread_local! {
    static ACTS: std::cell::RefCell<Acts> = Default::default();
}

/// the one kept copy of `a` on this thread (a board shows few different ones, and they recur)
fn kept(a: Act) -> &'static Act {
    ACTS.with(|x| *x.borrow_mut().entry(a).or_insert_with(|| Box::leak(Box::new(a))))
}

impl Act {
    /// Nyxbloom Ancient: it makes `n` times as much (one mana of several colours: more of the one)
    fn triple(&mut self, n: u32) {
        if self.amt == 1 && self.cols.count() > 1 && self.shape == Shape::Free {
            self.shape = Shape::One;
        }
        self.amt = self.amt.saturating_mul(n);
        self.per = self.per.map(|x| u32::from(x).saturating_mul(n).min(255) as u8);
    }

    /// the mana its cost takes
    pub fn cost(&self) -> u32 {
        u32::from(self.generic)
            + self.pips.iter().map(|&n| u32::from(n)).sum::<u32>()
            + u32::from(!self.hybrid.is_empty())
    }
}

/// w tapped for its activated ability: what that makes, and nothing else the source could have done with the tap
pub(crate) fn activated(w: &Unit) -> Unit {
    let Some(act) = w.act else { return *w };
    let gives = act.spec.gives != crate::engine::activation::Gives::Nothing;
    Unit {
        cols: act.cols,
        amt: act.amt.saturating_add(w.extra.total()),
        shape: Shape::Filter,
        lent: Colors::NONE,
        lent_n: 0,
        last: w.last || gives,
        ..*w
    }
}

/// w with its activated ability left unused: a source with no plain one keeps only what is lent to it
pub(crate) fn not_activated(w: &Unit) -> Unit {
    match w.shape {
        Shape::Filter => Unit { amt: 0, cols: Colors::NONE, shape: Shape::Free, ..*w },
        _ => *w,
    }
}

/// The units as a plan taps them: each whose activated ability it uses shows that one (`OWN_FILTER`)
pub(crate) fn as_planned<'a>(u: &'a [Unit], col: &[String]) -> std::borrow::Cow<'a, [Unit]> {
    let chosen = |i: usize| u[i].act.is_some() && col[i].contains(OWN_FILTER);
    if !(0..u.len()).any(chosen) {
        return u.into();
    }
    let mut v: Vec<Unit> = (0..u.len()).map(|i| if chosen(i) { activated(&u[i]) } else { u[i] }).collect();
    for i in (0..u.len()).filter(|&i| chosen(i) && counts_artifacts(&u[i])) {
        v[i].amt = artifacts_left(&v, col, i);
    }
    v.into()
}

/// is w's activation "an amount for each artifact you control" (Uthros)?
fn counts_artifacts(w: &Unit) -> bool {
    w.act.is_some_and(|a| matches!(a.spec.makes, Makes::Artifacts { .. }))
}

/// what such a unit i of `v` really makes when `col` pays: an artifact sacrificed to pay an activation is no longer
/// there to be counted
fn artifacts_left(v: &[Unit], col: &[String], i: usize) -> u32 {
    let gone = (0..v.len())
        .filter(|&j| j != i && v[j].last && !matches!(v[j].src, Source::Land(_) | Source::RestrLand(_)))
        .filter(|&j| col[j].chars().any(activation_pip))
        .count();
    v[i].amt.saturating_sub(gone as u32)
}

/// `plan` from units `v`, the activated among them `chosen`: planned again with less where it takes more from a unit
/// counting artifacts than is left once its cost is paid
fn counted_plan(v: &mut [Unit], chosen: &[usize], plan: impl Fn(&[Unit]) -> Option<Plan>) -> Option<Plan> {
    loop {
        let p = plan(v)?;
        let short =
            chosen.iter().copied().find(|&i| counts_artifacts(&v[i]) && p.used[i] > artifacts_left(v, &p.col, i));
        match short {
            Some(i) => v[i].amt = artifacts_left(v, &p.col, i),
            None => return Some(p),
        }
    }
}

/// Mana that triggered abilities add to a tap (Crypt Ghast, Mirari's Wake, Kinnan): it is not mana the source produced,
/// so Damping Sphere and Nyxbloom Ancient don't see it, and it has its own colour whatever the source was tapped for
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Extra {
    /// mana of one named colour each, in WUBRG order (Crypt Ghast's {B})
    pub col: [u8; 5],
    /// "one mana of any type that land (or permanent) produced" (Mirari's Wake, Zendikar Resurgent, Kinnan)
    pub same: u8,
}

impl Extra {
    pub const NONE: Extra = Extra { col: [0; 5], same: 0 };

    pub fn total(&self) -> u32 {
        self.col.iter().map(|&n| u32::from(n)).sum::<u32>() + u32::from(self.same)
    }

    pub fn has(&self, c: char) -> bool {
        WUBRG.iter().position(|&x| x == c).is_some_and(|k| self.col[k] > 0)
    }

    pub(crate) fn add_colour(&mut self, c: char, n: i32) {
        if let Some(k) = WUBRG.iter().position(|&x| x == c) {
            self.col[k] = self.col[k].saturating_add(n.clamp(0, 255) as u8);
        }
    }

    fn colours(&self) -> Colors {
        let mut c = Colors::NONE;
        for (k, s) in ["W", "U", "B", "R", "G"].iter().enumerate() {
            if self.col[k] > 0 {
                c = c.union(Colors::from_letters(s));
            }
        }
        c
    }
}

impl Unit {
    /// `amt` mana, each any one of `cols`
    pub const fn free(src: Source, cols: Colors, amt: u32) -> Unit {
        Unit::shaped(src, cols, amt, Shape::Free)
    }

    /// `amt` mana dividing as `shape` says, with no lent ability
    pub const fn shaped(src: Source, cols: Colors, amt: u32, shape: Shape) -> Unit {
        // (what gives itself up by its kind; a permanent that does is marked as the units are listed)
        let last = matches!(
            src,
            Source::Treasure | Source::Scion(_) | Source::HandCard(_) | Source::SacLand(_) | Source::Priest(..)
        );
        Unit { src, cols, amt, shape, lent: Colors::NONE, lent_n: 0, extra: Extra::NONE, last, act: None }
    }

    /// every colour a tap of it can make, by either ability, extra mana included
    pub fn colours(&self) -> Colors {
        let own = self.cols.union(self.lent);
        if self.extra == Extra::NONE { own } else { own.union(self.extra.colours()) }
    }

    /// add the extra mana triggers give a tap of it: to each ability that makes mana
    pub(crate) fn add_extra(&mut self, x: Extra) {
        if x == Extra::NONE || (self.amt == 0 && self.lent_n == 0) {
            return;
        }
        let n = x.total();
        if self.amt > 0 {
            self.amt += n;
        }
        if self.lent_n > 0 {
            self.lent_n += n;
        }
        for k in 0..5 {
            self.extra.col[k] = self.extra.col[k].saturating_add(x.col[k]);
        }
        self.extra.same = self.extra.same.saturating_add(x.same);
    }

    /// what its own ability makes, without the extra mana
    pub(crate) fn base(&self) -> u32 {
        self.amt.saturating_sub(self.extra.total())
    }

    /// the most mana of colour `c` one tap of it makes
    pub fn of_colour(&self, c: char) -> u32 {
        let others = |k: u32| {
            let own = WUBRG.iter().position(|&x| x == c).map_or(0, |i| u32::from(self.extra.col[i]));
            k.saturating_sub(self.extra.total() - u32::from(self.extra.same) - own)
        };
        if self.cols.has(c) {
            others(self.amt)
        } else if self.lent.has(c) {
            others(self.lent_n)
        } else {
            WUBRG.iter().position(|&x| x == c).map_or(0, |i| u32::from(self.extra.col[i]))
        }
    }

    /// how the mana of the ability it shows divides among its colours
    pub(crate) fn out_shape(&self) -> Shape {
        match (self.shape, self.act) {
            (Shape::Filter, Some(act)) => act.shape,
            (shape, _) => shape,
        }
    }

    /// whole sets of one mana of each colour an `Each` unit makes
    fn sets(&self) -> u32 {
        match self.out_shape() {
            Shape::Each | Shape::OrC { each: true } => self.base() / self.cols.count().max(1),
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
    } else if rock_or_land && !matches!(letters, "A" | "I") && printed >= 2 && cols.count() == printed {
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

/// colours from a tag value: 'A' is any colour, 'I' the colours of the player's commander identity (the cards that say
/// so), 'C' colourless
fn tag_colors(v: &str, ident: Colors) -> Colors {
    match v {
        "A" => Colors::ALL,
        "I" => ident,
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

/// Lands with no "{T}: Add" of their own: the fetch lands (but for those that also tap for {C}), Glacial Chasm, Maze of
/// Ith, The Tabernacle at Pendrell Vale. Another card may still lend them one.
fn no_mana_ability(t: &crate::cards::Tags, name: &str) -> bool {
    match name {
        "Maze of Ith" | "Glacial Chasm" | "The Tabernacle at Pendrell Vale" => true,
        _ => t.has(Tag::F) && !FETCHES_THAT_TAP.contains(&name),
    }
}

/// the lands tagged as fetch lands that have "{T}: Add {C}" too
const FETCHES_THAT_TAP: [&str; 5] =
    ["Blighted Woodland", "Krosan Verge", "Myriad Landscape", "Shattered Landscape", "Terminal Moraine"];

/// what land L taps for, the board-wide checks (Blood Moon, Dryad of the Ilysian Grove) already made
fn land_cols(g: &Game, p: PlayerId, l: PermId, anyc: bool, moon: bool, dryad: bool) -> Colors {
    let d = g.db.get(g.perm(l).card());
    let ident = g.player(p).ident;
    if moon && !BASIC_NAMES.contains(&&*d.name) {
        return Colors::from_letters("R");
    }
    if anyc || dryad {
        return Colors::ALL;
    }
    if let Some(c) = cardcode::land_colors(g, p, l) {
        return c; // Plaza of Heroes, Unclaimed Territory, Vivid lands ...
    }
    if d.tags.has(Tag::F) {
        return Colors::NONE; // {C}, or nothing at all (`no_mana_ability`); the tag's colours are what it fetches
    }
    tag_colors(d.tags.str(Tag::C).unwrap_or("C"), ident)
}

/// Urborg, Tomb of Yawgmoth / Yavimaya, Cradle of Growth: every land is also a Swamp / Forest, so it has that basic
/// type's mana ability too ({T}: add {B} / {G}). None under Blood Moon (`lands_are` checks it). Read once per call
/// by the callers, not per land. A source of several mana keeps that ability and gains the one-mana alternative.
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

/// The colours p's land `l` adds by itself: its plain mana, what another card lends it, and a mana ability with a cost
/// only where it gives back more than it takes (Skycloud Expanse; not Talon Gates' {1} for one mana). What choosing a
/// land, or what a land is worth, asks
pub fn land_colors_added(g: &Game, p: PlayerId, l: PermId) -> Colors {
    colours_of_land(g, p, l, Reading::Added)
}

/// The colours p can make with land `l` now, the rest of the board paying what its ability asks. What "can this card's
/// pip be made" asks
pub fn land_colors_with_board(g: &Game, p: PlayerId, l: PermId) -> Colors {
    colours_of_land(g, p, l, Reading::WithBoard)
}

/// the colours p's land L "could produce", whatever its abilities cost (Fellwar Stone, Exotic Orchard)
pub(crate) fn land_colors_could(g: &Game, p: PlayerId, l: PermId) -> Colors {
    colours_of_land(g, p, l, Reading::Could)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Added,
    WithBoard,
    Could,
}

/// can what p has untapped besides land L pay for L's ability?
fn can_feed(g: &Game, p: PlayerId, l: PermId, spec: &'static Spec) -> bool {
    let Some(act) = act_of(g, p, Some(l), spec, None, true) else { return false };
    let mut others = mana_units(g, p, false);
    others.retain(|w| w.src != Source::Land(l) && !matches!(w.src, Source::LandAura(x) if x == l));
    let mut pips = String::new();
    for (&c, &n) in WUBRG.iter().zip(&act.pips) {
        pips.extend(std::iter::repeat_n(c, usize::from(n)));
    }
    let generic = u32::from(act.generic);
    if act.hybrid.is_empty() {
        return payable(g, &others, generic, &pips);
    }
    WUBRG.iter().filter(|&&c| act.hybrid.has(c)).any(|&c| payable(g, &others, generic, &format!("{pips}{c}")))
}

fn colours_of_land(g: &Game, p: PlayerId, l: PermId, reading: Reading) -> Colors {
    if g.perm(l).neutered {
        return lent_colours(
            g,
            p,
            l,
            lands_any_colour(g, p),
            !g.hooks.is_empty() && cardcode::dryad_colors(g, p),
            granted_cols(g),
        );
    }
    let moon = !g.hooks.is_empty() && cardcode::blood_moon(g);
    let dryad = !g.hooks.is_empty() && cardcode::dryad_colors(g, p);
    let plain = moon_land(g, l);
    // (the colour tags of a land with no coloured "{T}: Add" of its own are those of the ability that costs mana)
    let activated_only = !plain
        && matches!(g.db.get(g.perm(l).card()).activation.map(|x| x.plain), Some(Plain::None | Plain::Colorless));
    let cols = if activated_only { Colors::NONE } else { land_cols(g, p, l, false, moon, dryad) };
    let lent = if (!plain && (lands_any_colour(g, p) || dryad)) || any_colour_aura(g, l) {
        Colors::from_letters("WUBRG")
    } else {
        granted_cols_for(g, p, granted_cols(g), plain)
    };
    let Some(spec) = g.db.get(g.perm(l).card()).activation.filter(|_| !plain) else { return cols.union(lent) };
    let made = match reading {
        Reading::Could => printed_cols(spec),
        Reading::WithBoard if can_feed(g, p, l, spec) => printed_cols(spec),
        Reading::Added => gained_cols(g, p, l, spec),
        Reading::WithBoard => Colors::NONE,
    };
    cols.union(lent).union(made)
}

/// the colours of land `l`'s ability where it gives back more mana than it asks, and can be paid for
fn gained_cols(g: &Game, p: PlayerId, l: PermId, spec: &'static Spec) -> Colors {
    let Some(act) = act_of(g, p, Some(l), spec, None, true) else { return Colors::NONE };
    let gains = |n: u32| n > act.cost();
    let cols = if act.per != [0; 5] {
        (0..5)
            .filter(|&k| gains(u32::from(act.per[k])))
            .fold(Colors::NONE, |c, k| c.union(Colors::from_letters(&WUBRG[k].to_string())))
    } else if gains(act.amt) {
        printed_cols(spec)
    } else {
        Colors::NONE
    };
    if cols.is_empty() || !can_feed(g, p, l, spec) { Colors::NONE } else { cols }
}

/// the colours a mana ability with a cost could produce, as printed
fn printed_cols(spec: &Spec) -> Colors {
    match spec.makes {
        Makes::Pair(c) | Makes::Either(c) => Colors::from_letters(c),
        Makes::Fixed(c, _) => Colors::from_letters(&c.to_string()),
        Makes::OwnPower(c) => Colors::from_letters(c),
        Makes::Swamps { .. } => Colors::from_letters("B"),
        Makes::Artifacts { .. } => Colors::from_letters("U"),
        Makes::Untapped => Colors::NONE,
        Makes::Any | Makes::Devotion | Makes::ChosenType | Makes::GreatestPower | Makes::OneColour(_) => Colors::ALL,
    }
}

/// p's devotion to colour c: the pips of it among the costs of p's permanents
fn devotion(g: &Game, p: PlayerId, c: char) -> u32 {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased)
        .filter_map(|&m| g.perm(m).cd)
        .map(|cd| g.db.get(cd))
        .filter(|d| d.perm)
        .map(|d| d.devotion_to(&c.to_string()) as u32)
        .sum()
}

/// Card valuation may ask what the mana can pay. Do not value a unit's cost again inside that question:
/// its availability must not justify itself (including abilities copied by Marvin). The guard is thread-local
/// because look-ahead games may be evaluated concurrently, and is restored even if valuation unwinds.
fn unit_value<T>(f: impl FnOnce() -> T) -> Option<T> {
    thread_local! {
        static VALUING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            VALUING.set(false);
        }
    }
    if VALUING.replace(true) {
        return None;
    }
    let _reset = Reset;
    Some(f())
}

/// The activated ability of p's source m (`spec`) as the board makes it now, for a payment for `pay_for`. None where it
/// can't be used: it would make nothing, its mana can't be spent on what is being paid for, it was used already this
/// turn, or there is no card to discard. `manual`: listed for a person tapping by hand
fn act_of(
    g: &Game,
    p: PlayerId,
    m: Option<PermId>,
    spec: &'static Spec,
    pay_for: Option<CardId>,
    manual: bool,
) -> Option<Act> {
    if !manual && !restr_ok_for(g, p, pay_for, spec.restr) {
        return None;
    }
    if uses_left(g, m, spec) == 0 || spec.own_turn && g.active != Some(p) {
        return None;
    }
    // (a person discards through the card's own ability; the AI only what it can spare, never what it is casting)
    if spec.gives == ActGives::Card
        && (crate::human::is_human(g, p)
            || unit_value(|| crate::impls::gix_outlets::spare_discard(g, p, pay_for)).flatten().is_none())
    {
        return None;
    }
    let one = |c: char| Colors::from_letters(&c.to_string());
    let creatures = || g.player(p).perms.iter().copied().filter(|&x| !g.perm(x).phased && g.is_creature(x));
    let mut per = [0u8; 5];
    let (cols, amt, shape) = match spec.makes {
        Makes::Pair(c) => (Colors::from_letters(c), 2, Shape::Each),
        Makes::Either(c) => (Colors::from_letters(c), 2, Shape::Free),
        Makes::Any => (Colors::ALL, 1, Shape::Free),
        Makes::Fixed(c, n) => (one(c), n, Shape::Free),
        Makes::Swamps { basic } => {
            let n = crate::impls::lands::controlled(g, p)
                .filter(|&l| crate::engine::chars::land_types(g, l).has('B'))
                .filter(|&l| !basic || BASIC_NAMES.contains(&&*g.db.get(g.perm(l).card()).name))
                .count() as u32;
            (one('B'), n, Shape::Free)
        }
        Makes::Devotion => {
            let mut cols = Colors::NONE;
            for (k, &c) in WUBRG.iter().enumerate() {
                per[k] = devotion(g, p, c).min(255) as u8;
                if per[k] > 0 {
                    cols = cols.union(one(c));
                }
            }
            (cols, u32::from(per.into_iter().max().unwrap_or(0)), Shape::One)
        }
        Makes::ChosenType => {
            let t = crate::impls::t3_marwyn::city_type(g, p, m?)?;
            let n = creatures().filter(|&x| crate::engine::values::has_type(g, x, t)).count() as u32;
            (Colors::ALL, n, Shape::One)
        }
        Makes::GreatestPower => {
            let x = creatures().map(|x| crate::engine::values::epow(g, x)).max().unwrap_or(0);
            (Colors::ALL, x.max(0) as u32, Shape::Free)
        }
        Makes::OwnPower(c) => (Colors::from_letters(c), crate::engine::values::epow(g, m?).max(0) as u32, Shape::Free),
        Makes::OneColour(n) => (Colors::ALL, n, Shape::One),
        Makes::Artifacts { charge } => {
            if crate::impls::t45_urza_yawgmoth::charge(g, m?) < charge {
                return None;
            }
            (one('U'), crate::engine::values::artifact_count(g, p), Shape::Free)
        }
        // a placeholder until the units of the board are listed (`untap_units`)
        Makes::Untapped => (Colors::NONE, 1, Shape::Free),
    };
    if amt == 0 {
        return None;
    }
    let mut pips = [0u8; 5];
    for c in spec.pips.chars() {
        if let Some(k) = WUBRG.iter().position(|&x| x == c) {
            pips[k] += 1;
        }
    }
    let hybrid = Colors::from_letters(spec.hybrid);
    Some(Act { generic: spec.generic, pips, hybrid, cols, amt, shape, per, spec, untaps: None })
}

/// this turn, as a once-each-turn ability remembers it
fn turn_key(g: &Game) -> i64 {
    i64::from(g.round) * 16 + g.active.map_or(15, |p| i64::from(p.0))
}

/// how many more times this turn m's ability may be activated, where that is limited: once each turn, or no {T} in
/// its cost (`Spec::times`); 1 for any other
fn uses_left(g: &Game, m: Option<PermId>, spec: &Spec) -> u32 {
    if spec.gives == ActGives::Exhaust && m.is_some_and(|m| g.perm(m).data.truthy(DataKey::Exhausted)) {
        return 0;
    }
    let limit = match (spec.once, spec.tap) {
        (true, _) => 1,
        (false, false) if spec.dies_at > 0 && m.is_some_and(|m| !crate::human::is_human(g, g.perm(m).owner)) => {
            u32::from(spec.dies_at - 1)
        }
        (false, false) => u32::from(spec.times),
        (false, true) => return 1,
    };
    limit.saturating_sub(m.map_or(0, |m| uses_this_turn(g, m)))
}

/// the times m's limited ability was activated this turn (`DataKey::ManaUsed`: the turn and the count)
fn uses_this_turn(g: &Game, m: PermId) -> u32 {
    match g.perm(m).data.get(DataKey::ManaUsed) {
        Some(&Val::Int(v)) if v / 8 == turn_key(g) => (v % 8) as u32,
        _ => 0,
    }
}

/// what a permanent's own unit makes and asks, for an ability that untaps it to be tapped again
#[derive(Clone, Copy)]
struct Again {
    cols: Colors,
    amt: u32,
    shape: Shape,
    per: [u8; 5],
    generic: u8,
    pips: [u8; 5],
    hybrid: Colors,
}

impl Again {
    fn of(w: &Unit) -> Again {
        match w.act {
            Some(a) if w.shape == Shape::Filter || w.amt == 0 => Again {
                cols: a.cols,
                amt: a.amt + w.extra.total(),
                shape: a.shape,
                per: a.per,
                generic: a.generic,
                pips: a.pips,
                hybrid: a.hybrid,
            },
            _ => {
                let (generic, pips, hybrid) = (0, [0; 5], Colors::NONE);
                Again { cols: w.cols, amt: w.amt, shape: w.shape, per: [0; 5], generic, pips, hybrid }
            }
        }
    }

    /// the mana it gives beyond what it asks
    fn net(&self) -> u32 {
        let cost = u32::from(self.generic)
            + self.pips.iter().map(|&n| u32::from(n)).sum::<u32>()
            + u32::from(!self.hybrid.is_empty());
        self.amt.saturating_sub(cost)
    }
}

/// The units of the abilities that untap a permanent to tap it again (Wirewood Lodge, Voltaic Key, Quirion Ranger,
/// Wirewood Symbiote): each makes what that permanent's own unit makes, with all that unit asks and gives (costs,
/// colours, how it divides, locks, triggers). One untapped now must be tapped by its own unit in the same payment
/// (`Act::untaps`); a person taps it first
fn untap_units(g: &Game, p: PlayerId, u: &mut Vec<Unit>, manual: bool, pay_for: Option<CardId>) {
    let name = |m: PermId| g.perm(m).cd.map(|c| &*g.db.get(c).name);
    // m's own unit, as listed now (untapped) or as it would be were it untapped
    let own = |u: &[Unit], m: PermId| -> Option<Again> {
        let tapped = g.perm(m).tapped;
        if !tapped && manual {
            return None;
        }
        let listed;
        let from: &[Unit] = if tapped {
            listed = units_with(g, p, false, manual, pay_for, Some(m));
            &listed
        } else {
            u
        };
        from.iter()
            .filter(|w| w.src == Source::Perm(m) && w.shape != Shape::Convoke)
            .map(Again::of)
            .max_by_key(Again::net)
    };
    let mut i = 0;
    while i < u.len() {
        let w = u[i];
        // (the Lodge untaps an Elf that may tap; the Key an artifact)
        let (elf, spec) = match (w.src, w.act) {
            (Source::Land(_), Some(a)) if a.spec.makes == Makes::Untapped => (true, &crate::engine::activation::LODGE),
            (Source::Perm(m), None) if name(m) == Some("Voltaic Key") => (false, &crate::engine::activation::KEY),
            (Source::Quirion(_, d) | Source::Symbiote(_, d, _), _) => {
                match own(u, d).filter(|a| a.net() > 0) {
                    Some(a) => {
                        let shape = if a.shape == Shape::Each && a.net() != a.amt { Shape::Free } else { a.shape };
                        u[i] = Unit { cols: a.cols, amt: a.net(), shape, ..w };
                        i += 1;
                    }
                    None => {
                        u.remove(i);
                    }
                }
                continue;
            }
            _ => {
                i += 1;
                continue;
            }
        };
        let is_target = |x: PermId| match elf {
            true => {
                g.is_creature(x)
                    && !crate::engine::combat::tap_sick(g, x)
                    && crate::engine::values::has_type(g, x, "elf")
            }
            false => {
                crate::engine::values::ptypes(g, x).has(crate::cards::Types::ARTIFACT)
                    && !g.player(p).lands.contains(&x)
            }
        };
        let best = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&x| !g.perm(x).phased && w.src != Source::Perm(x) && is_target(x) && !g.keep_untapped.contains(&x))
            .filter_map(|x| own(u, x).filter(|a| a.net() > 0).map(|a| (x, a)))
            // (a tapped one first among equals: its own unit need not pay)
            .max_by_key(|&(x, a)| (a.net(), g.perm(x).tapped));
        let act = best.map(|(x, a)| {
            let mut pips = a.pips;
            for c in spec.pips.chars() {
                if let Some(k) = WUBRG.iter().position(|&y| y == c) {
                    pips[k] += 1;
                }
            }
            kept(Act {
                generic: spec.generic + a.generic,
                pips,
                hybrid: a.hybrid,
                cols: a.cols,
                amt: a.amt,
                shape: a.shape,
                per: a.per,
                spec,
                untaps: Some((x, !g.perm(x).tapped)),
            })
        });
        match (elf, act) {
            (true, _) => u[i] = Unit { act, ..w },
            (false, Some(_)) => u[i] = with_act(w.src, Colors::NONE, 0, Shape::Free, act.copied()),
            (false, None) => {
                u.remove(i);
                continue;
            }
        }
        i += 1;
    }
}

/// the unit of a source that has such an ability, `(cols, amt)` its plain one: it shows the activated one where there is
/// no plain one
#[inline]
fn with_act(src: Source, cols: Colors, amt: u32, shape: Shape, act: Option<Act>) -> Unit {
    let plain = Unit { act: act.map(kept), ..Unit::shaped(src, cols, amt, shape) };
    if amt == 0 && act.is_some() { activated(&plain) } else { plain }
}

/// the unit of a card with such an ability once it is on the battlefield untapped, as far as that can be told before
fn activation_card_unit(g: &Game, p: PlayerId, spec: &'static Spec) -> Unit {
    let src = Source::float(Kind::Any);
    let (cols, amt) = match spec.plain {
        Plain::Colorless => (Colors::NONE, 1),
        Plain::Tagged(c) => (Colors::from_letters(c), 1),
        Plain::None => (Colors::NONE, 0),
    };
    with_act(src, cols, amt, Shape::Free, act_of(g, p, None, spec, None, true))
}

/// the mana one tap of p's source m, whose ability costs mana, adds: the more of what its plain ability makes and what
/// the other makes over its cost. For the card code that counts a board's mana without planning a payment
pub(crate) fn net_tap(g: &Game, p: PlayerId, m: PermId, spec: &'static Spec) -> u32 {
    let plain = u32::from(spec.plain != Plain::None);
    act_of(g, p, Some(m), spec, None, true).map_or(plain, |a| plain.max(a.amt.saturating_sub(a.cost())))
}

/// how much mana land l's own ability makes, before anything replaces it
fn land_amt(g: &Game, p: PlayerId, l: PermId, plain: bool) -> i32 {
    if plain {
        return 1;
    }
    let d = g.db.get(g.perm(l).card());
    match d.activation.map(|x| x.plain) {
        Some(Plain::None) => return 0,
        Some(Plain::Colorless | Plain::Tagged(_)) => return 1,
        None => {}
    }
    cardcode::dyn_mana_land(g, p, l).map_or_else(|| d.tags.int(Tag::Amt).unwrap_or(1), |n| n as i32)
}

/// every mana unit p can use now (Python's `mana_units`)
pub fn mana_units(g: &Game, p: PlayerId, convoke: bool) -> Vec<Unit> {
    units(g, p, convoke, false, paying(g))
}

/// Manual sources include Rivaz outside spell payment; the person's pool keeps its restriction. A source of one
/// colourless mana that is also lent a colour is two entries ({C}, or the colour).
pub fn human_sources(g: &Game, p: PlayerId) -> Vec<Unit> {
    units(g, p, false, true, paying(g))
        .into_iter()
        // (a source with a plain ability and one that costs mana is two entries, the plain one first)
        .flat_map(|w| match w.act {
            Some(_) if w.shape != Shape::Filter => vec![Unit { act: None, ..w }, activated(&w)],
            _ => vec![w],
        })
        .flat_map(|w| {
            // (a restricted source's lent ability has no restriction: an entry of its own)
            let apart = w.shape == Shape::Filter || own_restricted(g, w.src);
            if w.lent_n > 0 && ((w.base() == 1 && w.cols.is_empty()) || w.lent.is_empty() || apart) {
                let own = Unit { lent: Colors::NONE, lent_n: 0, ..w };
                let lent = Unit {
                    cols: w.lent,
                    amt: w.lent_n,
                    shape: Shape::Lent,
                    lent: Colors::NONE,
                    lent_n: 0,
                    act: None,
                    ..w
                };
                vec![own, lent]
            } else {
                vec![w]
            }
        })
        .collect()
}

/// is the mana of src's own ability restricted to some spells (Secluded Courtyard's colours, Rivaz of the Claw)?
fn own_restricted(g: &Game, src: Source) -> bool {
    match src {
        Source::Land(l) if !moon_land(g, l) => {
            let d = g.db.get(g.perm(l).card());
            d.mana_restr != Restr::None || crate::human::mana::RESTRICTED_LANDS.contains(&&*d.name)
        }
        Source::Perm(m) | Source::Priest(m, _) => {
            mana_card(g, m).is_some_and(|c| g.db.get(c).mana_restr != Restr::None)
        }
        _ => false,
    }
}

/// p's lands have a free "{T}: add one mana of any colour" of their own: Chromatic Lantern, The World Tree
pub fn lands_any_colour(g: &Game, p: PlayerId) -> bool {
    has(g, p, Tag::Lantern)
        || (crate::impls::lands::controlled(g, p).any(|l| g.db.get(g.perm(l).card()).tag(Tag::Worldtree))
            && crate::impls::lands::count(g, p) >= 6)
}

/// land l has Emrakul, the Exigent Doom's grant: "{T}: Add {C}{C}" (`DataKey::ExigentGrant`)
pub fn exigent_grant(g: &Game, l: PermId) -> bool {
    g.perm(l).data.get(DataKey::ExigentGrant).is_some()
}

/// Unit `w` with the ability another card lends its source: `n` mana of one colour of `lent`, the same tap. `hurts`:
/// its own ability costs life whatever it makes, so the lent one is kept even where it adds no colour. A lent ability
/// that adds nothing is dropped, and one mana of its own or one of another colour is one mana of either.
fn lend(mut w: Unit, lent: Colors, n: u32, hurts: bool) -> Unit {
    if n == 0 {
        return w;
    }
    if w.amt == 0 {
        return match w.act {
            // (the lent ability beside the activated one, which the unit does not show)
            Some(_) => Unit { cols: Colors::NONE, shape: Shape::Free, lent, lent_n: n, ..w },
            None => Unit::shaped(w.src, lent, n, Shape::Lent),
        };
    }
    // (beside a source that needs mana to be activated, an ability that needs none is always worth keeping)
    let hurts = hurts || w.shape == Shape::Filter;
    let adds = lent.union(w.cols) != w.cols;
    if !hurts && !adds && n <= w.amt {
        return w;
    }
    if !hurts && n == w.amt && w.shape == Shape::Free && !w.cols.is_empty() {
        w.cols = w.cols.union(lent);
        return w;
    }
    (w.lent, w.lent_n) = (lent, n);
    w
}

/// land l's units once its lent ability (`lent`, `n` mana) and Emrakul's grant are counted: `own` is the unit its own
/// ability makes for this payment (`amt` 0: it makes none the payment can use, a restricted land like Mishra's Workshop
/// for a nonartifact spell, or an Ancient Tomb at 2 life or less). The granted ability is another, one per tap: {C}{C},
/// unrestricted and painless. A land whose own ability makes more than two mana (Urza's Tower with Tron) keeps it; one
/// that makes two coloured mana (a Karoo) is `Shape::OrC` (a person is given the granted {C}{C} as a source of its own,
/// listed first, and the land's own ability as another: tapping either taps the land); else the unit is the {C}{C}, with
/// the land's own colour beside the lent ones. Damping Sphere turns the granted {C}{C} into one {C}.
#[allow(clippy::too_many_arguments)]
fn land_units(
    g: &Game,
    p: PlayerId,
    own: Unit,
    lent: Colors,
    n: u32,
    hurts: bool,
    hooked: bool,
    manual: bool,
) -> Vec<Unit> {
    let Source::Land(l) = own.src else { return vec![lend(own, lent, n, hurts)] };
    if !exigent_grant(g, l) {
        return vec![lend(own, lent, n, hurts)];
    }
    // an own ability that makes no mana now offers nothing, its colours included
    if own.amt > 2 || (own.amt == 2 && !own.cols.is_empty() && own.shape != Shape::Filter) {
        if own.amt == 2 && matches!(own.shape, Shape::Each | Shape::Free) {
            if manual {
                let cc = Unit::free(Source::Land(l), Colors::NONE, 2);
                return vec![cc, lend(own, lent, n, hurts)];
            }
            return vec![lend(Unit { shape: Shape::OrC { each: own.shape == Shape::Each }, ..own }, lent, n, hurts)];
        }
        return vec![lend(own, lent, n, hurts)];
    }
    let mut cc = Unit { act: own.act, ..Unit::free(Source::Land(l), Colors::NONE, 2) };
    let coloured = own.amt > 0 && !own.cols.is_empty() && own.shape != Shape::Filter;
    if hooked && hooks::land_colorless(g, p, l, 2) {
        // Damping Sphere changes only a tap for two or more mana: the land's own {T}: Add {G} is untouched
        if coloured {
            return vec![lend(own, lent, n, hurts)];
        }
        cc.amt = 1;
    }
    let (mut lent, mut n) = (lent, n);
    if coloured {
        (lent, n) = (lent.union(own.cols), n.max(own.amt));
    }
    vec![lend(cc, lent, n, false)]
}

/// An Equipment that gives the equipped creature a mana ability (Paradise Mantle: the `equip_mana` static)
pub fn equip_mana(d: &crate::cards::CardDef) -> bool {
    d.abilities.iter().any(|a| a.static_kind() == Some("equip_mana"))
}

/// A card tagged `rock` for what it adds to its owner's mana that never taps for mana itself: an Aura on a land (Wild
/// Growth: the mana is the land's tap) and Paradise Mantle (the equipped creature's)
pub fn mana_through_others(g: &Game, c: CardId) -> bool {
    equip_mana(g.db.get(c)) || crate::impls::common::aura_spec(g, c).is_some_and(|s| s.land_mana.is_some())
}

/// Does creature m of p have a mana ability given to it: Cryptolith Rite (and Enduring Vitality, Elven Chorus) or a
/// Paradise Mantle it wears?
fn mana_granted(g: &Game, m: PermId, rite: bool) -> bool {
    g.is_creature(m)
        && (rite
            || g.players.iter().flat_map(|q| &q.perms).any(|&e| {
                let x = g.perm(e);
                x.attached == Some(m) && !x.phased && !x.neutered && x.cd.is_some_and(|c| equip_mana(g.db.get(c)))
            }))
}

/// "{T}: Add one mana of any color" on every creature that has it from another card. A creature with a mana ability of
/// its own keeps one unit (it taps once), with the lent ability beside its own (`lend`). An animated land's is its
/// land's unit.
fn granted_mana(g: &Game, p: PlayerId, rite: bool, manual: bool, u: &mut Vec<Unit>) {
    let pl = g.player(p);
    // (only an attached Equipment grants anything, and that is told before its text is read)
    let worn = |&e: &PermId| {
        let x = g.perm(e);
        x.attached.is_some() && x.cd.is_some_and(|c| equip_mana(g.db.get(c)))
    };
    if !rite && !g.players.iter().flat_map(|q| &q.perms).any(worn) {
        return;
    }
    let any = Colors::from_letters("WUBRG"); // "any color", whatever the commander's identity (as Enduring Vitality)
    // (Collector Ouphe stops an artifact's granted mana ability as it does its own)
    let no_art_mana = !g.hooks.is_empty() && hooks::total_count(g, Event::NoArtifactMana, p) != 0;
    for &m in &pl.perms {
        let x = g.perm(m);
        if x.tapped
            || x.phased
            || (no_art_mana && is_artifact_perm(g, m))
            || pl.lands.contains(&m) // a creature land (a token copy of a land is listed in both): its land's unit is it
            || !mana_granted(g, m, rite)
            || crate::engine::combat::tap_sick(g, m)
            || (!g.auras.is_empty() && cardcode::locked(g, m, "noact"))
            // Priest of Yawgmoth's own ability also taps it: it is offered that one
            || u.iter().any(|w| matches!(w.src, Source::Priest(pm, _) if pm == m))
        {
            continue;
        }
        let src = match animated_land(g, m) {
            Some(l) => Source::Land(l),
            None => Source::Perm(m),
        };
        match u.iter_mut().find(|w| w.src == src) {
            None => u.push(Unit::shaped(src, any, 1, Shape::Lent)),
            Some(w) if w.lent_n == 0 && w.shape != Shape::Lent => {
                *w = lend(*w, any, 1, own_hurts(g, src) || (manual && own_restricted(g, src)));
            }
            // already lent a colour (an animated land under Urborg): any colour now
            Some(w) if w.shape == Shape::Lent => w.cols = any,
            Some(w) => w.lent = any,
        }
    }
}

/// the land an animated creature `m` stands in for
pub fn animated_land(g: &Game, m: PermId) -> Option<PermId> {
    g.animated.iter().find(|a| a.1 == m && g.perm(m).on_bf).map(|a| a.2)
}

/// the creature standing in for p's animated land `l`
pub fn animated_body(g: &Game, l: PermId) -> Option<PermId> {
    g.animated.iter().find(|a| a.2 == l && g.perm(a.1).on_bf).map(|a| a.1)
}

/// p's lands and the permanent that taps for each: itself, or the creature an animated land became
fn mana_lands(g: &Game, p: PlayerId) -> impl Iterator<Item = (PermId, PermId)> + '_ {
    g.player(p).lands.iter().filter(|&&l| !g.perm(l).phased).map(|&l| (l, l)).chain(
        g.animated
            .iter()
            .filter(move |a| g.perm(a.1).on_bf && g.perm(a.1).owner == p && !g.perm(a.1).phased)
            .map(|a| (a.2, a.1)),
    )
}

/// is an Aura that gives land l "{T}: add one mana of any color" on it (Abundant Growth)?
fn any_colour_aura(g: &Game, l: PermId) -> bool {
    g.auras.iter().any(|&a| {
        let x = g.perm(a);
        x.attached == Some(l)
            && x.on_bf
            && !x.neutered
            && !x.phased
            && x.cd.and_then(|c| crate::impls::common::aura_spec(g, c)).and_then(|s| s.land_mana)
                == Some(LandMana::AnyColour)
    })
}

/// The extra mana of the Auras on p's lands: a unit each, for a land that has a unit of its own (only a tap for mana
/// triggers them)
fn land_aura_units(g: &Game, p: PlayerId, u: &mut Vec<Unit>) {
    let pl = g.player(p);
    for &a in &g.auras {
        let x = g.perm(a);
        let Some(l) = x.attached.filter(|&l| mana_lands(g, p).any(|y| y.0 == l)) else { continue };
        if !x.on_bf || x.phased || x.neutered {
            continue;
        }
        let Some(spec) = x.cd.and_then(|c| crate::impls::common::aura_spec(g, c)) else { continue };
        let (cols, n) = match spec.land_mana {
            Some(LandMana::Extra(c, n)) => (tag_colors(c, pl.ident), cardcode::dyn_mana_perm(g, p, a).unwrap_or(n)),
            Some(LandMana::Chosen) => match x.data.get(DataKey::ChosenColor) {
                Some(Val::Str(c)) => (Colors::from_letters(c), 1),
                _ => continue,
            },
            _ => continue,
        };
        if n > 0 && u.iter().any(|w| matches!(w.src, Source::Land(y) | Source::RestrLand(y) if y == l) && w.amt > 0) {
            let shape = if n >= 2 && cols.count() >= 2 { Shape::One } else { Shape::Free };
            u.push(Unit::shaped(Source::LandAura(a), cols, n, shape));
        }
    }
}

/// Mox Amber: the colours among the legendary creatures and planeswalkers p controls
fn legend_colours(g: &Game, p: PlayerId) -> Colors {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            !g.perm(m).phased
                && crate::impls::legends::legendary(g, m)
                && (g.is_creature(m) || crate::engine::values::ptypes(g, m).has(crate::cards::Types::PLANESWALKER))
        })
        .fold(Colors::NONE, |a, m| a.union(crate::engine::chars::colors(g, m)))
}

/// what a pain land's coloured mana costs: the life, and whether it is damage ("Pay 1 life" is a cost)
fn pain_cost(name: &str) -> (i32, bool) {
    match name {
        "Tarnished Citadel" => (3, true),
        "Starting Town" | "Spire of Industry" | "Voldaren Estate" => (1, false),
        _ => (1, true),
    }
}

/// what land l's coloured mana costs, for a land that has a free {C} beside it (the pain lands and the like)
fn coloured_cost(g: &Game, l: PermId) -> Option<(i32, bool)> {
    let d = g.db.get(g.perm(l).card());
    (d.tags.has(Tag::Pain) || matches!(&*d.name, "Grand Coliseum" | "Voldaren Estate")).then(|| pain_cost(&d.name))
}

/// what any use of the own mana ability of `src` costs: (life, is it damage). City of Brass is not here: its damage is
/// a trigger on every tap, whichever ability tapped it (`brass_cost`)
fn flat_cost(g: &Game, src: Source) -> Option<(i32, bool)> {
    match src {
        Source::Land(l) => {
            let d = g.db.get(g.perm(l).card());
            let cost = if d.tags.has(Tag::Tomb) {
                Some((2, true))
            } else {
                match &*d.name {
                    "Mana Confluence" | "Mount Doom" | "Horizon Canopy" | "Silent Clearing" | "Sunbaked Canyon"
                    | "Waterlogged Grove" | "Fiery Islet" => Some((1, false)),
                    "Hall of the Bandit Lord" => Some((3, false)),
                    "Boseiju, Who Shelters All" => Some((2, false)),
                    _ => None,
                }
            };
            // (Blood Moon asked last: most lands have no such cost)
            cost.filter(|_| !moon_land(g, l))
        }
        Source::Perm(m) | Source::Priest(m, _) => {
            let d = g.db.get(mana_card(g, m)?);
            if &*d.name == "Staff of Compleation" {
                Some((2, false))
            } else {
                // Elves of Deep Shadow's one ability deals damage; a Talisman's {C} is free
                (d.tags.has(Tag::Pain) && d.tags.has(Tag::Dork)).then_some((1, true))
            }
        }
        _ => None,
    }
}

/// does any use of `src`'s own ability cost life (so a lent ability that costs none is worth keeping)?
fn own_hurts(g: &Game, src: Source) -> bool {
    flat_cost(g, src).is_some()
}

/// City of Brass: 1 damage whenever it becomes tapped (its `on_tap_land` hook deals it)
fn brass_cost(g: &Game, src: Source) -> i32 {
    matches!(src, Source::Land(l) if &*g.db.get(g.perm(l).card()).name == "City of Brass" && !moon_land(g, l)) as i32
}

/// What a tap costs in life, as the life code would take it now
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Price {
    /// life paid as a cost (nominal: CR 119.4 asks for that much life)
    pub paid: i32,
    /// life really lost: doubled by Bloodletter or Gisela, none for damage that is prevented or a locked total
    pub loss: i32,
    /// the part of `loss` that can take the player to 0 (not damage under a floor: Angel's Grace, Serra's emblem)
    pub fatal: i32,
}

impl std::ops::Add for Price {
    type Output = Price;
    fn add(self, o: Price) -> Price {
        Price {
            paid: self.paid.saturating_add(o.paid),
            loss: self.loss.saturating_add(o.loss),
            fatal: self.fatal.saturating_add(o.fatal),
        }
    }
}

impl std::ops::Sub for Price {
    type Output = Price;
    fn sub(self, o: Price) -> Price {
        Price {
            paid: self.paid.saturating_sub(o.paid),
            loss: self.loss.saturating_sub(o.loss),
            fatal: self.fatal.saturating_sub(o.fatal),
        }
    }
}

pub(crate) fn price(g: &Game, p: PlayerId, (n, damage): (i32, bool)) -> Price {
    if n <= 0 {
        return Price::default();
    }
    if damage {
        let (loss, fatal) = crate::engine::life::self_damage(g, p, n);
        Price { paid: 0, loss, fatal }
    } else {
        let loss = crate::impls::t45_edgar::bloodletter(g, p, n);
        Price { paid: n, loss, fatal: loss }
    }
}

/// may p take mana that costs `c` in all? Life can't be paid that p hasn't got or can't lose, and the AI never takes
/// the mana that would take it to 0 or less
pub(crate) fn within(g: &Game, p: PlayerId, mut c: Price) -> bool {
    let reserved = LIFE_RESERVED.with(std::cell::Cell::get);
    if reserved > 0 && c != Price::default() {
        c = c + price(g, p, (reserved, false));
    }
    let pl = g.player(p);
    if c.paid > 0 && (pl.life_locked || pl.life < c.paid) {
        return false;
    }
    // (an AI seat takes its last life only where that does not lose it the game: `lands::guards_life`, Phyrexian Unlife)
    c.fatal <= 0
        || pl.life > c.fatal
        || !crate::impls::lands::guards_life(g, p)
        || crate::impls::tymna_cards::unlife(g, p)
            && !(pl.life <= 0 && crate::engine::repl::poison_ok(g, p) && pl.poison as i32 + c.fatal >= 10)
}

/// may p take mana that costs `cost` (life, is it damage) now?
fn affordable(g: &Game, p: PlayerId, cost: (i32, bool)) -> bool {
    within(g, p, price(g, p, cost))
}

/// the colours land l is lent: a "{T}: add one mana of any colour" or a basic land type's from another card
fn lent_colours(g: &Game, p: PlayerId, l: PermId, anyc: bool, dryad: bool, granted: Colors) -> Colors {
    let plain = moon_land(g, l);
    let leyline = !plain && !granted_cols_for(g, p, Colors::NONE, plain).is_empty();
    // (the engine has no timestamps: under Blood Moon only Abundant Growth's ability is left)
    if leyline || (!plain && (anyc || dryad)) || (!g.auras.is_empty() && any_colour_aura(g, l)) {
        Colors::from_letters("WUBRG")
    } else {
        granted_cols_for(g, p, granted, plain)
    }
}

/// are the coloured pips `col` (none: no) all colours another card lends land l, so its own ability need not make them?
fn lent_free(g: &Game, l: PermId, col: &str) -> bool {
    if col.is_empty() {
        return false;
    }
    let p = g.perm(l).owner;
    let dryad = !g.hooks.is_empty() && cardcode::dryad_colors(g, p);
    let lent = lent_colours(g, p, l, lands_any_colour(g, p), dryad, granted_cols(g));
    col.chars().all(|c| lent.has(c))
}

/// Does this pip require the land's own painful ability, rather than a painless granted ability?
fn painful_pip(g: &Game, l: PermId, c: char) -> bool {
    c != 'C' && !moon_land(g, l) && coloured_cost(g, l).is_some() && !lent_free(g, l, c.encode_utf8(&mut [0; 4]))
}

/// The life one tap of `src` costs for `n` mana, coloured pips `col` (the rest generic), made by its own ability
/// (`own`) or one lent to it: (life, is it damage). What planning, the can-pay checks and the payment all read.
fn source_cost(g: &Game, src: Source, own: bool, n: u32, col: &str) -> (i32, bool) {
    // Treasonous Ogre pays for each mana, and never taps
    if let Source::Perm(m) = src
        && own
        && mana_card(g, m).is_some_and(|c| &*g.db.get(c).name == "Treasonous Ogre")
    {
        return (3 * n as i32, false);
    }
    let brass = brass_cost(g, src);
    if brass > 0 {
        return (brass, true);
    }
    if !own {
        return (0, false);
    }
    let coloured = col.chars().any(|c| c != 'C');
    if let Some(c) = flat_cost(g, src) {
        return match src {
            Source::Land(l) if exigent_grant(g, l) && lent_free(g, l, col) => (0, false),
            _ => c,
        };
    }
    if !coloured {
        return (0, false);
    }
    match src {
        Source::Land(l) if col.chars().any(|c| painful_pip(g, l, c)) => coloured_cost(g, l).unwrap_or((0, false)),
        Source::Perm(m) if mana_card(g, m).is_some_and(|c| g.db.get(c).tag(Tag::Pain)) => (1, true),
        _ => (0, false),
    }
}

/// the pips a unit is asked for: the colours, {C}, and 'S' (mana that pays another source's activation cost, from a
/// source that needs none itself). An activation's cost is asked in marks of its own: 'S' and 'T' (generic) and the
/// lower-case colours
pub(crate) const PIPS: [char; 7] = ['W', 'U', 'B', 'R', 'G', 'C', 'S'];

/// the coloured pips of an activation's cost
pub(crate) const COST_PIPS: [char; 5] = ['w', 'u', 'b', 'r', 'g'];

/// how many of each pip (`PIPS`) `col` holds, the activation's coloured ones among the colours, and last how many of
/// all of them pay an activation
pub(crate) fn counts(col: &str) -> [u8; 8] {
    let mut r = [0u8; 8];
    col.chars().for_each(|c| count_pip(&mut r, c));
    r
}

/// `counts`, one pip more (`PIPS`: W U B R G C S, then the activation's)
#[inline]
fn count_pip(r: &mut [u8; 8], c: char) {
    let (colour, cost) = match c {
        'W' => (0, false),
        'U' => (1, false),
        'B' => (2, false),
        'R' => (3, false),
        'G' => (4, false),
        'C' => (5, false),
        'S' => (6, true),
        'T' => (7, false),
        'w' => (0, true),
        'u' => (1, true),
        'b' => (2, true),
        'r' => (3, true),
        'g' => (4, true),
        _ => return,
    };
    r[colour] = r[colour].saturating_add(1);
    if cost {
        r[7] = r[7].saturating_add(1);
    }
}

/// The colours, mana per tap (extras included) and shape of one ability of unit w: its own (`second` false; for a
/// `Shape::Lent` unit that is the lent one) or the one lent beside it. None: there is no such ability
pub(crate) fn ability(w: &Unit, second: bool) -> Option<(Colors, u32, Shape)> {
    if !second {
        Some((w.cols, w.amt, w.out_shape()))
    } else if w.lent_n == 0 {
        None
    } else {
        Some((w.lent, w.lent_n, Shape::Lent))
    }
}

/// can w's own ability make {C}? --- thanos: a {C} pip (colourless mana, not generic: Thanos's power-up) is paid only by
/// a unit whose mana really is {C}: one with no colours that stands for "any colour" in a colourless-identity deck (Mox
/// Diamond, a Treasure, floating `Kind::Any`) is coloured mana (E3a)
pub(crate) fn makes_c(g: &Game, w: &Unit) -> bool {
    match w.shape {
        Shape::OrC { .. } => true,        // the granted {C}{C}
        Shape::Convoke => false,          // (CR 702.51a: generic or a coloured pip)
        Shape::Lent => w.cols.is_empty(), // (only Damping Sphere leaves a lent ability no colour)
        _ => (w.cols.is_empty() && crate::impls::colourless::makes_colourless(g, w)) || pain_source(g, w.src),
    }
}

/// How many times over a filter land's two mana come (Nyxbloom Ancient): each of the two is one colour that many times,
/// so {B/R} then makes six {B}, six {R}, or three of each, never four and two
fn times_over(w: &Unit) -> Option<u32> {
    let act = w.act.filter(|a| w.shape == Shape::Filter && matches!(a.spec.makes, Makes::Either(_)))?;
    let f = act.amt / 2;
    (f > 1).then_some(f)
}

/// Can one tap of that ability of w make `n` mana that pays the pips `r` (`counts`), the rest of the `n` generic?
pub(crate) fn fits(g: &Game, w: &Unit, second: bool, n: u32, mut r: [u8; 8]) -> bool {
    let Some((cols, cap, shape)) = ability(w, second) else { return false };
    if n > cap || !second && (r[6] > 0 && !seeds(g, w) || r[7] > 0 && !pays_abilities(g, w)) {
        return false;
    }
    // (Nykthos: a mana of one colour makes it all that colour, and as much as the devotion to it)
    if let (false, Shape::Filter, Some(act)) = (second, w.shape, w.act)
        && act.per != [0; 5]
        && (0..5).any(|k| r[k] > 0 && n > u32::from(act.per[k]) + w.extra.total())
    {
        return false;
    }
    let x = w.extra;
    for (need, have) in r.iter_mut().zip(x.col) {
        *need = need.saturating_sub(have);
    }
    let coloured: u32 = r[..5].iter().map(|&k| u32::from(k)).sum();
    let c_pips = u32::from(r[5]);
    if coloured == 0 && c_pips == 0 {
        return true;
    }
    let (base, same) = (cap.saturating_sub(x.total()), u32::from(x.same));
    if base == 0 {
        return false;
    }
    if c_pips > 0 {
        // one ability makes {C} or coloured mana, not both; "mana of a type it produced" is {C} then too
        let c_base = if matches!(shape, Shape::OrC { .. }) { 2 } else { base };
        return coloured == 0 && if second { cols.is_empty() } else { makes_c(g, w) } && c_pips <= c_base + same;
    }
    let mut kinds = 0;
    for (k, &c) in WUBRG.iter().enumerate() {
        if r[k] > 0 {
            if !cols.has(c) {
                return false;
            }
            kinds += 1;
        }
    }
    if !second
        && let Some(f) = times_over(w)
        && r[..5].iter().map(|&k| u32::from(k).div_ceil(f)).sum::<u32>() > 2
    {
        return false;
    }
    match shape {
        // each mana of its own chosen separately; the extra of a type it produced copies one of them
        Shape::Free | Shape::Convoke | Shape::OrC { each: false } => coloured <= base + same && kinds <= base,
        Shape::One | Shape::Lent => kinds <= 1 && coloured <= base + same,
        Shape::Filter => false, // (`ability` gives the shape of what the activation makes)
        // whole sets of one mana of each colour, the few mana beyond them standing in for any of its colours
        Shape::Each | Shape::OrC { each: true } => {
            let sets = base / cols.count().max(1);
            let spare = base - sets * cols.count();
            let over: u32 = r[..5].iter().map(|&k| u32::from(k).saturating_sub(sets)).sum();
            over <= spare + same
        }
    }
}

/// the pips of `col` a tap of w makes itself: those its extra mana of a named colour does not pay
fn base_pips<'a>(w: &Unit, col: &'a str) -> std::borrow::Cow<'a, str> {
    if w.extra.col == [0; 5] {
        return col.into();
    }
    let mut left = w.extra.col;
    col.chars()
        .filter(|&c| match WUBRG.iter().position(|&x| x == c) {
            Some(k) if left[k] > 0 => {
                left[k] -= 1;
                false
            }
            _ => true,
        })
        .collect::<String>()
        .into()
}

/// can tapping `src` cost life at all (`source_cost` for any mana of either ability)? Asked once a unit, so that a
/// payment prices only the taps that can cost something
fn can_hurt(g: &Game, src: Source) -> bool {
    brass_cost(g, src) > 0
        || flat_cost(g, src).is_some()
        || match src {
            Source::Land(l) => coloured_cost(g, l).is_some(),
            Source::Perm(m) => mana_card(g, m).is_some_and(|c| {
                let d = g.db.get(c);
                d.tag(Tag::Pain) || &*d.name == "Treasonous Ogre"
            }),
            _ => false,
        }
}

/// the player who pays what tapping `src` costs
pub(crate) fn payer(g: &Game, src: Source) -> Option<PlayerId> {
    match src {
        Source::Land(l) | Source::RestrLand(l) | Source::Perm(l) | Source::Priest(l, _) | Source::LandAura(l) => {
            Some(g.perm(l).owner)
        }
        _ => None,
    }
}

/// the price of tapping w for `n` mana, pips `col`, with that ability
pub(crate) fn ability_price(g: &Game, w: &Unit, second: bool, n: u32, col: &str) -> Price {
    let col = real_pips(col);
    let base = base_pips(w, &col);
    let cost = source_cost(g, w.src, own_used_as(g, w, second, &base), n, &base);
    if cost.0 <= 0 {
        return Price::default();
    }
    payer(g, w.src).map_or_else(Price::default, |p| price(g, p, cost))
}

/// The ability of w that makes `n` mana with pips `col` for the least life (its own on a tie), and that price
pub(crate) fn cheapest(g: &Game, w: &Unit, n: u32, col: &str) -> Option<(Price, bool)> {
    let r = counts(col);
    let own = fits(g, w, false, n, r).then(|| ability_price(g, w, false, n, col));
    if w.lent_n == 0 {
        return own.map(|o| (o, false));
    }
    let lent = fits(g, w, true, n, r).then(|| ability_price(g, w, true, n, col));
    match (own, lent) {
        (Some(o), Some(l)) if l.loss < o.loss => Some((l, true)),
        (Some(o), _) => Some((o, false)),
        (None, l) => l.map(|l| (l, true)),
    }
}

/// Did a tap that paid `n` mana of unit w, coloured pips `col`, use the lent ability instead of the source's own? The
/// own one makes the pips it can; the lent one the others, and whatever the own one would charge life for.
pub fn uses_lent(g: &Game, w: &Unit, n: u32, col: &str) -> bool {
    if w.shape == Shape::Lent {
        return true;
    }
    if w.lent_n == 0 {
        return false;
    }
    if w.shape == Shape::Filter {
        return !col.contains(OWN_FILTER);
    }
    let col = &*real_pips(col);
    match cheapest(g, w, n, col) {
        Some((_, second)) => second,
        None => !col.chars().all(|c| if c == 'C' { makes_c(g, w) } else { w.cols.has(c) || w.extra.has(c) }),
    }
}

/// did that tap use the mana ability printed on the source, with its costs, rider and restriction? Under Emrakul's grant
/// the unit's first ability is the granted {C}{C} and the land's own is beside the lent ones
fn own_used(g: &Game, w: &Unit, n: u32, col: &str) -> bool {
    own_used_as(g, w, uses_lent(g, w, n, col), &base_pips(w, &real_pips(col)))
}

/// the life unit w's tap for `n` mana, coloured pips `col`, costs: (life, is it damage)
fn life_cost(g: &Game, w: &Unit, n: u32, col: &str) -> (i32, bool) {
    source_cost(g, w.src, own_used(g, w, n, col), n, &base_pips(w, &real_pips(col)))
}

/// how much tapping this unit's creature costs p's attack: a creature that only has mana lent to it (Cryptolith Rite,
/// Paradise Mantle) or an animated land weighs its power; other lands, rocks and mana creatures weigh nothing
pub fn attack_weight(g: &Game, src: Source) -> u32 {
    let m = match src {
        Source::Perm(m) => m,
        Source::Land(l) => match animated_body(g, l) {
            Some(m) => m,
            None => return 0,
        },
        _ => return 0,
    };
    if lent_attacker(g, m) { 1 + crate::engine::values::epow(g, m).max(0) as u32 } else { 0 }
}

/// `attack_weight` of unit w's tap: none where its mana comes from an ability with no {T} (Foraging Wickermaw), which
/// leaves the creature to attack
pub(crate) fn unit_attack(g: &Game, w: &Unit) -> u32 {
    let free = |a: &Act| !a.spec.tap && matches!(a.spec.plain, crate::engine::activation::Plain::None);
    if w.lent_n == 0 && w.act.is_some_and(free) { 0 } else { attack_weight(g, w.src) }
}

/// is creature m one that attacks, with no mana ability of its own to be kept for?
fn lent_attacker(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    let own = x.data.get(DataKey::Manatok).is_some()
        || x.cd.is_some_and(|c| {
            let t = &g.db.get(c).tags;
            t.has(Tag::Rock) || t.has(Tag::Dork)
        });
    !own && !x.noatk && g.is_creature(m)
}

/// `attack_weight` of creature m, its power already read
pub fn attack_weight_of(g: &Game, m: PermId, power: i32) -> u32 {
    if lent_attacker(g, m) { 1 + power.max(0) as u32 } else { 0 }
}

/// the Sphere and the Ancient see what a land's activation makes as any other tap
#[inline(never)]
fn adjust_land_act(g: &Game, p: PlayerId, l: PermId, a: &mut Act, nyx: u32) {
    let made = a.amt;
    if made >= 2 && hooks::land_colorless(g, p, l, made) {
        (a.cols, a.amt, a.shape, a.per) = (Colors::NONE, 1, Shape::Free, [0; 5]);
    }
    if nyx > 1 {
        if made < 2 && hooks::land_colorless(g, p, l, made * nyx) {
            (a.cols, a.amt, a.shape, a.per) = (Colors::NONE, 1, Shape::Free, [0; 5]);
        } else {
            a.triple(nyx);
        }
    }
}

fn units(g: &Game, p: PlayerId, convoke: bool, manual: bool, pay_for: Option<CardId>) -> Vec<Unit> {
    units_with(g, p, convoke, manual, pay_for, None)
}

/// `units`, permanent `again` counted as untapped (for an ability that untaps it: `untap_units`)
fn units_with(
    g: &Game,
    p: PlayerId,
    convoke: bool,
    manual: bool,
    pay_for: Option<CardId>,
    again: Option<PermId>,
) -> Vec<Unit> {
    let pl = g.player(p);
    let ident = pl.ident;
    let mut u = vec![];
    let anyc = lands_any_colour(g, p);
    let hooked = !g.hooks.is_empty();
    let moon = hooked && cardcode::blood_moon(g);
    let dryad = hooked && cardcode::dryad_colors(g, p);
    let granted = granted_cols(g); // Urborg / Yavimaya
    let nyx = if hooked { crate::impls::t45_chulane_kinnan::nyxbloom_factor(g, p) } else { 1 };
    let mut whole: Vec<PermId> = vec![]; // lands whose mana Nyxbloom Ancient has been counted for already
    // Collector Ouphe: no mana ability of an artifact works, an artifact land's (Mycosynth Lattice: every land's) either
    let no_art_mana = hooked && hooks::total_count(g, Event::NoArtifactMana, p) != 0;
    for (l, body) in mana_lands(g, p) {
        let land = g.perm(l);
        if g.perm(body).tapped || (no_art_mana && (is_artifact_perm(g, l) || is_artifact_perm(g, body))) {
            continue;
        }
        if crate::engine::combat::tap_sick(g, body) {
            continue; // a creature land is summoning sick: no {T} ability, its mana included
        }
        if body != l && !g.auras.is_empty() && cardcode::locked(g, body, "noact") {
            continue;
        }
        let t = &g.db.get(land.card()).tags;
        // Blood Moon: a plain Mountain with no abilities of its own (the board-wide check was made above)
        let plain = moon && !BASIC_NAMES.contains(&&*g.db.get(land.card()).name);
        // it lost all its abilities (an Elk): only what another card lends it is left
        let lost = land.neutered || g.perm(body).neutered;
        // the ability another card lends it: any colour (Leyline, Lantern, Dryad, Abundant Growth) or a type's colour
        let lent = lent_colours(g, p, l, anyc, dryad, granted);
        let brass = brass_cost(g, Source::Land(l));
        if brass > 0 && !affordable(g, p, (brass, true)) {
            continue; // City of Brass: any tap of it would be the AI's death
        }
        // its own ability: none for a restricted land paying for something else (Mishra's Workshop), for a fetch land,
        // or when the life it costs can't be paid
        let flat = flat_cost(g, Source::Land(l));
        let usable = !lost
            && (plain || restr_ok_for(g, p, pay_for, g.db.get(land.card()).mana_restr))
            && flat.is_none_or(|c| affordable(g, p, c));
        let spec = if plain || lost { None } else { g.db.get(land.card()).activation };
        let mut amt = land_amt(g, p, l, plain);
        if lost || !plain && (no_mana_ability(t, &g.db.get(land.card()).name) || !usable) {
            amt = 0;
        }
        // what triggers add to whatever it taps for (Crypt Ghast): not mana the land produced, so it is put on the units
        // once Damping Sphere has looked (`Unit::add_extra`)
        let bonus = if hooked { hooks::land_extra(g, p, l) } else { Extra::NONE };
        let (mut lent, mut lent_n) = (lent, i32::from(!lent.is_empty()));
        let mut cols = match spec.map(|s| s.plain) {
            Some(Plain::Tagged(c)) => Colors::from_letters(c),
            Some(_) => Colors::NONE,
            None => land_cols(g, p, l, false, moon, false),
        };
        let mut act = match spec {
            None => None,
            Some(s) => act_of(g, p, Some(l), s, pay_for, manual),
        };
        if !plain && !coloured_cost(g, l).is_none_or(|c| affordable(g, p, c)) {
            cols = Colors::NONE; // only its free {C}
        }
        // Damping Sphere: a tap for two or more mana makes one {C} instead, whichever ability tapped it
        if hooked && amt >= 2 && hooks::land_colorless(g, p, l, amt as u32) {
            cols = Colors::NONE;
            amt = 1;
        }
        if hooked && !lent.is_empty() && lent_n >= 2 && hooks::land_colorless(g, p, l, lent_n as u32) {
            (lent, lent_n) = (Colors::NONE, 0);
            if amt <= 0 {
                (cols, amt) = (Colors::NONE, 1);
            }
        }
        if hooked && let Some(a) = &mut act {
            adjust_land_act(g, p, l, a, nyx);
        }
        // Under Damping Sphere and Nyxbloom Ancient: a tap for one mana is a tap for three, which the Sphere makes one
        // {C} (CR 616.1f: it applies once it can), not tripled again. A tap for two or more the Sphere makes {C} first
        // (above), and the Ancient triples that (`adjust_mana`); a one-mana ability beside it can only make one {C}
        let mut free_c = false;
        if hooked && nyx > 1 && hooks::land_colorless(g, p, l, nyx) {
            let lends = !lent.is_empty() && lent_n > 0;
            (lent, lent_n) = (Colors::NONE, i32::from(lends));
            if land_amt(g, p, l, plain) < 2 {
                (cols, amt) = (Colors::NONE, amt.min(1));
                whole.push(l);
                free_c = lends; // (the lent ability makes that {C} without the land's own costs)
                lent_n = 0; // already represented by the main Lent unit
            }
        }
        let amt = amt.max(0) as u32;
        // several mana from one land: all one colour (Lotus Field), or one of each colour of its pair (a Karoo). Only
        // its own tagged colours: a land turned any-colour by a card's rule stays free
        let shape = if free_c && can_hurt(g, Source::Land(l)) {
            Shape::Lent
        } else if amt >= 2 && !plain && cardcode::land_colors(g, p, l).is_none() {
            let printed = t.int(Tag::Amt).unwrap_or(1).max(0) as u32;
            shape_of(t, t.str(Tag::C).unwrap_or("C"), cols, printed, amt, true)
        } else {
            Shape::Free
        };
        let own = match act {
            None => Unit::shaped(Source::Land(l), cols, amt, shape),
            Some(_) => with_act(Source::Land(l), cols, amt, shape, act),
        };
        let (lent_n, hurts) = (lent_n as u32, flat.is_some() || (manual && own_restricted(g, Source::Land(l))));
        // Eldrazi Temple, Shrine of the Forsaken Gods: a second ability, {T}: Add {C}{C}, spent only on what it names. Not
        // under Blood Moon (`plain`), with Emrakul's grant (an unrestricted {C}{C} already), under Damping Sphere (one {C},
        // no better than the first ability: E3-L7), or while the Shrine's seven lands are not there. The AI taps the land
        // once, for the restricted {C}{C} when it pays for something it may, else the plain {C}; a person is offered both
        if !plain
            && !lost
            && !exigent_grant(g, l)
            && let Some((r, need)) = crate::impls::colourless::restricted_cc(&g.db.get(land.card()).name)
            && crate::impls::lands::count(g, p) >= need
            && !(hooked && hooks::land_colorless(g, p, l, 2))
        {
            let mut cc = Unit::free(Source::RestrLand(l), Colors::NONE, 2);
            if manual {
                let mut own = lend(own, lent, lent_n, hurts);
                own.add_extra(bonus);
                cc.add_extra(bonus);
                u.push(own);
                u.push(cc);
                continue;
            }
            // (also for the ability of a colourless Eldrazi a person is paying for)
            let ability = r == Restr::ColorlessEldrazi
                && ability_of(g, p).is_some_and(|m| crate::impls::colourless::eldrazi_permanent(g, m));
            if ability || restr_ok_for(g, p, pay_for, r) {
                let mut w = lend(cc, lent, lent_n, false);
                w.add_extra(bonus);
                u.push(w);
                continue;
            }
        }
        // (an Ancient Tomb whose damage can't be taken, with no ability lent it, is no source at all; any other land that
        // makes nothing now keeps a unit of 0)
        let tomb = t.has(Tag::Tomb);
        let units = land_units(g, p, own, lent, lent_n, hurts, hooked, manual).into_iter().map(|mut w| {
            w.add_extra(bonus);
            w
        });
        u.extend(units.filter(|w| w.amt > 0 || !tomb));
    }
    if !g.auras.is_empty() {
        land_aura_units(g, p, &mut u);
    }
    let rite = has(g, p, Tag::Rite);
    for &m in &pl.perms {
        let x = g.perm(m);
        // (a tapped permanent still activates an ability with no {T} in its cost: Foraging Wickermaw)
        let needs_tap = || x.cd.is_none_or(|c| g.db.get(c).activation.is_none_or(|s| s.tap));
        if x.tapped && needs_tap() && again != Some(m) || x.phased || (no_art_mana && is_artifact_perm(g, m)) {
            continue;
        }
        if !g.auras.is_empty() && cardcode::locked(g, m, "noact") {
            continue; // Arrest, Encrust: no mana abilities either
        }
        if x.neutered {
            continue; // it lost all its abilities (an Elk): no mana from its own text (a granted one is `granted_mana`)
        }
        let Some(c) = x.cd else {
            if let Some(Val::Str(cols)) =
                x.data.get(DataKey::Manatok).filter(|_| !crate::engine::combat::tap_sick(g, m))
            {
                u.push(Unit::free(Source::Perm(m), Colors::from_letters(cols), 1));
            } else if (x.ttypes.contains(&"scion") || x.ttypes.contains(&"spawn"))
                && !(mana_granted(g, m, rite) && !crate::engine::combat::tap_sick(g, m))
            {
                u.push(Unit::free(Source::Scion(m), Colors::NONE, 1));
            }
            continue;
        };
        let d = g.db.get(c);
        let t = &d.tags;
        if t.has(Tag::Chromemox) {
            // Chrome Mox: one mana of the imprinted card's colours (none if nothing imprinted)
            if !no_art_mana && !x.colors.is_empty() {
                u.push(Unit::free(Source::Perm(m), x.colors, 1));
            }
            continue;
        }
        if let Some(spec) = d.activation {
            let sick = d.types.has(crate::cards::Types::CREATURE) && spec.tap && crate::engine::combat::tap_sick(g, m);
            if sick {
                continue;
            }
            // its plain ability (Prismatic Lens's {C}, Hydro-Channeler's restricted {U})
            let (cols, amt) = match spec.plain {
                Plain::Colorless => (Colors::NONE, 1),
                Plain::Tagged(c) if manual || restr_ok_for(g, p, pay_for, d.mana_restr) => (Colors::from_letters(c), 1),
                _ => (Colors::NONE, 0),
            };
            let act = act_of(g, p, Some(m), spec, pay_for, manual);
            if amt > 0 || act.is_some() {
                // (an ability with no {T} is offered as many times as it may be activated)
                let times = uses_left(g, Some(m), spec);
                u.extend((0..times).map(|_| with_act(Source::Perm(m), cols, amt, Shape::Free, act)));
            }
        } else if let Some(rock) = t.str(Tag::Rock).filter(|_| !mana_through_others(g, c)) {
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
                    for l in crate::impls::lands::controlled(g, q) {
                        cols = cols.union(land_colors_could(g, q, l));
                    }
                }
            }
            if &*d.name == "Mox Amber" {
                cols = legend_colours(g, p);
                if cols.is_empty() {
                    continue; // no legendary creature or planeswalker, or only colorless ones
                }
            }
            // a Talisman's coloured mana, a Staff of Compleation: not at the price of the AI's life
            if t.has(Tag::Pain) && !affordable(g, p, (1, true)) {
                cols = Colors::NONE;
            }
            if amt > 0 && flat_cost(g, Source::Perm(m)).is_none_or(|c| affordable(g, p, c)) {
                // Gilded Lotus: all of it one colour
                let shape = shape_of(t, col, cols, a.parse().unwrap_or(1), amt, true);
                u.push(Unit::shaped(Source::Perm(m), cols, amt, shape));
            }
        } else if let Some(dork) = t.str(Tag::Dork).filter(|_| !crate::engine::combat::tap_sick(g, m)) {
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
            if amt > 0 && flat_cost(g, Source::Perm(m)).is_none_or(|c| affordable(g, p, c)) {
                // Sanctum Weaver, Wirewood Channeler: X mana of any one colour
                let shape = if each && cols.count() == amt && amt >= 2 {
                    Shape::Each
                } else {
                    shape_of(t, dork, cols, 1, amt, false)
                };
                u.push(Unit::shaped(Source::Perm(m), cols, amt, shape));
            }
        } else if &*d.name == crate::impls::mikaeus_cards::PRIEST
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
        } else if &*d.name == crate::impls::mikaeus_cards::DARK_RITES
            && !crate::engine::combat::tap_sick(g, m)
            && (manual || !crate::human::is_human(g, p))
            && (manual || restr_ok_for(g, p, pay_for, d.mana_restr))
        {
            // "{T}, Sacrifice another creature: Add {B}{B}{B}": as the Priest's, a unit for what it would sacrifice
            let taken: Vec<_> = u
                .iter()
                .filter_map(|w| match w.src {
                    Source::Priest(_, s) => Some(s),
                    _ => None,
                })
                .collect();
            for a in crate::impls::mikaeus_cards::rites_fodder(g, p, m, manual, &taken) {
                u.push(Unit::free(Source::Priest(m, a), Colors::from_letters("B"), 3));
            }
        } else if &*d.name == crate::impls::tymna_cards::ELDER {
            u.extend(crate::impls::tymna_cards::elder_mana(g, m, p));
        } else if &*d.name == crate::impls::newcards_b::MARVIN && !crate::engine::combat::tap_sick(g, m) {
            let act = marvin_activation(g, p, m, pay_for, manual);
            match marvin_mana(g, p, m) {
                Some(unit) => u.push(Unit { act: act.map(kept), ..unit }),
                None if act.is_some() => u.push(with_act(Source::Perm(m), Colors::NONE, 0, Shape::Free, act)),
                None => {}
            }
        }
    }
    granted_mana(g, p, rite, manual, &mut u);
    if crate::impls::t6_blue::rain_of_filth_active(g, p) {
        // --- card-models-2: Rain of Filth: every land p controls, tapped or not, can be sacrificed for {B}
        for &l in pl.lands.iter().filter(|&&l| !g.perm(l).phased) {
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
    let tre_shape = if tre_amt >= 2 { Shape::One } else { Shape::Free };
    for _ in 0..tre.min(1000) {
        u.push(Unit::shaped(Source::Treasure, Colors::ALL, tre_amt, tre_shape));
    }
    if hooked {
        u = adjust_mana(g, p, u, &whole);
    } else {
        u.extend(cardcode::hand_mana(g, p)); // Spirit Guides need no hooked permanent
    }
    // floating mana, at most 1000 of each entry (the same doubling boards float billions); restricted mana only where
    // it may be spent
    for m in pl.mana.iter() {
        if restr_ok_for(g, p, pay_for, m.key.restr) {
            let cols = m.key.kind.cols();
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
                        || animated_land(g, m).is_some_and(|l| w.src == Source::Land(l))
                        || matches!(w.src, Source::Priest(pm, s) if pm == m || s == crate::impls::mikaeus_cards::Sac::Perm(m))
                })
            {
                let cols = crate::engine::values::colors_of(g, m);
                u.push(Unit::shaped(Source::Perm(m), cols, 1, Shape::Convoke));
            }
        }
    }
    // a permanent that sacrifices to make its mana; an ability lent to it makes it with no sacrifice (Gilded Goose
    // under Cryptolith Rite), so that one is what the automatic payments tap
    for w in &mut u {
        if matches!(w.src, Source::Perm(_)) && sacrificed_by(g, w.src).is_some() {
            if manual || w.lent_n == 0 {
                w.last = true;
            } else {
                *w = Unit { cols: w.lent, amt: w.lent_n, shape: Shape::Lent, lent: Colors::NONE, lent_n: 0, ..*w };
            }
        }
    }
    if !g.keep_untapped.is_empty() {
        // a combo piece that must stay untapped is no mana source, by its own ability or another's (Relic of Legends,
        // Enduring Vitality add theirs through `extra_mana`)
        u.retain(|w| match w.src {
            Source::Perm(m) | Source::Scion(m) | Source::Priest(m, _) => !g.keep_untapped.contains(&m),
            Source::Land(l) => animated_body(g, l).is_none_or(|m| !g.keep_untapped.contains(&m)),
            _ => true,
        });
    }
    if again.is_none() {
        untap_units(g, p, &mut u, manual, pay_for);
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

/// the permanent whose ability is being paid for, if any: a person's pool knows it (`Spending::Perm`), and a card's
/// code says it (`for_ability`)
pub(crate) fn ability_of(g: &Game, p: PlayerId) -> Option<PermId> {
    match g.player(p).pool.spending {
        Some(crate::human::mana::Spending::Perm(m)) => Some(m),
        Some(crate::human::mana::Spending::Card(_)) => None,
        None => g.paying_ability.filter(|x| x.0 == p).map(|x| x.1),
    }
}

/// `f` with the activated ability of permanent m as what is being paid for
pub(crate) fn for_ability<T>(g: &mut Game, m: PermId, f: impl FnOnce(&mut Game) -> T) -> T {
    let prev = g.paying_ability.replace((g.perm(m).owner, m));
    let r = f(g);
    g.paying_ability = prev;
    r
}

/// `f` pays a tax or a trigger, not the activation cost of an ability: no mana kept for abilities pays it (rule 106.6),
/// and an activation around it is as it was afterwards
pub(crate) fn not_for_ability<T>(g: &mut Game, f: impl FnOnce(&mut Game) -> T) -> T {
    let prev = g.paying_ability.take();
    let r = f(g);
    g.paying_ability = prev;
    r
}

/// May mana with restriction `r` pay for the ability of permanent m?
pub(crate) fn may_pay_ability(g: &Game, r: Restr, m: PermId) -> bool {
    match r {
        Restr::None | Restr::NotNonartifact => true,
        Restr::CreatureSpellOrAbility | Restr::CreatureAbility => g.is_creature(m),
        Restr::ColorlessEldrazi => crate::impls::colourless::eldrazi_permanent(g, m),
        // Avengers Tower: "a Hero spell or ... an ability of a Hero source" (the other subtype lands name spells only)
        Restr::Subtype("hero") => crate::engine::values::has_type(g, m, "hero"),
        _ => false,
    }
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

thread_local! {
    /// life the payment being planned has already committed beside its mana (a Phyrexian or K'rrik symbol paid in life,
    /// another life cost): `within` counts it with what the taps themselves cost
    static LIFE_RESERVED: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// puts the reservation back when the check ends, even by a panic
pub(crate) struct LifeGuard(i32);

impl Drop for LifeGuard {
    fn drop(&mut self) {
        LIFE_RESERVED.with(|c| c.set(self.0));
    }
}

pub(crate) fn reserve_life(n: i32) -> LifeGuard {
    LifeGuard(LIFE_RESERVED.with(|x| x.replace(n)))
}

/// The spell being paid for, as the mana colour hooks see it: the one a read-only check is asking about, else
/// `Game::pay_for`.
#[inline]
pub fn paying(g: &Game) -> Option<CardId> {
    PAY_PEEK.with(|c| c.get()).unwrap_or(g.pay_for)
}

/// The sources a person's automatic payment may tap: the abilities with no restriction (a lent one among them), none
/// that sacrifices a land (Rain of Filth) or an artifact (Priest of Yawgmoth), and no floating mana (the person's pool is
/// asked for that)
pub(crate) fn auto_units(g: &Game, p: PlayerId, pay_for: Option<CardId>) -> Vec<Unit> {
    let _spell = PeekGuard(PAY_PEEK.with(|x| x.replace(Some(pay_for))));
    let mut u = units(g, p, false, false, pay_for);
    u.retain(|w| !matches!(w.src, Source::Pool(_) | Source::SacLand(_) | Source::Priest(..)));
    u
}

pub(crate) fn restr_ok_for(g: &Game, p: PlayerId, pay_for: Option<CardId>, r: Restr) -> bool {
    if pay_for.is_none()
        && let Some(m) = ability_of(g, p)
    {
        return may_pay_ability(g, r, m);
    }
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
        Restr::DarkRites => spell()
            .is_some_and(|d| ["vampire", "cleric", "demon"].iter().any(|t| d.has_subtype(t)) || d.has_kw("changeling")),
        Restr::CreatureType(t) => {
            pay_for.is_some_and(|c| g.db.get(c).creature && crate::impls::galadriel::card_is(g, p, c, t))
        }
        Restr::CreatureSpell | Restr::CreatureSpellOrAbility => spell().is_some_and(|d| d.creature),
        Restr::CreatureAbility => false,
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
        "Shang-Chi, Master of Kung Fu" => Restr::CreatureAbility,
        crate::impls::mikaeus_cards::DARK_RITES => Restr::DarkRites,
        _ => Restr::None,
    }
}

/// mana locks and bonuses from card code (Karn + Lattice, Collector Ouphe, Cursed Totem, Kinnan, Urza), and
/// Elvish Spirit Guide in hand. Python's `CI.adjust_mana`.
fn adjust_mana(g: &Game, p: PlayerId, mut u: Vec<Unit>, whole: &[PermId]) -> Vec<Unit> {
    if hooks::total_count(g, Event::ManaLock, p) != 0 {
        return vec![];
    }
    if hooks::total_count(g, Event::NoCreatureMana, p) != 0 {
        u.retain(|w| match w.src {
            Source::Perm(m) | Source::Priest(m, _) => !g.is_creature(m),
            Source::Land(l) => animated_body(g, l).is_none() && !g.is_creature(l),
            _ => true,
        });
    }
    // --- Tiers 4/5 (chulane-kinnan): Nyxbloom Ancient triples what a tapped permanent makes (before Kinnan's extra)
    let nyx = crate::impls::t45_chulane_kinnan::nyxbloom_factor(g, p);
    // one mana of several colours made into more is more of that one colour
    let one_colour = |w: &mut Unit| {
        if w.base() == 1 && w.cols.count() > 1 && w.shape == Shape::Free {
            w.shape = Shape::One;
        }
    };
    // (an ability with no {T} in its cost is no tap for mana: nothing that looks for a tap sees it)
    let no_tap = |w: &Unit| matches!(w.act, Some(a) if w.shape == Shape::Filter && !a.spec.tap);
    let triple = |w: &mut Unit| {
        if nyx > 1
            && !no_tap(w)
            && !matches!(w.src, Source::Land(l) if whole.contains(&l))
            && (crate::impls::t45_chulane_kinnan::tapped_source(w.src)
                || matches!(w.src, Source::Priest(..) | Source::RestrLand(_)))
        {
            // A one-mana lent ability replaced by the Sphere after Nyxbloom already makes its final {C}.
            let damped = matches!(w.src, Source::Land(l) if hooks::land_colorless(g, p, l, nyx));
            // only what the permanent itself makes: the extra mana of a trigger is added as it was
            let x = w.extra.total();
            if w.amt.saturating_sub(x) == 1 {
                one_colour(w);
            }
            if w.amt > 0 && !(damped && w.shape == Shape::Lent && w.cols.is_empty()) {
                w.amt = w.amt.saturating_sub(x).saturating_mul(nyx).saturating_add(x);
            }
            if w.lent_n > 0 && !(damped && w.lent.is_empty()) {
                w.lent_n = w.lent_n.saturating_sub(x).saturating_mul(nyx).saturating_add(x);
            }
            // (a land's activated ability was looked at with its Damping Sphere, in `units`)
            if let Some(act) = w.act
                && matches!(w.src, Source::Perm(_))
            {
                let mut a = *act;
                a.triple(nyx);
                w.act = Some(kept(a));
            }
        }
    };
    u.iter_mut().for_each(triple);
    // the mana abilities that trigger off a tap: Kinnan's (a nonland permanent) and Badgermole Cub's (a creature)
    let bonus = hooks::total_count(g, Event::NonlandManaBonus, p);
    let cubs = cub_count(g, p);
    let tap_triggers = |w: &mut Unit| {
        if no_tap(w) {
            return;
        }
        // (Kinnan adds one mana of a type the permanent produced: a sacrifice that made none triggers nothing, CR 106.12a)
        if bonus != 0
            && !(matches!(w.src, Source::Priest(..)) && w.amt == 0)
            && matches!(w.src, Source::Perm(_) | Source::Priest(..) | Source::Treasure)
        {
            w.add_extra(Extra { col: [0; 5], same: bonus.clamp(0, 255) as u8 });
        }
        // Badgermole Cub: "Whenever you tap a creature for mana, add an additional {G}", once per Cub
        let creature = cubs > 0
            && match w.src {
                Source::Perm(m) | Source::Priest(m, _) => g.is_creature(m),
                Source::Land(l) | Source::RestrLand(l) => animated_body(g, l).is_some() || g.is_creature(l),
                _ => false,
            };
        if creature {
            let mut x = Extra::NONE;
            x.add_colour('G', cubs);
            w.add_extra(x);
        }
    };
    if bonus != 0 || cubs > 0 {
        u.iter_mut().for_each(tap_triggers);
    }
    // Forsaken Monument: "Whenever you tap a permanent for {C}, add an additional {C}." A triggered mana ability, so once per
    // tap whatever the amount made, after Nyxbloom (which replaces only the tapped permanent's own mana: the extra is never
    // tripled) and beside Kinnan's extra (a separate trigger off the same tap). Not for a unit that makes nothing (Dark
    // Depths), an own ability that can make a colour (a painland, an `OrC` unit: proposed limit E3-L3), a Treasure or
    // Priest, a sacrifice (Scion, Spawn) or convoke
    let monuments = crate::impls::colourless::monument_count(g, p);
    if monuments > 0 {
        for w in &mut u {
            // (an activated ability that makes {C}: the Damping Sphere's)
            if let Some(act) = w.act
                && act.cols.is_empty()
                && act.spec.makes != Makes::Untapped
                && matches!(w.src, Source::Land(_) | Source::Perm(_))
            {
                w.act = Some(kept(Act { amt: act.amt + monuments, ..*act }));
            }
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
            // a creature tapped for an ability one of these gave it is tapped for mana like any other
            if (bonus != 0 || cubs > 0) && g.perm(src).cd.is_some_and(|c| GRANTS_TAP.contains(&&*g.db.get(c).name)) {
                extra.iter_mut().for_each(tap_triggers);
            }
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
    // (a unit that shows its activated ability makes what that makes: each was looked at above on its own)
    for w in &mut u {
        if let (Shape::Filter, Some(act)) = (w.shape, w.act) {
            w.amt = act.amt.saturating_add(w.extra.total());
        }
    }
    u
}

/// the `extra_mana` cards that give creatures a "{T}: Add" ability (the others' units are their own abilities, which no
/// creature is "tapped for mana" by: Relic of Legends, Urza, Treasonous Ogre)
const GRANTS_TAP: [&str; 4] = ["Rishkar, Peema Renegade", "Enduring Vitality", "Joraga Treespeaker", "Tyvar Kell"];

/// p's live Badgermole Cubs
fn cub_count(g: &Game, p: PlayerId) -> i32 {
    let Some(cub) = g.db.id("Badgermole Cub") else { return 0 };
    let live = |&&m: &&PermId| {
        let x = g.perm(m);
        x.cd == Some(cub) && x.owner == p && x.on_bf && !x.phased && !x.neutered
    };
    g.hooks.iter().filter(live).count() as i32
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

/// a source whose coloured mana hurts but which also has a painless {C} of its own: a pain land, Grand Coliseum,
/// Voldaren Estate (`coloured_cost`), a Talisman (not Elves of Deep Shadow, whose one ability is coloured)
pub(crate) fn pain_source(g: &Game, src: Source) -> bool {
    match src {
        Source::Land(l) => coloured_cost(g, l).is_some() && !moon_land(g, l) && !exigent_grant(g, l),
        Source::Perm(m) => mana_card(g, m).is_some_and(|c| {
            let t = &g.db.get(c).tags;
            t.has(Tag::Pain) && !t.has(Tag::Dork)
        }),
        _ => false,
    }
}

const WUBRG: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// what a tap of a source for mana gives up for good
#[derive(Clone, Copy)]
pub(crate) enum Gives {
    Treasure,
    /// the permanent itself (an Eldrazi Scion, Lotus Petal, Black Lotus)
    Itself(PermId),
    /// an artifact, to Priest of Yawgmoth
    Artifact,
    /// a land, to Rain of Filth
    Land,
    /// a Food (Gilded Goose)
    Food,
    /// a card in hand (a Spirit Guide, exiled)
    Card(CardId),
}

/// The one list of the sources that give something up as they make mana: each is a last resort for the planner
/// (`Unit::last`), and a person is asked before the automatic payment takes one
pub(crate) fn sacrificed_by(g: &Game, src: Source) -> Option<Gives> {
    match src {
        Source::Treasure => Some(Gives::Treasure),
        Source::Scion(m) => Some(Gives::Itself(m)),
        Source::Priest(..) => Some(Gives::Artifact),
        Source::SacLand(_) => Some(Gives::Land),
        Source::HandCard(c) => Some(Gives::Card(c)),
        Source::Perm(m) => match &*g.db.get(g.perm(m).cd?).name {
            "Lotus Petal" | "Black Lotus" => Some(Gives::Itself(m)),
            _ if g.db.get(g.perm(m).cd?).activation.is_some_and(|s| s.gives == ActGives::Itself) => {
                Some(Gives::Itself(m))
            }
            "Gilded Goose" => Some(Gives::Food),
            _ => None,
        },
        _ => None,
    }
}

/// at this life or less after paying, life comes before what is sacrificed
const LOW_LIFE: i32 = 5;

/// how good a payment is, the smallest first: (does it leave the payer at `LOW_LIFE` or less, then the last resorts used
/// up and the life lost — the other way round at low life)
pub(crate) type CostKey = (bool, i64, i64);

pub(crate) fn cost_key(g: &Game, who: Option<PlayerId>, lr: u32, c: Price) -> CostKey {
    let life = who.map(|p| g.player(p).life);
    // (damage under a floor stops at 1 life: `Price::fatal` is the rest of the loss)
    let lost = match life {
        Some(life) if c.loss > c.fatal => c.loss.min(life.saturating_sub(1)).max(c.fatal),
        _ => c.loss,
    };
    let low = life.is_some_and(|life| life.saturating_sub(lost) <= LOW_LIFE);
    let (lr, loss) = (i64::from(lr), i64::from(lost));
    if low { (true, loss, lr) } else { (false, lr, loss) }
}

/// may the mana of w pay the cost of a mana ability? Not mana only spells may use, or a creature's help to cast
/// (convoke). (Castle Garenbrig's pays a creature's only: `activation_order`)
pub(crate) fn pays_abilities(g: &Game, w: &Unit) -> bool {
    match w.shape {
        Shape::Convoke => return false,
        Shape::Lent => return true, // (the lent ability has none of the source's restrictions)
        _ => {}
    }
    if let (Shape::Filter, Some(act)) = (w.shape, w.act) {
        return matches!(act.spec.restr, Restr::None | Restr::NotNonartifact | Restr::CreatureSpellOrAbility);
    }
    match w.src {
        Source::RestrLand(_) => false,
        Source::Pool(k) => matches!(k.restr, Restr::None | Restr::NotNonartifact),
        src => matches!(source_restr(g, src), Restr::None | Restr::NotNonartifact),
    }
}

/// may the mana of w pay the first activation of a payment (the pip 'S')? Not mana that needs activating itself
pub(crate) fn seeds(g: &Game, w: &Unit) -> bool {
    w.shape != Shape::Filter && pays_abilities(g, w)
}

/// the mana unit w adds to `units` net of what activating it costs: the more of what its plain ability makes, and what
/// its activated one makes over its cost (nothing without other mana to pay it)
pub(crate) fn net_amt(g: &Game, units: &[Unit], w: &Unit) -> u32 {
    let lent = w.lent_n;
    let plain = if w.shape == Shape::Filter { lent } else { w.amt.max(lent) };
    let Some(act) = w.act else { return plain };
    let other = |x: &Unit| x.src != w.src && seeds(g, x);
    let made = activated(w).amt.saturating_sub(act.cost());
    if act.cost() == 0 || units.iter().any(other) { plain.max(made) } else { plain }
}

/// what a planned unit's colours hold besides the pips of the cost: the marks of the activations it pays for ('S', 'T',
/// the lower-case colours) and `OWN_FILTER` (this source's activated ability is the one tapped)
pub(crate) const OWN_FILTER: char = 'F';

/// is `c` a mark of mana paying an activation's cost?
pub(crate) fn activation_pip(c: char) -> bool {
    matches!(c, 'S' | 'T') || COST_PIPS.contains(&c)
}

/// the colours of the pips `col` pays, an activation's coloured ones among them; the generic marks aside
pub(crate) fn real_pips(col: &str) -> std::borrow::Cow<'_, str> {
    if !col.contains(['S', 'T', OWN_FILTER]) && !col.contains(COST_PIPS) {
        return col.into();
    }
    col.chars()
        .filter(|&c| !matches!(c, 'S' | 'T' | OWN_FILTER))
        .map(|c| c.to_ascii_uppercase())
        .collect::<String>()
        .into()
}

/// the mana a planned payment spends that is no part of the cost: what activates its sources
pub(crate) fn activation_mana(u: &[Unit], col: &[String]) -> u32 {
    let cost = |i: usize| u[i].act.filter(|_| col[i].contains(OWN_FILTER)).map_or(0, |a| a.cost());
    (0..u.len()).map(cost).sum()
}

/// The order a payment's activations can be made in, each paid from mana that is there by then (none pays for itself,
/// directly or in a circle, an Aura's mana on its own land included): the activated units, or None if there is none.
/// `u`: the units as the plan taps them (`activated`)
pub(crate) fn activation_order(g: &Game, u: &[Unit], used: &[u32], col: &[String]) -> Option<Vec<usize>> {
    if u.iter().all(|w| w.act.is_none()) {
        return Some(vec![]); // (the common board)
    }
    let host = if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) { hosts(g, u) } else { vec![] };
    let tapped = |i: usize| used[i] > 0 || (0..host.len()).any(|a| used[a] > 0 && host[a] == Some(i));
    let on: Vec<usize> =
        (0..u.len()).filter(|&i| tapped(i) && u[i].shape == Shape::Filter && u[i].act.is_some()).collect();
    if on.is_empty() {
        return Some(on);
    }
    let creature = |i: usize| matches!(u[i].src, Source::Perm(m) if g.is_creature(m));
    let restricted = |i: usize| u[i].act.is_some_and(|a| a.spec.restr == Restr::CreatureSpellOrAbility);
    // the marks each gives: [W, U, B, R, G, generic], and the same of mana only a creature's ability may use
    let mut ready = [0u32; 12];
    let mut after = vec![[0u32; 12]; on.len()];
    for (i, paid) in col.iter().enumerate() {
        let tapped_land = host.get(i).copied().flatten().unwrap_or(i);
        let waits = on.iter().position(|&j| j == tapped_land);
        let pool = if restricted(tapped_land) && waits.is_some() && tapped_land == i { 6 } else { 0 };
        for c in paid.chars() {
            let k = match c {
                'S' | 'T' => 5,
                c => match COST_PIPS.iter().position(|&x| x == c) {
                    Some(k) => k,
                    None => continue,
                },
            };
            match waits {
                Some(j) => after[j][pool + k] += 1,
                None => ready[k] += 1,
            }
        }
    }
    // depth first over which to activate next; a set of activations leaves the same mana whatever its order
    #[allow(clippy::too_many_arguments)]
    fn go(
        done: u128,
        pool: [u32; 12],
        on: &[usize],
        u: &[Unit],
        after: &[[u32; 12]],
        creature: &dyn Fn(usize) -> bool,
        seen: &mut HashSet<u128>,
        order: &mut Vec<usize>,
    ) -> bool {
        if order.len() == on.len() {
            return true;
        }
        if !seen.insert(done) {
            return false;
        }
        for (j, &i) in on.iter().enumerate() {
            if done & (1u128 << j) != 0 {
                continue;
            }
            let act = u[i].act.expect("activated");
            let need: [u32; 6] = std::array::from_fn(|k| u32::from(if k < 5 { act.pips[k] } else { act.generic }));
            let mut left = pool;
            let paid = (0..6).all(|k| {
                let kept = if creature(i) { need[k].min(left[6 + k]) } else { 0 };
                left[6 + k] -= kept;
                let rest = need[k] - kept;
                left[k] >= rest && {
                    left[k] -= rest;
                    true
                }
            });
            if !paid {
                continue;
            }
            (0..12).for_each(|k| left[k] += after[j][k]);
            order.push(i);
            if go(done | 1u128 << j, left, on, u, after, creature, seen, order) {
                return true;
            }
            order.pop();
        }
        false
    }
    let (mut seen, mut order) = (HashSet::new(), vec![]);
    go(0, ready, &on, u, &after, &creature, &mut seen, &mut order).then_some(order)
}

/// How many of each unit pay `generic` + `pips` (None if they can't), and which coloured pips each paid for: a payment
/// whenever the units allow one, the best by `cost_key` (no last resort that another payment avoids, at the least life).
/// Python's `plan_pay` is the fast path (`greedy_plan`): its answer stands when it pays without losing life and uses up
/// no more than it has to; else `mana_search` looks for every way to pay.
pub fn plan_pay(g: &Game, u: &[Unit], generic: u32, pips: &str) -> Option<(Vec<u32>, Vec<String>)> {
    plan_with(g, u, generic, pips, false)
}

/// Can `u` pay it at all? For the questions that only ask that: no search for what is left over
pub fn can_plan(g: &Game, u: &[Unit], generic: u32, pips: &str) -> bool {
    payable(g, u, generic, pips)
}

/// `plan_pay`; `pool_first`: floating mana (`Source::Pool`) is used before anything is tapped (a person's automatic
/// payment). The colours of a board with "{1}, {T}" sources carry marks too (`real_pips`)
pub(crate) fn plan_with(
    g: &Game,
    u: &[Unit],
    generic: u32,
    pips: &str,
    pool_first: bool,
) -> Option<(Vec<u32>, Vec<String>)> {
    plan_priced(g, u, generic, pips, pool_first).map(|p| (p.used, p.col))
}

/// `payable` of units each of whose mana is chosen on its own, with nothing lent to them, activated or asking life (most
/// boards of basic lands, duals and rocks); None for any other. Exact: the pips of every set of kinds must be covered by
/// the mana of the units that make one of them (Hall's condition), and the rest by any mana
fn payable_plain(g: &Game, u: &[Unit], generic: u32, pips: &str) -> Option<bool> {
    let mut asked = [0u32; 6];
    for c in pips.chars() {
        asked[PIPS.iter().position(|&x| x == c).filter(|&k| k < 6)?] += 1;
    }
    let wanted = (0..6).filter(|&k| asked[k] > 0).fold(0usize, |set, k| set | 1 << k);
    // the mana of the units that make exactly each set of the kinds asked
    let mut makes = [0u64; 64];
    let mut all = 0u64;
    for w in u {
        let simple = w.shape == Shape::Free && w.lent_n == 0 && w.act.is_none() && w.extra == Extra::NONE;
        if !simple || matches!(w.src, Source::LandAura(_)) || times_over(w).is_some() || can_hurt(g, w.src) {
            return None;
        }
        let mut kinds = (0..5).filter(|&k| w.cols.has(PIPS[k])).fold(0usize, |set, k| set | 1 << k);
        if wanted & 1 << 5 != 0 && makes_c(g, w) {
            // (several mana of one tap are {C} or colours, not both)
            if w.amt > 1 && !w.cols.is_empty() {
                return None;
            }
            kinds |= 1 << 5;
        }
        makes[kinds & wanted] += u64::from(w.amt);
        all += u64::from(w.amt);
    }
    if all < u64::from(generic) + pips.chars().count() as u64 {
        return Some(false);
    }
    let mut set = wanted;
    while set > 0 {
        let need: u32 = (0..6).filter(|&k| set & 1 << k != 0).map(|k| asked[k]).sum();
        let have: u64 = (0..64).filter(|&m| m & set != 0).map(|m| makes[m]).sum();
        if have < u64::from(need) {
            return Some(false);
        }
        set = (set - 1) & wanted;
    }
    Some(true)
}

/// Can `u` pay `generic` + `pips` at all? (`plan_pay` without the search for the best way)
fn payable(g: &Game, u: &[Unit], generic: u32, pips: &str) -> bool {
    if let Some(can) = payable_plain(g, u, generic, pips) {
        return can;
    }
    if u.iter().any(|w| w.act.is_some()) {
        return enough(u, generic, pips) && plan_filtered(g, u, None, generic, pips, false, true).is_some();
    }
    enough(u, generic, pips)
        && (greedy_plan(g, u, generic, pips, false).is_some()
            || crate::engine::mana_search::exact(g, u, generic, pips, false, None, true).is_some())
}

/// the most mana one tap of w can make, before anything its cost takes
fn most_amt(w: &Unit) -> u32 {
    let own = w.amt.max(w.lent_n);
    match w.act {
        Some(_) if w.shape != Shape::Filter => own.max(activated(w).amt),
        _ => own,
    }
}

/// is there mana enough in all? (the common refusal, told before any source is looked at)
fn enough(u: &[Unit], generic: u32, pips: &str) -> bool {
    let room: u64 = u.iter().map(|w| u64::from(most_amt(w))).sum();
    room >= u64::from(generic) + pips.chars().count() as u64
}

/// the fewest last resorts that can make `total` mana together with everything else
fn last_resorts_needed(u: &[Unit], total: u32) -> u32 {
    let most = most_amt;
    let others: u32 = u.iter().filter(|w| !w.last).map(most).fold(0, u32::saturating_add);
    let mut short = total.saturating_sub(others);
    if short == 0 {
        return 0;
    }
    let mut lasts: Vec<u32> = u.iter().filter(|w| w.last).map(most).collect();
    lasts.sort_unstable_by(|a, b| b.cmp(a));
    let mut n = 0;
    for x in lasts {
        n += 1;
        short = short.saturating_sub(x);
        if short == 0 {
            break;
        }
    }
    n
}

/// `plan_with`, with what the payment costs in life
pub(crate) fn plan_priced(g: &Game, u: &[Unit], generic: u32, pips: &str, pool_first: bool) -> Option<Plan> {
    // Arena's marked mana was made for this creature. Reserve what it can pay before selecting other taps.
    let who = u.iter().find_map(|w| payer(g, w.src));
    if let Some(p) = who.filter(|&p| !crate::human::is_human(g, p) && g.player(p).mana.haste() > 0)
        && paying(g).is_some_and(|c| g.db.get(c).creature)
    {
        let available = g.player(p).mana.haste();
        // One marked mana suffices for haste if reserving all of it would strand a filter's activation cost.
        for mut haste in std::iter::once(available).chain((available > 1).then_some(1)) {
            let (mut rest, mut symbols) = (generic, pips.to_string());
            let mut v = u.to_vec();
            let mut reserved = vec![(0u32, 0usize); u.len()];
            for (i, w) in v.iter_mut().enumerate() {
                if !matches!(w.src, Source::Pool(k) if k.restr == Restr::None && k.kind == Kind::R) {
                    continue;
                }
                let red = symbols.chars().filter(|&c| c == 'R').count().min(haste.min(w.amt) as usize);
                for _ in 0..red {
                    symbols.remove(symbols.find('R').unwrap());
                }
                let n = rest.min(haste.min(w.amt) - red as u32);
                rest -= n;
                let take = n + red as u32;
                (w.amt, haste, reserved[i]) = (w.amt - take, haste - take, (take, red));
            }
            if reserved.iter().any(|x| x.0 > 0)
                && let Some(plan) = plan_any(g, &v, rest, &symbols, pool_first)
            {
                let mut plan = leaving_more(g, &v, plan, rest, &symbols, pool_first);
                for (i, (n, red)) in reserved.into_iter().enumerate() {
                    plan.used[i] += n;
                    plan.col[i].extend(std::iter::repeat_n('R', red));
                }
                return Some(plan);
            }
        }
    }
    let plan = plan_any(g, u, generic, pips, pool_first)?;
    Some(leaving_more(g, u, plan, generic, pips, pool_first))
}

/// `plan_priced` before the other choices of what to leave are looked at
pub(crate) fn plan_any(g: &Game, u: &[Unit], generic: u32, pips: &str, pool_first: bool) -> Option<Plan> {
    if !enough(u, generic, pips) {
        return None;
    }
    if u.iter().any(|w| w.act.is_some()) {
        return plan_filtered(g, u, None, generic, pips, pool_first, false);
    }
    plan_plain(g, u, generic, pips, pool_first)
}

/// does unit a do all that unit b does, at no more cost, and is it as much worth keeping for the attack? Then tapping b
/// and keeping a never leaves less
fn covers(g: &Game, a: &Unit, b: &Unit, (wa, wb): (u32, u32)) -> bool {
    let within = |x: Colors, y: Colors| x.union(y) == y;
    wa >= wb
        && within(b.cols, a.cols)
        && within(b.lent, a.lent)
        && a.amt >= b.amt
        && a.lent_n >= b.lent_n
        && a.extra == b.extra
        && (a.shape == Shape::Filter) == (b.shape == Shape::Filter)
        && (b.act.is_none() || a.act == b.act)
        && !can_hurt(g, a.src)
        && a.last <= b.last
        && seeds(g, a) >= seeds(g, b)
        && (!taps_a_second(g, b) || taps_a_second(g, a))
}

/// the most sets of tapped sources weighed, and planned, for one payment: past it the best found stands (a choice
/// among payments equal in cost, on a board of many kinds of source). A board of more than twice `LEAVE_SEARCHED`
/// sources weighs a quarter as many sets: each costs more there
const LEAVE_LOOKS: u32 = 200;
const LEAVE_PLANS: u32 = 32;
/// the most sources a set may tap for the full search of its payments (a larger one gets the quick plan only)
const LEAVE_SEARCHED: usize = 8;
/// the search nodes `Leave::exchange` may visit (about 2 µs each on the boards that need the most)
const EXCHANGE_NODES: u64 = 2000;
/// what a set tried counts for in that, beside the nodes its search visits (a quick plan visits none)
const SET_NODES: u64 = 40;

/// the search of `leaving_more`: which sources to tap, sources alike counted as one
struct Leave<'a> {
    g: &'a Game,
    u: &'a [Unit],
    /// the unit of the land each Aura's unit is on (`hosts`; empty with no Aura)
    auras: Vec<Option<usize>>,
    /// what is asked: generic mana, pips, floating mana first
    ask: (u32, &'a str, bool),
    who: Option<PlayerId>,
    /// what each unit adds to the leftover, at the payer's life after the first payment found (`reaches`)
    sets: Sets,
    reach: Vec<Option<Reach>>,
    pools: Option<Pools>,
    groups: Vec<Vec<usize>>,
    set: Vec<bool>,
    /// by unit: `unit_attack`, and does its permanent stay tapped (`holds_tapped`) with more mana than is asked (tapped,
    /// it wastes some)
    attack: Vec<u32>,
    stays: Vec<bool>,
    /// by unit, what a tap of it takes besides the mana (`use_weights`)
    uses: Vec<u32>,
    /// `kept` of the sets already asked for, by the bits of the units free
    valued: Vec<(u128, Kept)>,
    best: ((CostKey, LeftHead), Plan),
    /// the best's `left_after`, worked out only when another ties it in all before
    after: Option<u128>,
    looks: u32,
    plans: u32,
    /// the search stopped at its bounds: sets were left that it had not weighed
    cut: bool,
}

impl Leave<'_> {
    fn host(&self, i: usize) -> Option<usize> {
        self.auras.get(i).copied().flatten()
    }

    /// (a convoked creature gives up its attack or block: the first plan's are kept, and no other is tapped to leave
    /// a land untapped)
    fn movable(&self, i: usize) -> bool {
        !matches!(self.u[i].src, Source::Pool(_) | Source::LandAura(_))
            && self.u[i].shape != Shape::Convoke
            && self.u[i].amt.max(self.u[i].lent_n) > 0
    }

    /// the sources a plan taps: those whose mana pays, and the lands tapped for their Auras' alone
    fn tapped(&self, plan: &Plan) -> Vec<bool> {
        let mut tapped: Vec<bool> = (0..self.u.len()).map(|i| plan.used[i] > 0 && self.movable(i)).collect();
        for a in 0..self.u.len() {
            if let Some(h) = self.host(a)
                && plan.used[a] > 0
            {
                tapped[h] = true;
            }
        }
        tapped
    }

    /// what the sources `free` picks keep (`worth`)
    fn kept(&mut self, free: impl Fn(&Self, usize) -> bool) -> Kept {
        let n = self.u.len();
        let bits = (0..n.min(128)).filter(|&j| free(self, j)).fold(0u128, |bits, j| bits | 1 << j);
        if n <= 128
            && let Some(x) = self.valued.iter().find(|x| x.0 == bits)
        {
            return x.1;
        }
        let untapped = match &self.pools {
            Some(p) => p.count(&self.sets, |j| free(self, j)),
            None => worth_of(&self.sets, &self.reach, |j| free(self, j)),
        };
        let coloured = coloured_left(&self.sets, &self.reach, |j| free(self, j));
        let uses = uses_kept(self.g, self.u, &self.uses, |j| free(self, j));
        let kept = Kept { untapped, coloured, uses };
        self.valued.push((bits, kept));
        kept
    }

    /// the attack the taps of `tapped` take, and how many of them are sure to stay tapped with mana unused
    fn given_up(&self, tapped: impl Fn(usize) -> bool) -> (u32, usize) {
        let taken = (0..self.u.len()).filter(|&i| tapped(i));
        taken.fold((0, 0), |(attack, stuck), i| (attack + self.attack[i], stuck + usize::from(self.stays[i])))
    }

    /// the mana the payment takes
    fn total(&self) -> u32 {
        self.ask.0 + self.ask.1.chars().count() as u32
    }

    /// a set of many taps gets the quick plan alone: searching it costs much and rarely finds another
    fn quick(&self, v: &[Unit]) -> bool {
        self.set.iter().filter(|&&x| x).count() > LEAVE_SEARCHED && v.iter().all(|w| w.act.is_none())
    }

    /// plan from the units `v`, and keep it if it is better. True if it keeps as much untapped as the best
    fn plan(&mut self, v: &[Unit]) -> bool {
        let (generic, pips, pool_first) = self.ask;
        let found = if self.quick(v) {
            greedy_plan(self.g, v, generic, pips, pool_first)
        } else {
            self.plans += 1;
            plan_any(self.g, v, generic, pips, pool_first)
        };
        let Some(p) = found else { return false };
        self.plans += u32::from(self.quick(v));
        // (told without the full key: it taps more attack or keeps less than the best does)
        let cost = cost_key(self.g, self.who, p.lr, p.price);
        let tapped = self.tapped(&p);
        let b = self.best.0.1;
        let (attack, held) = (self.given_up(|j| p.used[j] > 0).0, held_tapped(self.g, self.u, &p.used));
        if (cost, convoked(self.u, &p), attack, held) > (self.best.0.0, b.0, b.1, b.2) {
            return false;
        }
        let kept = self.kept(|s, j| p.used[j] == 0 && !tapped[j] && s.host(j).is_none_or(|h| !tapped[h]));
        if (cost, convoked(self.u, &p), attack, held, std::cmp::Reverse(kept)) > (self.best.0.0, b.0, b.1, b.2, b.3) {
            return false;
        }
        let head = (cost, left_head(self.g, self.u, &p, kept));
        match head.cmp(&self.best.0) {
            std::cmp::Ordering::Less => (self.best, self.after) = ((head, p), None),
            // (the same payment again: nothing to choose between)
            std::cmp::Ordering::Equal if p.used == self.best.1.used && p.col == self.best.1.col => {}
            std::cmp::Ordering::Equal => {
                let (p, after) = float_best(self.g, self.u, &self.sets, p, self.total(), true);
                let total = self.total();
                let best = *self.after.get_or_insert_with(|| {
                    let (plan, after) = float_best(self.g, self.u, &self.sets, self.best.1.clone(), total, true);
                    self.best.1 = plan;
                    after
                });
                if after > best {
                    (self.best, self.after) = ((head, p), Some(after));
                }
            }
            std::cmp::Ordering::Greater => {}
        }
        true
    }

    /// the units with only the sources of the set left to offer anything
    fn only_set(&self) -> Vec<Unit> {
        let mut v = self.u.to_vec();
        for (j, w) in v.iter_mut().enumerate() {
            let on = match self.host(j) {
                Some(h) => self.set[h],
                None if w.shape == Shape::Convoke => self.best.1.used[j] > 0,
                None => self.set[j] || matches!(w.src, Source::Pool(_) | Source::LandAura(_)),
            };
            if !on {
                (w.amt, w.lent_n, w.act) = (0, 0, None);
            }
        }
        v
    }

    /// A set the search tried chose its activations knowing only the set: for the payment it settled on they are chosen
    /// again, what each choice leaves read on the whole board. (Only on a board small enough to be counted exactly: on a
    /// large one that takes seconds, for what is mostly the last tie-break)
    fn chosen_again(&mut self, best: Plan) -> Plan {
        if self.pools.is_none() || self.u.iter().all(|w| w.act.is_none()) {
            return best;
        }
        let (g, u) = (self.g, self.u);
        let (generic, pips, pool_first) = self.ask;
        self.set = self.tapped(&best);
        let Some(p) = plan_filtered(g, &self.only_set(), Some(u), generic, pips, pool_first, false) else {
            return best;
        };
        let p = float_best(g, u, &self.sets, p, self.total(), false).0;
        let key = |p: &Plan| (cost_key(g, self.who, p.lr, p.price), left_key(g, u, &self.sets, p));
        if key(&p) < key(&best) { p } else { best }
    }

    /// plan with the sources of `set` only (floating mana is there whatever is tapped): as they are, and, where that
    /// keeps as much as the best, with each ability lent to one of them left unused (a Karoo tapped for the {B} Urborg
    /// lends it floats nothing)
    fn try_set(&mut self) {
        let v = self.only_set();
        let (generic, pips, _) = self.ask;
        // (`possible` counts what a source shows, not what its activation would make)
        let shown = v.iter().all(|w| w.act.is_none() || w.shape == Shape::Filter);
        if !enough(&v, generic, pips)
            || (shown && !self.quick(&v) && !crate::engine::mana_search::possible(self.g, &v, generic, pips))
        {
            return;
        }
        // (the plan's own set is planned already, unless there are activations to choose: with every source on the board
        // the plan for one choice of them may have taken others)
        let planned = self.set == self.tapped(&self.best.1) && v.iter().all(|w| w.act.is_none());
        if !planned && !self.plan(&v) {
            return;
        }
        let lent: Vec<usize> =
            (0..v.len()).filter(|&i| self.set[i] && v[i].shape != Shape::Lent && v[i].lent_n > 0).collect();
        // (each alone, then all together: two Karoos give their {B} up only together)
        let without = lent.iter().map(std::slice::from_ref).chain((lent.len() > 1).then_some(&lent[..]));
        for off in without {
            if self.plans >= LEAVE_PLANS {
                break;
            }
            let mut own = v.clone();
            off.iter().for_each(|&i| (own[i].lent, own[i].lent_n) = (Colors::NONE, 0));
            self.plan(&own);
        }
    }

    /// each tap of the best payment is given up (where it makes more than is asked), or exchanged for one source it left
    /// (one of each group), for as long as that leaves more: what a search cut short may have missed on a large board (a
    /// bounce land in place of two taps). No longer than `EXCHANGE_NODES` of search, a set tried counting as `SET_NODES`:
    /// a board of creatures that make any colour plans slowly
    fn exchange(&mut self) {
        let nodes = || crate::engine::mana_search::NODES.with(std::cell::Cell::get);
        let (start, mut sets) = (nodes(), 0);
        let many: Vec<bool> = self.u.iter().map(|w| w.amt.max(w.lent_n) > 1).collect();
        loop {
            let was = self.best.0;
            let tapped = self.tapped(&self.best.1);
            let mut left: Vec<usize> =
                self.groups.iter().filter_map(|k| k.iter().copied().find(|&j| !tapped[j])).collect();
            // (the sources of several mana first: what one tap of them replaces is more than any other)
            left.sort_by_key(|&j| !many[j]);
            let given: Vec<usize> = (0..self.u.len()).filter(|&i| tapped[i] && self.movable(i)).collect();
            let made: u32 = given.iter().map(|&i| self.u[i].amt.max(self.u[i].lent_n)).sum();
            let spare = made > self.total();
            // (a payment that gives nothing up is not bettered by one that does: a set with a last resort added is
            // planned in vain, and on a large board at great length)
            let free_of_cost = self.best.1.lr == 0 && self.best.1.price.loss == 0;
            let left = left.iter().copied().filter(|&j| !(free_of_cost && self.u[j].last));
            for j in left.map(Some).chain([None]) {
                for &i in &given {
                    if nodes() - start + sets * SET_NODES >= EXCHANGE_NODES {
                        return;
                    }
                    if j.is_none() && !spare {
                        continue;
                    }
                    self.set.clone_from(&tapped);
                    self.set[i] = false;
                    if let Some(j) = j {
                        self.set[j] = true;
                        // (one mana for one: what the new set keeps tells, with no plan, that it cannot be better)
                        if !many[i] && !many[j] && self.cannot_beat() {
                            continue;
                        }
                    }
                    sets += 1;
                    self.try_set();
                }
            }
            // (fewer taps of no land alone starts no other round: a round costs a plan a swap, and on a board of
            // creatures there would be one for each)
            let but_others = |(cost, h): (CostKey, LeftHead)| (cost, h.0, h.1, h.2, h.3, h.5);
            if but_others(self.best.0) == but_others(was) {
                break;
            }
        }
    }

    /// does a payment that taps all of the set give up or keep less than the best does?
    fn cannot_beat(&mut self) -> bool {
        let b = self.best.0.1;
        match self.given_up(|j| self.set[j]).cmp(&(b.1, b.2)) {
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Equal => {
                let kept = std::cmp::Reverse(self.kept_out());
                let others = (0..self.u.len()).filter(|&j| self.set[j] && not_a_land_tap(self.u[j].src)).count();
                (kept, others) > (b.3, b.4)
            }
        }
    }

    /// what the sources out of the set keep (`worth`)
    fn kept_out(&mut self) -> Kept {
        self.kept(|s, j| !s.set[j] && s.host(j).is_none_or(|h| !s.set[h]))
    }

    /// depth first over how many of each group are tapped, fewest first; `taps` are in the set, which keeps `held`
    fn go(&mut self, k: usize, taps: usize, mut held: Option<Kept>) {
        if k == self.groups.len() {
            return self.try_set();
        }
        for c in 0..=self.groups[k].len() {
            if c > 0 {
                let i = self.groups[k][c - 1];
                self.set[i] = true;
            }
            let many = if self.u.len() > 2 * LEAVE_SEARCHED { 4 } else { 1 };
            if self.looks >= LEAVE_LOOKS / many || self.plans >= LEAVE_PLANS {
                self.cut = true;
                break;
            }
            // (a set that keeps less than the best keeps less still with more tapped)
            self.looks += 1;
            if c > 0 {
                held = None;
            }
            let b = self.best.0.1;
            match self.given_up(|j| self.set[j]).cmp(&(b.1, b.2)) {
                std::cmp::Ordering::Greater => break,
                // (what the set keeps is counted only where it decides)
                std::cmp::Ordering::Equal => {
                    let kept = *held.get_or_insert_with(|| self.kept_out());
                    let others = (0..self.u.len()).filter(|&j| self.set[j] && not_a_land_tap(self.u[j].src)).count();
                    if (std::cmp::Reverse(kept), others, taps + c) > (b.3, b.4, b.5) {
                        break;
                    }
                }
                std::cmp::Ordering::Less => {}
            }
            self.go(k + 1, taps + c, held);
        }
        for &i in &self.groups[k] {
            self.set[i] = false;
        }
    }
}

/// `plan`, or a payment as good by `cost_key` that leaves more (`left_key`). A plan takes the source that suits one pip,
/// not the set of sources whose leftovers go together (two Swamps tapped where a Swamp and an Island leave {B} or {U}).
/// So the other sets of sources it could tap are looked at, those that would keep at least as much
fn leaving_more(g: &Game, u: &[Unit], plan: Plan, generic: u32, pips: &str, pool_first: bool) -> Plan {
    let n = u.len();
    let auras = if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) { hosts(g, u) } else { vec![] };
    let who = u.iter().find_map(|w| payer(g, w.src));
    let mut s = Leave {
        g,
        u,
        auras,
        ask: (generic, pips, pool_first),
        who,
        sets: Sets { asked: 0, all: vec![], costs: Costs::get(0) },
        reach: vec![],
        pools: None,
        groups: vec![],
        set: vec![false; n],
        attack: u.iter().map(|w| unit_attack(g, w)).collect(),
        stays: vec![],
        uses: vec![],
        valued: vec![],
        best: ((cost_key(g, who, plan.lr, plan.price), (0, 0, 0, std::cmp::Reverse(Kept::default()), 0, 0)), plan),
        after: None,
        looks: 0,
        plans: 0,
        cut: false,
    };
    let tapped = s.tapped(&s.best.1);
    // (no source left untapped is unlike one tapped: there is nothing to choose. The common case)
    // (where {C} counts as one more colour, a source of no {C} does not cover one that makes it)
    let asks_c = std::cell::OnceCell::new();
    let c_lost = |j: usize, i: usize| {
        makes_c(g, &u[i])
            && !makes_c(g, &u[j])
            && *asks_c.get_or_init(|| who.is_some_and(|p| Sets::asked_by(g, p) & (1 << 5) != 0))
    };
    let uses = use_weights(g, u);
    // (nor does a source cover one that keeps another use it has not)
    let better =
        |j: usize, i: usize| covers(g, &u[j], &u[i], (s.attack[j], s.attack[i])) && uses[j] >= uses[i] && !c_lost(j, i);
    let differs = (0..n).filter(|&j| !tapped[j] && s.movable(j)).any(|j| (0..n).any(|i| tapped[i] && !better(j, i)));
    let two = |i: usize| tapped[i] && u[i].shape != Shape::Lent && u[i].lent_n > 0;
    // (mana left floating: a tap may be one the others can do without)
    let planned = as_planned(u, &s.best.1.col);
    let made: u32 = (0..n)
        .filter(|&i| tapped[i] || s.host(i).is_some_and(|h| tapped[h]))
        .map(|i| match planned[i].act {
            Some(a) if planned[i].shape == Shape::Filter => {
                planned[i].amt.saturating_sub(a.cost()).max(planned[i].lent_n)
            }
            _ => planned[i].amt.max(planned[i].lent_n),
        })
        .sum();
    let differs = differs || made > generic + pips.chars().count() as u32;
    // (nor is one of several mana compared one for one: it may stand for several of the taps)
    let many = |i: usize| u[i].amt.max(u[i].lent_n) > 1;
    let large: Vec<usize> = (0..n).filter(|&j| !tapped[j] && s.movable(j) && many(j)).collect();
    let differs = differs || !large.is_empty() && tapped.iter().filter(|&&x| x).count() > 1;
    if !differs && !(0..n).any(two) {
        return s.best.1;
    }
    let life = who.map(|p| g.player(p).life - s.best.1.price.loss);
    s.sets = Sets::of(g, who);
    s.reach = reaches(g, u, &s.sets, |_| true, life);
    s.pools = Pools::of(g, u, life);
    s.stays = u.iter().map(|w| w.amt > s.total() && holds_tapped(g, w)).collect();
    s.uses = uses;
    let used = s.best.1.used.clone();
    let free = untouched(g, u, &used);
    let kept = s.kept(|_, j| free(j));
    s.best.0.1 = left_head(g, u, &s.best.1, kept);
    // the plan's own sources first, each in its other ways
    s.set = tapped.clone();
    s.try_set();
    // and each untapped source of mana enough for all of it, alone (the search below may not get to it)
    let total = s.total();
    for &j in large.iter().filter(|&&j| u[j].amt.max(u[j].lent_n) >= total) {
        s.set = vec![false; n];
        s.set[j] = true;
        s.try_set();
    }
    s.set = vec![false; n];
    if differs {
        // the sources alike (a land with an Aura is like no other)
        let pain =
            |w: &Unit| if can_hurt(g, w.src) { Some((cheapest(g, w, 1, "").map(|x| x.0.loss), w.cols)) } else { None };
        let key = |w: &Unit| {
            let attack = (unit_attack(g, w), taps_a_second(g, w), tapped_by(g, w).map_or(0, |m| other_uses(g, m)));
            (w.cols, w.amt, w.lent, w.lent_n, w.extra, w.shape, w.last, w.act, pain(w), seeds(g, w), attack)
        };
        let hosted = s.auras.clone();
        let plain = |a: usize| !hosted.contains(&Some(a));
        for i in (0..n).filter(|&i| s.movable(i)).collect::<Vec<_>>() {
            match s.groups.iter_mut().find(|k| key(&u[k[0]]) == key(&u[i]) && plain(k[0]) && plain(i)) {
                Some(k) => k.push(i),
                None => s.groups.push(vec![i]),
            }
        }
        s.go(0, 0, None);
        if s.cut {
            s.exchange();
        }
    }
    let total = s.total();
    let best = match s.after {
        Some(_) => s.best.1.clone(),
        None => float_best(g, u, &s.sets, s.best.1.clone(), total, false).0,
    };
    s.chosen_again(best)
}

/// `u` with each hybrid activation cost taken as the colour the marks of `col` pay it with (`each_choice` chose one for
/// each), so that `activation_order` asks for it. (The moves of `float_best` keep the marks, only elsewhere)
fn hybrids_as_paid(u: &mut [Unit], col: &[String]) {
    let mut marks = COST_PIPS.map(|m| col.iter().flat_map(|c| c.chars()).filter(|&c| c == m).count());
    for a in u.iter().filter_map(|w| w.act) {
        (0..5).for_each(|k| marks[k] = marks[k].saturating_sub(usize::from(a.pips[k])));
    }
    for w in u.iter_mut() {
        let Some(mut a) = w.act.filter(|a| !a.hybrid.is_empty()).copied() else { continue };
        let Some(k) = (0..5).find(|&k| a.hybrid.has(PIPS[k]) && marks[k] > 0) else { continue };
        marks[k] -= 1;
        a.pips[k] += 1;
        a.hybrid = Colors::NONE;
        w.act = Some(kept(a));
    }
}

/// the most payments as good as the best, their activations paid otherwise, that `float_best` moves on from
const FLOAT_ASIDE: usize = 12;

/// The same taps paying the same cost, the mana shared out among them so that what floats is worth the most
/// (`left_after`): a generic mana or a pip moves from one tapped source to another, at no more price. An activation's
/// cost may also move where that gains nothing by itself (a Signet paid by a filter land's {B} instead of the Forest's
/// {G} leaves the Forest a generic mana to take)
fn float_best(g: &Game, u: &[Unit], sets: &Sets, mut plan: Plan, total: u32, want: bool) -> (Plan, u128) {
    let letters = |col: &str| col.chars().filter(|&c| c != OWN_FILTER).count() as u32;
    let tapped = |plan: &Plan, i: usize| plan.used[i] > 0 || plan.col[i].contains(OWN_FILTER);
    let made: u32 = {
        let now = as_planned(u, &plan.col);
        left_untapped(g, u, &plan.used, &plan.col).1.into_iter().map(|i| now[i].amt.max(now[i].lent_n)).sum()
    };
    // (one value for each life paid and set of floats: the moves here tap no other source, so it decides alone)
    let mut valued: Vec<(i32, Vec<Floats>, u128)> = vec![];
    let mut value = |plan: &Plan| {
        let planned = as_planned(u, &plan.col);
        let p = u.iter().find_map(|w| payer(g, w.src));
        let mut floats = float_plan(g, p, &planned, &plan.used, &plan.col);
        floats.retain(|f| !f.is_empty());
        floats.sort_unstable();
        if let Some(x) = valued.iter().find(|x| x.0 == plan.price.loss && x.1 == floats) {
            return x.2;
        }
        let after = left_with(g, u, sets, plan, &planned, &floats);
        valued.push((plan.price.loss, floats, after));
        after
    };
    if made <= total {
        let after = if want { value(&plan) } else { 0 };
        return (plan, after);
    }
    // (counted once there is a move to weigh it against)
    let mut after: Option<u128> = None;
    // (a land and the Aura on it are one tap: either may be left with nothing while the other pays)
    let one_tap = |i: usize, j: usize| tapped_by(g, &u[i]).is_some_and(|x| tapped_by(g, &u[j]) == Some(x));
    // the units as this plan taps them: one whose activation it did not choose has only what needs none (a filter land
    // tapped for Urborg's {B}; the moves here choose no activation)
    let mut chosen: Vec<Unit> = (0..u.len())
        .map(|i| match u[i].act {
            Some(_) if !plan.col[i].contains(OWN_FILTER) => not_activated(&u[i]),
            Some(_) => activated(&u[i]),
            None => u[i],
        })
        .collect();
    hybrids_as_paid(&mut chosen, &plan.col);
    // the life the taps of sources i and j take, where each can pay what is asked of it
    let price = |used: &[u32], col: &[String], i: usize, j: usize| -> Option<Price> {
        let now = as_planned(&chosen, col);
        let held = |k: usize| (0..u.len()).any(|m| m != k && used[m] > 0 && one_tap(k, m));
        let one = |k: usize| match used[k] {
            // (a land tapped for its Aura's mana alone costs what its tap does)
            0 if matches!(u[k].src, Source::Land(_) | Source::RestrLand(_)) && held(k) => Some(tap_price(g, &now[k])),
            0 => Some(Price::default()),
            n => cheapest(g, &now[k], n, &real_pips(&col[k])).map(|x| x.0),
        };
        Some(one(i)? + one(j)?)
    };
    let movable = |i: usize| !matches!(u[i].src, Source::Pool(_)) && u[i].shape != Shape::Convoke;
    // the plan to move from, the best or one as good with its activations paid otherwise: those still to be tried, and
    // all seen
    let mut from = plan.clone();
    let (mut aside, mut seen): (Vec<Plan>, Vec<(Vec<u32>, Vec<String>)>) = (vec![], vec![]);
    'better: loop {
        for i in (0..u.len()).filter(|&i| tapped(&from, i) && movable(i)) {
            // (j: a source that pays already, or one tapped as it is with nothing to pay: a Wild Growth's mana)
            let in_tap = |j: usize| tapped(&from, j) || (0..u.len()).any(|k| tapped(&from, k) && one_tap(k, j));
            for j in (0..u.len()).filter(|&j| j != i && in_tap(j) && movable(j)) {
                let was = price(&from.used, &from.col, i, j);
                let Some(was) = was else { continue };
                let spare_j = from.used[j] > letters(&from.col[j]);
                let pips = from.col[i].chars().enumerate().filter(|x| x.1 != OWN_FILTER);
                // (a generic mana over to j; a pip over to j with its mana; a pip for one of j's generic; and every pip
                // of i over at once, with as many of its mana as may be: where one alone leaves i tapped for the same
                // colour. An activation's cost stays)
                let owed = |c: char| c != OWN_FILTER && !activation_pip(c);
                let n_owed = from.col[i].chars().filter(|&c| owed(c)).count() as u32;
                let all = (0..=n_owed).map(|m| (None, m, true)).filter(|_| n_owed > 1);
                let generic = from.used[i].saturating_sub(letters(&from.col[i]));
                let moves = (1..=generic)
                    .map(|m| (None, m, false))
                    .chain(pips.flat_map(|(at, _)| [(Some(at), 1, false), (Some(at), 0, false)]))
                    .chain(all)
                    .map(|(pip, mana, every)| (pip, mana, every, None, false));
                // (and two sources exchange what they pay: a pip for a pip, or all their pips where each makes one
                // colour. Two Signets that each pay the other's cost: neither cost can move alone)
                let exchanged = |a: char, b: char| a != b;
                let mine = from.col[i].chars().enumerate().filter(|x| i < j && x.1 != OWN_FILTER);
                let swaps = mine.flat_map(|(at, a)| {
                    let theirs = from.col[j].chars().enumerate().filter(move |x| x.1 != OWN_FILTER);
                    let theirs = theirs.filter(move |x| exchanged(a, x.1));
                    theirs.map(move |(back, _)| (Some(at), 0, false, Some(back), false))
                });
                let n_theirs = from.col[j].chars().filter(|&c| owed(c)).count() as u32;
                let trade = (i < j && n_owed > 0 && n_theirs > 0 && n_owed.max(n_theirs) > 1)
                    .then_some((None, 0, false, None, true));
                for (pip, mana, every, back, trade) in moves.chain(swaps).chain(trade) {
                    if mana == 0 && !every && !spare_j && back.is_none() && !trade {
                        continue;
                    }
                    let (mut used, mut col) = (from.used.clone(), from.col.clone());
                    let mut of_an_activation = false;
                    if mana > 0 {
                        // (a source left with nothing to pay would be untapped: that is another choice of taps)
                        let held = || (0..u.len()).any(|k| k != i && from.used[k] > 0 && one_tap(i, k));
                        if used[i] < mana || used[i] == mana && !one_tap(i, j) && !held() {
                            continue;
                        }
                        (used[i], used[j]) = (used[i] - mana, used[j] + mana);
                    }
                    if let Some(at) = pip {
                        let c = col[i].remove(at);
                        of_an_activation = activation_pip(c);
                        if let Some(back) = back {
                            let d = col[j].remove(back);
                            of_an_activation |= activation_pip(d);
                            col[i].insert(0, d);
                        }
                        col[j].insert(0, c);
                    }
                    if every {
                        let pips: String = col[i].chars().filter(|&c| owed(c)).collect();
                        col[i].retain(|c| !owed(c));
                        col[j].insert_str(0, &pips);
                        // (j pays no more pips than it pays mana)
                        if (col[j].chars().filter(|&c| c != OWN_FILTER).count() as u32) > used[j] {
                            continue;
                        }
                    }
                    if trade {
                        let take = |s: &mut String| {
                            let taken: String = s.chars().filter(|&c| owed(c)).collect();
                            s.retain(|c| !owed(c));
                            taken
                        };
                        let (mine, theirs) = (take(&mut col[i]), take(&mut col[j]));
                        col[i].insert_str(0, &theirs);
                        col[j].insert_str(0, &mine);
                        if used[i] + n_theirs < n_owed || used[j] + n_owed < n_theirs {
                            continue;
                        }
                        (used[i], used[j]) = (used[i] + n_theirs - n_owed, used[j] + n_owed - n_theirs);
                        if used[i] == 0 || used[j] == 0 || letters(&col[i]) > used[i] || letters(&col[j]) > used[j] {
                            continue;
                        }
                    }
                    let Some(now) = price(&used, &col, i, j) else { continue };
                    if (now.fatal, now.loss, now.paid) > (was.fatal, was.loss, was.paid) {
                        continue;
                    }
                    let next = Plan { used, col, price: from.price + now - was, lr: from.lr };
                    let now_after = *after.get_or_insert_with(|| value(&plan));
                    let left = value(&next);
                    if left < now_after || left == now_after && !of_an_activation {
                        continue;
                    }
                    // (no source pays what activates itself, or two each other with nothing to start them)
                    if of_an_activation && activation_order(g, &chosen, &next.used, &next.col).is_none() {
                        continue;
                    }
                    if left > now_after {
                        (plan, after) = (next, Some(left));
                        from = plan.clone();
                        aside.clear();
                        continue 'better;
                    }
                    let id = (next.used.clone(), next.col.clone());
                    if seen.len() < FLOAT_ASIDE && !seen.contains(&id) {
                        seen.push(id);
                        aside.push(next);
                    }
                }
            }
        }
        match aside.pop() {
            Some(next) => from = next,
            None => {
                let after = after.unwrap_or_else(|| if want { value(&plan) } else { 0 });
                return (plan, after);
            }
        }
    }
}

/// `plan_priced` for units none of which needs mana to be activated
fn plan_plain(g: &Game, u: &[Unit], generic: u32, pips: &str, pool_first: bool) -> Option<Plan> {
    let plan = quick_or_best(g, u, generic, pips, pool_first)?;
    Some(no_more_than_needed(g, u, plan, generic, pips, pool_first))
}

/// the quick plan where it can't be bettered in last resorts and life, else the search's
fn quick_or_best(g: &Game, u: &[Unit], generic: u32, pips: &str, pool_first: bool) -> Option<Plan> {
    let greedy = greedy_plan(g, u, generic, pips, pool_first);
    if let Some(plan) = &greedy
        && plan.price.loss == 0
        && (plan.lr == 0 || plan.lr <= last_resorts_needed(u, generic + pips.chars().count() as u32))
    {
        return greedy;
    }
    let bound = greedy.as_ref().map(|p| (p.lr, p.price));
    crate::engine::mana_search::exact(g, u, generic, pips, pool_first, bound, false).or(greedy)
}

/// A plan takes one source at a time and never looks back, so a source of several mana tapped late can make an earlier
/// tap needless (a Swamp for {1}, then Sol Ring for the second). Leave untapped every source the others can do without,
/// at no more life or last resorts, the most flexible first
fn no_more_than_needed(g: &Game, u: &[Unit], mut plan: Plan, generic: u32, pips: &str, pool_first: bool) -> Plan {
    let total = u64::from(generic) + pips.chars().count() as u64;
    let who = u.iter().find_map(|w| payer(g, w.src));
    loop {
        let used = &plan.used;
        // (no tap makes more than the payment takes: none can be left out. The common case)
        let made: u64 = (0..u.len()).filter(|&i| used[i] > 0).map(|i| u64::from(u[i].amt.max(u[i].lent_n))).sum();
        if made <= total {
            return plan;
        }
        // (an activated one stays: the choice without it is planned on its own)
        let drops = |i: &usize| {
            used[*i] > 0
                && !matches!(u[*i].src, Source::Pool(_) | Source::LandAura(_))
                && (u[*i].shape != Shape::Filter || u[*i].act.is_none())
        };
        let mut order: Vec<usize> = (0..u.len()).filter(drops).collect();
        // (the attackers first: each left out is back for the attack)
        order.sort_by_key(|&i| std::cmp::Reverse((unit_attack(g, &u[i]), u[i].colours().count(), u[i].amt))); // stable
        let key = cost_key(g, who, plan.lr, plan.price);
        let hosted = if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) { hosts(g, u) } else { vec![] };
        let better = order.into_iter().find_map(|out| {
            let mut v = u.to_vec();
            for (j, w) in v.iter_mut().enumerate() {
                let host = hosted.get(j).copied().flatten();
                // (a land stays for its Aura's mana to be used; an Aura goes with its land)
                let kept = used[j] > 0 || (0..u.len()).any(|a| used[a] > 0 && hosted.get(a) == Some(&Some(j)));
                if j == out || host == Some(out) || !kept {
                    (w.amt, w.lent_n) = (0, 0);
                }
            }
            if !enough(&v, generic, pips) {
                return None;
            }
            quick_or_best(g, &v, generic, pips, pool_first).filter(|p| cost_key(g, who, p.lr, p.price) <= key)
        });
        match better {
            Some(p) => plan = p,
            None => return plan,
        }
    }
}

/// The cards whose own text asks {C} to activate or kick something (a {C} pip in a mana cost is read from the card).
/// `tests/fix_mana9.rs` reads the Oracle texts and fails when such a card is missing
pub const C_ABILITY_CARDS: [&str; 5] =
    ["Eldrazi Displacer", "Endbringer", "Spawn-Gang Commander", "Thanos, the Mad Titan", "Sowing Mycospawn"];

/// The mana sources whose own text has an ability, not one that adds mana, with {T} in its cost: a tap for mana takes its
/// use for the turn (`other_uses`). Sorted. `tests/fix_mana11.rs` reads the Oracle texts and fails when the list and they
/// part
pub const TAP_ABILITY_CARDS: [&str; 126] = [
    "Abstergo Entertainment",
    "Academy Ruins",
    "Aclazotz, Deepest Betrayal // Temple of the Dead",
    "Arid Mesa",
    "Avengers Tower",
    "Barad-dûr",
    "Blighted Woodland",
    "Blinkmoth Nexus",
    "Bloodstained Mire",
    "Boiling Rock Prison",
    "Bonders' Enclave",
    "Buried Ruin",
    "Castle Ardenvale",
    "Castle Embereth",
    "Castle Locthwain",
    "City of Shadows",
    "Coalition Relic",
    "Collector's Vault",
    "Command Beacon",
    "Deathrite Shaman",
    "Deserted Temple",
    "Desolate Lighthouse",
    "Dragon's Hoard",
    "Emergence Zone",
    "Evolving Wilds",
    "Eye of Ugin",
    "Fabled Passage",
    "Fiery Islet",
    "Flooded Strand",
    "Fomori Vault",
    "Forger's Foundry",
    "Gavony Township",
    "Geier Reach Sanitarium",
    "Ghost Quarter",
    "Giant's Boulder",
    "Gilded Goose",
    "Hall of Heliod's Generosity",
    "Hanweir Battlements",
    "Haven of the Spirit Dragon",
    "Hedron Archive",
    "Herd Heirloom",
    "Hexhaven Dueling Arena",
    "High Market",
    "Horizon Canopy",
    "Inventors' Fair",
    "Jeweled Amulet",
    "Journey to Eternity // Atzal, Cave of Eternity",
    "Karn's Bastion",
    "Kor Haven",
    "Krosan Verge",
    "Leechridden Swamp",
    "Legion's Landing // Adanto, the First Fort",
    "Liquimetal Torque",
    "Loot, the Pathfinder",
    "Maelstrom of the Spirit Dragon",
    "Marsh Flats",
    "Maze of Ith",
    "Mikokoro, Center of the Sea",
    "Minamo, School at Water's Edge",
    "Minas Morgul, Dark Fortress",
    "Minas Tirith",
    "Mind Stone",
    "Mirrex",
    "Mishra's Factory",
    "Mishra's Foundry",
    "Mistrise Village",
    "Misty Rainforest",
    "Monumental Henge",
    "Mosswort Bridge",
    "Mount Doom",
    "Myriad Landscape",
    "Ojer Taq, Deepest Foundation // Temple of Civilization",
    "Oran-Rief, the Vastwood",
    "Patriar's Seal",
    "Pendelhaven",
    "Plaza of Heroes",
    "Polluted Delta",
    "Potioner's Trove",
    "Prismatic Vista",
    "Relic of Sauron",
    "Rogue's Passage",
    "Room of Refuge",
    "Scalding Tarn",
    "Scavenger Grounds",
    "Scuttlemutt",
    "Shattered Landscape",
    "Shizo, Death's Storehouse",
    "Silent Clearing",
    "Sinister Hideout",
    "Skemfar Elderhall",
    "Skycoach Waypoint",
    "Slayers' Stronghold",
    "Spectacle Summit",
    "Staff of Compleation",
    "Strip Mine",
    "Sunbaked Canyon",
    "Sunhome, Fortress of the Legion",
    "Tavern Scoundrel",
    "Tectonic Edge",
    "Terminal Moraine",
    "Terramorphic Expanse",
    "The Black Gate",
    "The Mind Stone",
    "The Mycosynth Gardens",
    "The Soul Stone",
    "The World Tree",
    "Thespian's Stage",
    "Treasure Vault",
    "Twitching Doll",
    "Ugin's Labyrinth",
    "Unstable Obelisk",
    "Urza's Cave",
    "Urza's Factory",
    "Urza, Powerstone Prodigy",
    "Vault of the Archangel",
    "Verdant Catacombs",
    "Voldaren Estate",
    "Volrath's Stronghold",
    "War Room",
    "Wasteland",
    "Waterlogged Grove",
    "Windbrisk Heights",
    "Windswept Heath",
    "Wirewood Lodge",
    "Wooded Foothills",
    "Yavimaya Hollow",
];

/// the most coloured pips of the costs a leftover is weighed by (five: one of each colour; more mana counts as generic)
const PIP_DEPTH: u32 = 5;

/// What a leftover is weighed by: the costs it can still pay. A cost is up to `PIP_DEPTH` pips of the kinds that count and
/// any generic part; a coloured mana pays its colour or generic, {C} pays {C} or generic
struct Sets {
    /// the colours that count: the payer's identity and the pips of the cards in their hand and command zone; {C} only
    /// while one of those, or an ability of theirs, asks for it (the colourless Eldrazi decks)
    asked: u8,
    /// the sets of kinds (`PIPS` bits) whose most mana is asked for: every set of those that count, each kind, all six
    all: Vec<u8>,
    costs: &'static Costs,
}

/// the pip multisets over one `asked`, one bit each: at most C(11, 5) = 462 of them
type Bits = [u64; 8];

/// Every pip multiset of at most `PIP_DEPTH` over the kinds that count, as sets of bits
struct Costs {
    /// those of n pips
    of: [Bits; PIP_DEPTH as usize + 1],
    /// by set of kinds and b: those with at most b pips of the set
    at_most: Vec<[Bits; PIP_DEPTH as usize + 1]>,
}

impl Costs {
    fn get(asked: u8) -> &'static Costs {
        static TABLES: [std::sync::OnceLock<Costs>; 64] = [const { std::sync::OnceLock::new() }; 64];
        TABLES[usize::from(asked)].get_or_init(|| Costs::of_kinds(asked))
    }

    fn of_kinds(asked: u8) -> Costs {
        let mut pips: Vec<[u8; 6]> = vec![[0; 6]];
        for k in (0..6).filter(|&k| asked & (1 << k) != 0) {
            for j in 0..pips.len() {
                let mut p = pips[j];
                while u32::from(p.iter().sum::<u8>()) < PIP_DEPTH {
                    p[k] += 1;
                    pips.push(p);
                }
            }
        }
        let none = [[0; 8]; PIP_DEPTH as usize + 1];
        let mut costs = Costs { of: none, at_most: vec![none; 64] };
        for (i, p) in pips.iter().enumerate() {
            let (word, bit) = (i / 64, 1u64 << (i % 64));
            costs.of[usize::from(p.iter().sum::<u8>())][word] |= bit;
            for (set, at_most) in costs.at_most.iter_mut().enumerate() {
                let held: usize = (0..6).filter(|&k| set & (1 << k) != 0).map(|k| usize::from(p[k])).sum();
                at_most[held..].iter_mut().for_each(|b| b[word] |= bit);
            }
        }
        costs
    }

    /// keep of `payable` those with at most `most` pips of `set`
    fn limit(&self, payable: &mut Bits, set: usize, most: u32) {
        let within = &self.at_most[set][most.min(PIP_DEPTH) as usize];
        payable.iter_mut().zip(within).for_each(|(a, b)| *a &= b);
    }

    /// how many costs the multisets of `pips` make with `total` mana (each with every generic part it leaves room for),
    /// and the mana value of those costs summed
    fn count(&self, pips: &Bits, total: u32) -> (u64, u64) {
        let ones = |n: usize| -> u32 { pips.iter().zip(&self.of[n]).map(|(a, b)| (a & b).count_ones()).sum() };
        (0..=PIP_DEPTH.min(total)).fold((0, 0), |(costs, value), n| {
            let (sets, n, spare) = (u64::from(ones(n as usize)), u64::from(n), u64::from(total - n));
            (costs + sets * (spare + 1), value + sets * (n * (spare + 1) + spare * (spare + 1) / 2))
        })
    }
}

/// any mana: all six kinds
const ANY_KIND: u8 = 63;

impl Sets {
    fn of(g: &Game, who: Option<PlayerId>) -> Sets {
        let asked = who.map_or(31, |p| Self::asked_by(g, p));
        let mut all = vec![ANY_KIND];
        let mut set = asked;
        while set > 0 {
            all.push(set);
            set = (set - 1) & asked;
        }
        all.extend((0..6).map(|k| 1u8 << k).filter(|one| one & asked != *one));
        Sets { asked, all, costs: Costs::get(asked) }
    }

    fn asked_by(g: &Game, p: PlayerId) -> u8 {
        let pl = g.player(p);
        let mut asked = (0..5).filter(|&k| pl.ident.has(PIPS[k])).fold(0u8, |a, k| a | 1 << k);
        let pips = |s: &str| (0..6).filter(|&k| s.contains(PIPS[k])).fold(0u8, |a, k| a | 1 << k);
        let wants_c = |d: &crate::cards::CardDef| if C_ABILITY_CARDS.contains(&&*d.name) { 1u8 << 5 } else { 0 };
        for &c in &pl.hand {
            let d = g.db.get(c);
            asked |= pips(&d.pips) | pips(&d.hybrid) | wants_c(d);
        }
        if pl.cmd_in_zone || pl.cmd2_in_zone {
            for c in pl.commanders() {
                let d = g.db.get(c);
                asked |= pips(&d.pips) | pips(&d.hybrid) | wants_c(d);
            }
        }
        for &m in &pl.perms {
            if let Some(c) = g.perm(m).cd {
                asked |= wants_c(g.db.get(c));
            }
        }
        asked
    }

    /// The score of a leftover, from the most mana of each set of kinds it can make. Which pips it can pay together is
    /// Hall's condition on those (exact where each source makes one mana); the spare mana pays generic
    fn score(&self, most: &[u32; 64]) -> u128 {
        let mut payable = [u64::MAX; 8];
        let mut set = self.asked;
        while set > 0 {
            self.costs.limit(&mut payable, usize::from(set), most[usize::from(set)]);
            set = (set - 1) & self.asked;
        }
        // (the cost of nothing aside)
        let (costs, value) = self.costs.count(&payable, most[ANY_KIND as usize]);
        self.encode(
            costs.saturating_sub(1),
            value,
            (0..6).map(|k| most[1 << k]).sum(),
            (0..6).filter(|&k| self.asked & (1 << k) != 0).map(|k| most[1 << k]).sum(),
        )
    }

    /// the costs first, then their mana value summed (of as many costs, the larger ones: {G}{G}{G} over a lone {W}), then
    /// how much of each kind it can make ({C} and a colour outside the identity decide only there)
    fn encode(&self, costs: u64, value: u64, kinds: u32, coloured: u32) -> u128 {
        u128::from(costs.min((1 << 24) - 1)) << 104
            | u128::from(value.min((1 << 24) - 1)) << 80
            | u128::from(coloured) << 32
            | u128::from(kinds)
    }
}

/// what one unit adds to each set of colours ({C} among them), read once
#[derive(Clone)]
struct Reach {
    /// the plain mana (none for a source with an activated ability only)
    amt: u32,
    lent_n: u32,
    /// can its mana pay an activation? (and the payer live through the tap)
    seed: bool,
    /// by set of pips (`PIPS` bits): its plain mana of the set, and of the ability lent to it
    made: [u32; 64],
    lent: [u32; 64],
    /// its activated ability: the cost, the colours the cost names (bits), what it makes and, of each set, how much
    act: Option<(u32, u8, u32, [u32; 64])>,
}

/// Each unit's `Reach` (None: not one of `free`, or it makes nothing). `life`: what the payer has left, so a tap that
/// would take the last of it counts for nothing
fn reaches(g: &Game, u: &[Unit], sets: &Sets, free: impl Fn(usize) -> bool, life: Option<i32>) -> Vec<Option<Reach>> {
    // (units alike in all that is read here, one `Reach`: a board has many of the same basic land)
    let mut read: Vec<(Unit, (bool, bool, bool, bool), Reach)> = Vec::new();
    let mut out = Vec::with_capacity(u.len());
    for (i, w) in u.iter().enumerate() {
        if !free(i) || w.amt.max(w.lent_n) == 0 && w.act.is_none() || host_kills(g, u, w, life) {
            out.push(None);
            continue;
        }
        let hurt = life.is_some() && can_hurt(g, w.src);
        let alike = Unit { src: Source::Treasure, ..*w };
        let how = (hurt, seeds(g, w), pays_abilities(g, w), makes_c(g, w));
        if !hurt && let Some(x) = read.iter().find(|x| x.0 == alike && x.1 == how) {
            out.push(Some(x.2.clone()));
            continue;
        }
        let r = reach_of(g, w, sets, life.filter(|_| hurt));
        if !hurt {
            read.push((alike, how, r.clone()));
        }
        out.push(Some(r));
    }
    out
}

/// `reaches` of one unit; `life`: set where its tap can cost life
fn reach_of(g: &Game, w: &Unit, sets: &Sets, life: Option<i32>) -> Reach {
    // the pips it may be tapped for and live, and whether it may be tapped for generic mana
    let (pips, any) = match life {
        Some(life) => {
            let lives = |col: &str| cheapest(g, w, 1, col).is_some_and(|x| x.0.loss < life);
            let pips = (0..6).filter(|&k| lives(PIPS[k].encode_utf8(&mut [0; 4]))).fold(0u8, |a, k| a | (1 << k));
            (pips, lives(""))
        }
        None => (ANY_KIND, true),
    };
    let plain = not_activated(w);
    let mut r = Reach {
        amt: plain.amt,
        lent_n: w.lent_n,
        seed: any && seeds(g, &plain),
        made: [0; 64],
        lent: [0; 64],
        act: w.act.map(|a| {
            let named = (0..5).filter(|&k| a.pips[k] > 0 || a.hybrid.has(PIPS[k])).fold(0, |m, k| m | (1 << k));
            (a.cost(), named, activated(w).amt, [0; 64])
        }),
    };
    let on = activated(w);
    // (a set counts only for what the unit could make of it: sets alike in that are asked once)
    let touches = (0..5)
        .filter(|&k| [w.cols, w.lent, on.cols].iter().any(|c| c.has(PIPS[k])) || w.extra.col[k] > 0)
        .fold(1u8 << 5, |a, k| a | (1 << k));
    let mut done = [false; 64];
    for &set in &sets.all {
        let at = (set & pips & touches) as usize;
        let set = set as usize;
        if at == 0 {
            continue;
        }
        if !done[at] {
            done[at] = true;
            r.made[at] = crate::engine::mana_search::toward(g, &plain, at as u8);
            if w.lent_n > 0
                && ((0..5).any(|k| at & (1 << k) != 0 && w.lent.has(PIPS[k]))
                    || at & (1 << 5) != 0 && w.lent.is_empty())
            {
                r.lent[at] = w.lent_n;
            }
            if let Some(a) = &mut r.act {
                a.3[at] = crate::engine::mana_search::toward(g, &on, at as u8);
            }
        }
        if set != at {
            r.made[set] = r.made[at];
            r.lent[set] = r.lent[at];
            if let Some(a) = &mut r.act {
                a.3[set] = a.3[at];
            }
        }
    }
    r
}

/// the most mana of the colours `at` the free units make together, the one of `spent` (if any) activating nothing
fn most_of_set(reach: &[Option<Reach>], free: &impl Fn(usize) -> bool, at: usize, spent: Option<usize>) -> u32 {
    let (mut plain, mut seed, mut seed_in) = (0u32, 0u32, 0u32);
    // the activations worth making: what they cost, their mana of the set and their other mana
    let (mut costs, mut filter, mut over) = (0u32, 0u32, 0u32);
    // every source with its plain ability, and of those activated the one that could pay for the others at least loss:
    // (what activating it gains, its cost, the set's mana and other mana it makes, its plain mana and of that the set's)
    let mut untouched = 0u32;
    let mut spare: Option<(u32, u32, u32, u32, u32, u32)> = None;
    let each = || reach.iter().enumerate().filter_map(|(i, r)| Some((i, r.as_ref()?))).filter(|x| free(x.0));
    // the colours the plain sources make, and those two of them or more do (no source pays for itself)
    let (mut colours, mut twice) = (0u8, 0u8);
    let own = |r: &Reach| (0..5).filter(|&k| r.made[1 << k] > 0 || r.lent[1 << k] > 0).fold(0u8, |a, k| a | (1 << k));
    for (_, r) in each() {
        let c = own(r);
        (colours, twice) = (colours | c, twice | (colours & c));
    }
    for (i, r) in each() {
        let may_seed = spent != Some(i);
        let lent = r.lent[at];
        let tapped = r.made[at].max(lent);
        untouched = untouched.saturating_add(tapped);
        match r.act {
            Some((cost, named, amt, made))
                if (named == 0 || named & (twice | colours & !own(r)) != 0)
                    && (made[at] > tapped + cost || r.amt == 0 && r.lent_n == 0 && amt > cost)
                    && (cost > 0 || made[at] > tapped) =>
            {
                costs = costs.saturating_add(cost);
                filter = filter.saturating_add(made[at]);
                over = over.saturating_add(amt.saturating_sub(made[at]));
                let gain = made[at].saturating_sub(tapped + cost);
                if r.seed && may_seed && r.amt.max(r.lent_n) > 0 && spare.is_none_or(|s| gain < s.0) {
                    let rest = amt.saturating_sub(made[at]);
                    spare = Some((gain, cost, made[at], rest, r.amt.max(r.lent_n), tapped));
                }
            }
            _ => {
                plain = plain.saturating_add(tapped);
                if r.seed && may_seed {
                    seed = seed.saturating_add(r.amt.max(r.lent_n));
                    seed_in = seed_in.saturating_add(tapped);
                }
            }
        }
    }
    // (with no other source to start them, one of those activated taps for its plain mana instead)
    if seed == 0
        && costs > 0
        && let Some((_, cost, made, rest, any, tapped)) = spare
    {
        (costs, filter, over) = (costs - cost, filter - made, over - rest);
        (plain, seed, seed_in) = (plain.saturating_add(tapped), any, tapped);
    }
    // (the costs: from mana outside the set first, another activation's included, the first one's from a source that
    // needs none; with no such source at all they make nothing)
    let outside = seed.saturating_sub(seed_in);
    let short = costs.saturating_sub(outside.saturating_add(over)).max(u32::from(costs > 0 && outside == 0));
    let filter = if costs > 0 && seed == 0 { 0 } else { filter.saturating_sub(short) };
    plain.saturating_add(filter).max(untouched)
}

/// What the units `free` picks can still make, colours included (`Sets::score`)
fn worth_of(sets: &Sets, reach: &[Option<Reach>], free: impl Fn(usize) -> bool) -> u128 {
    let mut most = [0u32; 64];
    if reach.iter().flatten().all(|r| r.act.is_none()) {
        // (with nothing activated each set's most is the free sources' own mana of it: a sum per source)
        for (_, r) in reach.iter().enumerate().filter(|x| free(x.0)).filter_map(|(i, r)| Some((i, r.as_ref()?))) {
            for &set in &sets.all {
                let set = set as usize;
                most[set] = most[set].saturating_add(r.made[set].max(r.lent[set]));
            }
        }
    } else {
        for &set in &sets.all {
            most[set as usize] = most_of_set(reach, &free, set as usize, None);
        }
    }
    sets.score(&most)
}

/// boards of this many units or fewer, with a source that needs mana to be activated, are measured exactly (`Pools`)
const EXACT_UNITS: usize = 8;
/// ... none of which makes more than this, nor all of them together more than `EXACT_MANA`
const EXACT_SOURCE: u32 = 12;
const EXACT_MANA: u32 = 36;
const EXACT_TOTAL: u32 = 120;

/// every way each unit can be tapped, for counting what a set of them can make: a source that needs mana to be
/// activated is not told apart from the others by sets of colours (its {1} and a colour want the same source)
struct Pools {
    /// per unit: (the activation cost of this way, the mana it makes: a byte of count for each of the six kinds, and in
    /// the byte at `LIFE` the life its tap costs)
    ways: Vec<Vec<(Option<&'static Act>, u64)>>,
    /// a pool that cost this much life or more is none (at most 127)
    life: u64,
}

/// the byte of a pool's life cost
const LIFE: u32 = 48;

impl Pools {
    /// None where the count would be large (`EXACT_UNITS`, `EXACT_MANA`)
    fn of(g: &Game, u: &[Unit], life: Option<i32>) -> Option<Pools> {
        // (also where the taps that cost life can take more than is left together: only one of two painlands at 2 life)
        let tight = || {
            life.is_some_and(|life| {
                let pain = |w: &Unit| {
                    let colour = "WUBRG".chars().find(|&c| w.cols.has(c)).map_or(String::new(), String::from);
                    cheapest(g, w, 1, &colour).map_or(0, |x| x.0.loss)
                };
                life <= 10 && u.iter().filter(|w| can_hurt(g, w.src)).map(pain).sum::<i32>() >= life
            })
        };
        // (and where one tap makes several mana of a colour chosen once: a sum for each set of colours does not see that
        // Nyxbloom's {U}{U}{U} and {B}{B}{B} of one Underground River are not had together)
        // So it is with Kinnan's mana of the same type, and a lent ability beside one making several (a Karoo, or
        // Ancient Tomb, under Urborg)
        let one_colour = |w: &Unit| {
            let same = w.extra.same > 0 || matches!(w.shape, Shape::One | Shape::OrC { .. });
            w.amt >= 2 && w.cols.count() >= 2 && same
        };
        let either = |w: &Unit| w.amt >= 2 && w.lent_n > 0;
        if !u.iter().any(|w| w.act.is_some() || one_colour(w) || either(w)) && !tight() {
            return None;
        }
        Pools::any(g, u, life)
    }

    /// `of`, for units with no activation too: what is left of a board that has one is measured as the board is
    fn any(g: &Game, u: &[Unit], life: Option<i32>) -> Option<Pools> {
        // Fixed floating mana adds no choices. Counting its colour buckets as sources made equal leftovers
        // switch between exact and approximate measures merely by spending the last colourless mana.
        let choices = u.iter().filter(|w| !matches!(w.src, Source::Pool(_)) || w.cols.count() > 1).count();
        if choices > EXACT_UNITS {
            return None;
        }
        let most = |w: &Unit| w.amt.max(w.lent_n).max(if w.act.is_some() { activated(w).amt } else { 0 });
        let all = if u.iter().any(|w| can_hurt(g, w.src)) { u32::MAX } else { EXACT_MANA };
        // (mana of one kind only adds no mixes to count: a byte a kind holds it)
        let mixed = |w: &&Unit| {
            let cols = w.cols.union(w.lent).union(w.act.map_or(Colors::NONE, |a| a.cols));
            cols.count() > 1 || !w.cols.is_empty() && w.shape == Shape::OrC { each: false }
        };
        if u.iter().filter(mixed).any(|w| most(w) > EXACT_SOURCE)
            || u.iter().filter(mixed).map(most).sum::<u32>() > all
            || u.iter().map(most).sum::<u32>() > EXACT_TOTAL
        {
            return None;
        }
        let ways = u.iter().map(|w| {
            let mut ways = vec![];
            if host_kills(g, u, w, life) {
                return ways;
            }
            for (w, second) in [(not_activated(w), false), (*w, true), (activated(w), false)] {
                let Some((_, cap, _)) = ability(&w, second) else { continue };
                let act = w.act.filter(|_| !second && w.shape == Shape::Filter);
                if cap == 0 || second && w.lent_n == 0 || (w.shape != Shape::Filter && !second && w.amt == 0) {
                    continue;
                }
                let lives = |col: &str| {
                    life.is_none_or(|life| !can_hurt(g, w.src) || ability_price(g, &w, second, cap, col).loss < life)
                };
                // every mix of `cap` mana over the six kinds that the ability can make at once
                let mut mixes = vec![[0u8; 6]];
                // (only the kinds this way can make)
                let kinds: Vec<usize> =
                    (0..6).filter(|&k| fits(g, &w, second, 1, counts(&PIPS[k].to_string()))).collect();
                for _ in 0..cap {
                    mixes = mixes
                        .iter()
                        .flat_map(|m| {
                            kinds.iter().map(move |&k| {
                                let mut x = *m;
                                x[k] += 1;
                                x
                            })
                        })
                        .collect();
                    mixes.sort_unstable();
                    mixes.dedup();
                }
                for m in mixes {
                    let col: String = (0..6).flat_map(|k| std::iter::repeat_n(PIPS[k], m[k] as usize)).collect();
                    if fits(g, &w, second, cap, counts(&col)) && lives(&col) {
                        let loss = match can_hurt(g, w.src) && life.is_some() {
                            true => ability_price(g, &w, second, cap, &col).loss.clamp(0, 127) as u64,
                            false => 0,
                        };
                        let made = (0..6).fold(0, |a, k| a | u64::from(m[k]) << (8 * k));
                        ways.push((act, made | loss << LIFE));
                    }
                }
            }
            ways
        });
        let mut ways: Vec<Vec<(Option<&'static Act>, u64)>> = ways.collect();
        // an Aura's mana comes with a tap of its land, so it can't pay what activates that land: where the land has
        // such an ability, the Aura's mana is part of each way of tapping it
        if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) {
            for (a, h) in hosts(g, u).into_iter().enumerate() {
                let Some(h) = h.filter(|&h| u[h].act.is_some() && !ways[h].is_empty()) else { continue };
                let aura = std::mem::take(&mut ways[a]);
                if !aura.is_empty() {
                    ways[h] = ways[h].iter().flat_map(|w| aura.iter().map(move |x| (w.0, w.1 + x.1))).collect();
                }
            }
        }
        let life = life.map_or(127, |l| l.clamp(0, 127)) as u64;
        Some(Pools { ways, life })
    }

    /// every pool left once `act`'s cost is paid out of `pool`
    fn paid(pool: u64, act: &Act) -> Vec<u64> {
        let one = |k: usize| 1u64 << (8 * k);
        let has = |p: u64, k: usize| p & (one(k) * 0xff) != 0;
        let mut left = vec![pool];
        let step = |left: Vec<u64>, kinds: &dyn Fn(usize) -> bool| {
            let mut next: Vec<u64> = left
                .iter()
                .flat_map(|&p| (0..6).filter(move |&k| kinds(k) && has(p, k)).map(move |k| p - one(k)))
                .collect();
            next.sort_unstable();
            next.dedup();
            next
        };
        for (c, &n) in act.pips.iter().enumerate() {
            for _ in 0..n {
                left = step(left, &|k| k == c);
            }
        }
        if !act.hybrid.is_empty() {
            left = step(left, &|k| k < 5 && act.hybrid.has(PIPS[k]));
        }
        for _ in 0..act.generic {
            left = step(left, &|_| true);
        }
        left
    }

    /// what the units `free` picks can still make (`Sets::score`), over every pool they can pay out of
    fn count(&self, sets: &Sets, free: impl Fn(usize) -> bool) -> u128 {
        let units = || (0..self.ways.len()).filter(|&i| free(i) && !self.ways[i].is_empty());
        let costed = |i: &usize| self.ways[*i].iter().any(|w| w.0.is_some());
        // the sources with no activation: each adds its mana to every pool before it (tapping one never pays less, unless
        // every tap of it costs life: then it is left untapped too)
        let alive = |p: &u64| (p >> LIFE) & 0xff < self.life;
        let mut pools: Vec<u64> = vec![0];
        for i in units().filter(|i| !costed(i)) {
            let untapped = self.ways[i].iter().all(|w| w.1 >> LIFE != 0).then(|| pools.clone()).unwrap_or_default();
            pools = pools.iter().flat_map(|&p| self.ways[i].iter().map(move |w| p + w.1)).filter(alive).collect();
            pools.extend(untapped);
            pools.sort_unstable();
            pools.dedup();
        }
        // then those with one, each once, in any order
        let rest: Vec<usize> = units().filter(costed).collect();
        let mut seen: HashSet<(u32, u64)> = HashSet::new();
        if !rest.is_empty() {
            seen.extend(pools.iter().map(|&p| (0, p)));
        }
        let mut todo: Vec<(u32, u64)> = seen.iter().copied().collect();
        while let Some((mask, pool)) = todo.pop() {
            for (j, &i) in rest.iter().enumerate().filter(|x| mask & (1 << x.0) == 0) {
                for (act, m) in &self.ways[i] {
                    let mut push = |p: u64| {
                        let next = (mask | (1 << j), p);
                        if alive(&p) && seen.insert(next) {
                            todo.push(next);
                        }
                    };
                    match act {
                        Some(act) => Self::paid(pool, act).into_iter().for_each(|p| push(p + m)),
                        None => push(pool + m),
                    }
                }
            }
        }
        if !rest.is_empty() {
            pools = seen.into_iter().map(|x| x.1).collect();
            pools.sort_unstable();
            pools.dedup();
        }
        // the pip multisets the pools of each total can pay; a cost counts at the largest total that pays its pips
        let mut by_total: Vec<(u32, Bits)> = vec![];
        let mut kinds = [0u32; 6];
        for p in pools {
            let of: [u32; 6] = std::array::from_fn(|k| u32::from((p >> (8 * k)) as u8));
            let total: u32 = of.iter().sum();
            let mut payable = [u64::MAX; 8];
            for k in 0..6 {
                kinds[k] = kinds[k].max(of[k]);
                if sets.asked & (1 << k) != 0 {
                    sets.costs.limit(&mut payable, 1 << k, of[k]);
                }
            }
            match by_total.iter_mut().find(|x| x.0 == total) {
                Some(x) => x.1.iter_mut().zip(&payable).for_each(|(a, b)| *a |= b),
                None => by_total.push((total, payable)),
            }
        }
        by_total.sort_unstable_by_key(|x| std::cmp::Reverse(x.0));
        let (mut costs, mut value, mut counted) = (0u64, 0u64, [0u64; 8]);
        for (total, mut payable) in by_total {
            payable.iter_mut().zip(&counted).for_each(|(a, b)| *a &= !b);
            let more = sets.costs.count(&payable, total);
            (costs, value) = (costs + more.0, value + more.1);
            counted.iter_mut().zip(&payable).for_each(|(a, b)| *a |= b);
        }
        sets.encode(
            costs.saturating_sub(1),
            value,
            kinds.iter().sum(),
            (0..6).filter(|&k| sets.asked & (1 << k) != 0).map(|k| kinds[k]).sum(),
        )
    }
}

/// what the units `free` picks of `u` can still make, by the measure that suits `u` (the same for all the leftovers of
/// one board)
fn worth(g: &Game, u: &[Unit], sets: &Sets, free: impl Fn(usize) -> bool, life: Option<i32>) -> u128 {
    if let Some(pools) = Pools::of(g, u, life) {
        return pools.count(sets, free);
    }
    worth_of(sets, &reaches(g, u, sets, free, life), |_| true)
}

/// the permanent a tap of unit w takes: its own, or the land its Aura is on
fn tapped_by(g: &Game, w: &Unit) -> Option<PermId> {
    match w.src {
        Source::Land(x) | Source::RestrLand(x) | Source::Perm(x) | Source::Priest(x, _) | Source::SacLand(x) => Some(x),
        Source::LandAura(a) => g.perm(a).attached,
        _ => None,
    }
}

/// how good what a payment leaves is, the smallest first: as few creatures convoked, as little attack tapped
/// (`attack_weight`: a creature only lent its mana pays after the other sources), as few sources that stay tapped, then
/// what it keeps (`Kept`), then as few taps of what is no land as may be (where both leave the same, lands pay first),
/// then as few taps, then what stays untapped or floats
type LeftKey = (usize, u32, usize, std::cmp::Reverse<Kept>, usize, usize, std::cmp::Reverse<u128>);
/// `LeftKey` without its last part, the costly one (`left_after`)
type LeftHead = (usize, u32, usize, std::cmp::Reverse<Kept>, usize, usize);
/// what a payment keeps, the greater the better. Between two payments that both leave `MANY_COLOURED` coloured mana or
/// more, the other uses of the sources left untapped decide first (decision B)
#[derive(Debug, Clone, Copy, Default)]
struct Kept {
    /// what stays untapped (`worth`)
    untapped: u128,
    /// the most coloured mana of the payer's colours that stays untapped, and the other uses kept with it (`uses_kept`)
    coloured: u32,
    uses: u32,
}

/// with this much coloured mana left, a spare one is worth less than what a source could otherwise still do
const MANY_COLOURED: u32 = 5;

impl Ord for Kept {
    /// (not transitive across `MANY_COLOURED`: it compares two payments, and is not for sorting)
    fn cmp(&self, o: &Kept) -> std::cmp::Ordering {
        let uses = match self.coloured >= MANY_COLOURED && o.coloured >= MANY_COLOURED {
            true => self.uses.cmp(&o.uses),
            false => std::cmp::Ordering::Equal,
        };
        uses.then_with(|| self.untapped.cmp(&o.untapped))
    }
}

impl PartialOrd for Kept {
    fn partial_cmp(&self, o: &Kept) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

impl PartialEq for Kept {
    fn eq(&self, o: &Kept) -> bool {
        self.cmp(o).is_eq()
    }
}

impl Eq for Kept {}

/// What a tap of permanent m for mana would take from its controller this turn besides the mana: its attack, still
/// ahead (in their turn before combat), and an ability of its own that asks {T} (one for each)
fn other_uses(g: &Game, m: PermId) -> u32 {
    let body = animated_body(g, m).unwrap_or(m);
    if g.is_creature(body) && crate::engine::combat::tap_sick(g, body) {
        return 0; // neither, the turn it arrives
    }
    let x = g.perm(m);
    let attacks = g.is_creature(body)
        && g.active == Some(x.owner)
        && matches!(g.step, Step::Start | Step::Main1)
        && crate::engine::values::epow(g, body) > 0
        && !crate::engine::combat::kw(g, body, "defender");
    let ability = !x.neutered && x.cd.is_some_and(|c| TAP_ABILITY_CARDS.binary_search(&&*g.db.get(c).name).is_ok());
    u32::from(attacks) + u32::from(ability)
}

/// by unit, `other_uses` of the permanent its tap takes
fn use_weights(g: &Game, u: &[Unit]) -> Vec<u32> {
    let mut last: Option<(PermId, u32)> = None;
    u.iter()
        .map(|w| {
            let Some(m) = tapped_by(g, w) else { return 0 };
            if let Some((_, n)) = last.filter(|x| x.0 == m) {
                return n;
            }
            let n = other_uses(g, m);
            last = Some((m, n));
            n
        })
        .collect()
}

/// the other uses (`weights`) of the permanents none of whose units, as `free` picks them, is tapped. (An ability with
/// no {T} taps nothing)
fn uses_kept(g: &Game, u: &[Unit], weights: &[u32], free: impl Fn(usize) -> bool) -> u32 {
    let no_tap = |w: &Unit| w.act.is_some_and(|a| !a.spec.tap && matches!(a.spec.plain, Plain::None));
    let mut seen: Vec<PermId> = vec![];
    let mut sum = 0;
    for i in (0..u.len()).filter(|&i| weights[i] > 0) {
        let Some(m) = tapped_by(g, &u[i]) else { continue };
        if seen.contains(&m) {
            continue;
        }
        seen.push(m);
        if (0..u.len()).all(|j| free(j) || no_tap(&u[j]) || tapped_by(g, &u[j]) != Some(m)) {
            sum += weights[i];
        }
    }
    sum
}

/// the most coloured mana of the colours that count for the payer that the units `free` picks make together
fn coloured_left(sets: &Sets, reach: &[Option<Reach>], free: impl Fn(usize) -> bool) -> u32 {
    most_of_set(reach, &free, usize::from(sets.asked & 31), None)
}

/// does a tap of `src` take something other than a land (a rock, a creature, a Treasure, a sacrificed land)?
fn not_a_land_tap(src: Source) -> bool {
    !matches!(src, Source::Land(_) | Source::RestrLand(_) | Source::LandAura(_) | Source::Pool(_))
}

/// does unit w's permanent stay tapped once it is tapped (Mana Vault, Grim Monolith)? Then it is not tapped to use only
/// part of its mana where a source that untaps will do (all of it used, it is weighed as any other source)
fn holds_tapped(g: &Game, w: &Unit) -> bool {
    matches!(w.src, Source::Perm(m) if crate::engine::values::card_tag(g, m, Tag::Nountap))
}

/// how many such sources a payment that used `used` taps and leaves some mana of
fn held_tapped(g: &Game, u: &[Unit], used: &[u32]) -> usize {
    (0..u.len()).filter(|&i| used[i] > 0 && used[i] < u[i].amt && holds_tapped(g, &u[i])).count()
}

/// how much attack the taps of a payment that used `used` take
fn attacking(g: &Game, u: &[Unit], used: &[u32]) -> u32 {
    (0..u.len()).filter(|&i| used[i] > 0).map(|i| unit_attack(g, &u[i])).sum()
}

/// does unit w's tap take a second permanent (Springleaf Drum's creature)?
fn taps_a_second(g: &Game, w: &Unit) -> bool {
    matches!(w.src, Source::Perm(m) if crate::impls::rules::SECOND_TAP_SOURCES.contains(&&*g.perm(m).name))
}

fn convoked(u: &[Unit], plan: &Plan) -> usize {
    u.iter().zip(&plan.used).filter(|(w, n)| w.shape == Shape::Convoke && **n > 0).count()
}

fn left_key(g: &Game, u: &[Unit], sets: &Sets, plan: &Plan) -> LeftKey {
    let life = life_after(g, u, plan);
    let free = untouched(g, u, &plan.used);
    let untapped = worth(g, u, sets, &free, life);
    let coloured = coloured_left(sets, &reaches(g, u, sets, &free, life), |_| true);
    let uses = uses_kept(g, u, &use_weights(g, u), &free);
    let (convoked, attack, held, kept, others, taps) = left_head(g, u, plan, Kept { untapped, coloured, uses });
    (convoked, attack, held, kept, others, taps, std::cmp::Reverse(left_after(g, u, sets, plan)))
}

/// the payer's life once `plan` is paid
fn life_after(g: &Game, u: &[Unit], plan: &Plan) -> Option<i32> {
    u.iter().find_map(|w| payer(g, w.src)).map(|p| g.player(p).life - plan.price.loss)
}

/// which units a payment that uses `used` leaves as they are: their mana unused, their permanent untapped
fn untouched<'a>(g: &'a Game, u: &'a [Unit], used: &'a [u32]) -> impl Fn(usize) -> bool + 'a {
    let tapped: Vec<PermId> = (0..u.len()).filter(|&i| used[i] > 0).filter_map(|i| tapped_by(g, &u[i])).collect();
    move |i| used[i] == 0 && tapped_by(g, &u[i]).is_none_or(|x| !tapped.contains(&x))
}

/// `left_key` but for what stays untapped or floats; `kept`: what the payment keeps (`Kept`)
fn left_head(g: &Game, u: &[Unit], plan: &Plan, kept: Kept) -> LeftHead {
    let used = &plan.used;
    // (a land and the Aura on it are one tap; a Drum's takes a creature too)
    let second = (0..u.len()).filter(|&i| used[i] > 0 && taps_a_second(g, &u[i])).count();
    let mut taps: Vec<PermId> = (0..u.len()).filter(|&i| used[i] > 0).filter_map(|i| tapped_by(g, &u[i])).collect();
    taps.sort_unstable();
    taps.dedup();
    let loose = (0..u.len()).filter(|&i| used[i] > 0 && tapped_by(g, &u[i]).is_none());
    let taps = taps.len() + second + loose.count();
    let mut others: Vec<(Option<PermId>, usize)> = (0..u.len())
        .filter(|&i| used[i] > 0 && not_a_land_tap(u[i].src))
        .map(|i| tapped_by(g, &u[i]).map_or((None, i), |x| (Some(x), 0)))
        .collect();
    others.sort_unstable();
    others.dedup();
    let others = others.len() + second;
    (convoked(u, plan), attacking(g, u, used), held_tapped(g, u, used), std::cmp::Reverse(kept), others, taps)
}

/// what stays untapped or floats once `plan` is paid (`worth`)
fn left_after(g: &Game, u: &[Unit], sets: &Sets, plan: &Plan) -> u128 {
    let planned = as_planned(u, &plan.col);
    let p = u.iter().find_map(|w| payer(g, w.src));
    let floats = float_plan(g, p, &planned, &plan.used, &plan.col);
    left_with(g, u, sets, plan, &planned, &floats)
}

/// `left_after` with what the payment floats already worked out; `planned`: the units as the plan taps them
fn left_with(g: &Game, u: &[Unit], sets: &Sets, plan: &Plan, planned: &[Unit], floats: &[Floats]) -> u128 {
    let life = life_after(g, u, plan);
    let (mut now, _) = left_untapped(g, planned, &plan.used, &plan.col);
    now.extend(floats.iter().flatten().map(|&(kind, n, _)| float_unit(kind, n)));
    // (of a board counted exactly, what is left is counted so too, with or without an activation in it: the two counts
    // are not comparable)
    match Pools::of(g, u, life).and_then(|_| Pools::any(g, &now, life)) {
        Some(pools) => pools.count(sets, |_| true),
        None => worth(g, &now, sets, |_| true, life),
    }
}

/// the most choices of activations weighed for one payment (the board's distinct sources with one, each on or off)
const CHOICES: usize = 4096;

/// Every choice of which mana abilities with a cost are activated, sources alike taken alike, none activated first.
/// `f` gets the units as that choice taps them, those activated, and the pips their costs ask (marks of their own,
/// `PIPS`); true stops
/// do two activations do the same, whatever cards print them? (Two Signets of other colours don't; a Coffers-like
/// pair under other names does: as kinds apart, a board of them took hundreds of milliseconds a payment)
fn same_ability(a: Option<&Act>, b: Option<&Act>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let unnamed = |x: &Act| Spec { name: "", ..*x.spec };
            (a.generic, a.pips, a.hybrid, a.cols, a.amt, a.shape, a.per, a.untaps, unnamed(a))
                == (b.generic, b.pips, b.hybrid, b.cols, b.amt, b.shape, b.per, b.untaps, unnamed(b))
        }
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn each_choice(g: &Game, u: &[Unit], mut f: impl FnMut(Vec<Unit>, &[usize], &str) -> bool) {
    let auras = if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) { hosts(g, u) } else { vec![] };
    let hosting = |i: usize| auras.contains(&Some(i));
    // the sources alike in all that matters, by kind (an Aura on one makes it like no other)
    let mut kinds: Vec<Vec<usize>> = vec![];
    for (i, w) in u.iter().enumerate().filter(|x| x.1.act.is_some()) {
        let alike = |k: &&mut Vec<usize>| {
            let x = u[k[0]];
            (x.cols, x.amt, x.lent, x.lent_n, x.extra, x.shape, x.last)
                == (w.cols, w.amt, w.lent, w.lent_n, w.extra, w.shape, w.last)
                && same_ability(x.act, w.act)
                && !hosting(k[0])
                && !hosting(i)
                && can_hurt(g, x.src) == can_hurt(g, w.src)
        };
        match kinds.iter_mut().find(alike) {
            Some(k) => k.push(i),
            None => kinds.push(vec![i]),
        }
    }
    // for each kind, the ways to take some of it: how many, and of those how many pay the hybrid pip with its second
    // colour
    let options: Vec<Vec<(usize, usize)>> = kinds
        .iter()
        .map(|k| {
            let hybrid = u[k[0]].act.is_some_and(|a| !a.hybrid.is_empty());
            (0..=k.len()).flat_map(|n| (0..=if hybrid { n } else { 0 }).map(move |second| (n, second))).collect()
        })
        .collect();
    let mut take = vec![0usize; kinds.len()];
    for _ in 0..CHOICES {
        let mut v = u.to_vec();
        let mut chosen = vec![];
        let (mut any, mut coloured) = (0u32, String::new());
        for (k, members) in kinds.iter().enumerate() {
            let (n, second) = options[k][take[k]];
            for (j, &i) in members.iter().enumerate() {
                if j >= n {
                    v[i] = not_activated(&v[i]);
                    // (an Aura's mana comes only with a tap of the land)
                    for (a, &host) in auras.iter().enumerate() {
                        if host == Some(i) && v[i].amt == 0 && v[i].lent_n == 0 {
                            v[a].amt = 0;
                        }
                    }
                    continue;
                }
                v[i] = activated(&v[i]);
                chosen.push(i);
                let Some(mut act) = v[i].act else { continue };
                any += u32::from(act.generic);
                if !act.hybrid.is_empty() {
                    let mut chosen_hybrid = *act;
                    let of: Vec<usize> = (0..5).filter(|&c| act.hybrid.has(PIPS[c])).collect();
                    let c = of[usize::from(j < second).min(of.len() - 1)];
                    chosen_hybrid.pips[c] += 1;
                    chosen_hybrid.hybrid = Colors::NONE;
                    act = kept(chosen_hybrid);
                    v[i].act = Some(act);
                }
                for (&pip, &n) in COST_PIPS.iter().zip(&act.pips) {
                    coloured.extend(std::iter::repeat_n(pip, usize::from(n)));
                }
            }
        }
        if any > 0 && chosen.len() == 1 {
            // (one activated source can't pay what activates itself)
            coloured.extend(std::iter::repeat_n('S', any as usize));
        } else if any > 0 {
            // (with generic costs alone, one of them is paid by mana that needs no activation)
            coloured.push(if coloured.is_empty() { 'S' } else { 'T' });
            coloured.extend(std::iter::repeat_n('T', any as usize - 1));
        }
        if f(v, &chosen, &coloured) {
            return;
        }
        // the next choice
        let Some(k) = (0..kinds.len()).find(|&k| take[k] + 1 < options[k].len()) else { break };
        take[k] += 1;
        take[..k].fill(0);
    }
}

/// `plan_priced` where a source has a mana ability that costs mana: every choice of which of them are activated, their
/// costs asked beside the payment's own, the best plan by `cost_key`, then by what it leaves (`left_key`).
/// `first_only`: the first payment found will do. `whole`: the board `u` is taken from, where `u` offers only some of
/// its sources: what a choice leaves is read there
fn plan_filtered(
    g: &Game,
    u: &[Unit],
    whole: Option<&[Unit]>,
    generic: u32,
    pips: &str,
    pool_first: bool,
    first_only: bool,
) -> Option<Plan> {
    let who = u.iter().find_map(|w| payer(g, w.src));
    let mut best: Option<((CostKey, LeftKey), Plan)> = None;
    let mut sets = None;
    each_choice(g, u, |mut v, chosen, costs| {
        let all = [pips, costs].concat();
        if !enough(&v, generic, &all) {
            return false;
        }
        let planned = counted_plan(&mut v, chosen, |v| plan_plain(g, v, generic, &all, pool_first));
        let Some(mut plan) = planned else { return false };
        // (each activated one pays, or is a land tapped for its Aura's mana)
        let auras = if v.iter().any(|w| matches!(w.src, Source::LandAura(_))) { hosts(g, &v) } else { vec![] };
        let pays = |i: usize| plan.used[i] > 0 || (0..auras.len()).any(|a| plan.used[a] > 0 && auras[a] == Some(i));
        if !chosen.iter().all(|&i| pays(i)) {
            return false;
        }
        // (an ability that untaps a permanent for another tap: that one has made its own mana too)
        let spent = |i: usize| match v[i].act.and_then(|a| a.untaps) {
            Some((x, true)) => (0..v.len()).any(|j| v[j].src == Source::Perm(x) && pays(j)),
            _ => true,
        };
        if !chosen.iter().all(|&i| spent(i)) {
            return false;
        }
        for &i in chosen {
            plan.col[i].push(OWN_FILTER);
        }
        let cost = cost_key(g, who, plan.lr, plan.price);
        if first_only {
            best = Some(((cost, (0, 0, 0, std::cmp::Reverse(Kept::default()), 0, 0, std::cmp::Reverse(0))), plan));
            return true;
        }
        if best.as_ref().is_none_or(|b| cost <= b.0.0) {
            let key = (cost, left_key(g, whole.unwrap_or(u), sets.get_or_insert_with(|| Sets::of(g, who)), &plan));
            if best.as_ref().is_none_or(|b| key < b.0) {
                best = Some((key, plan));
            }
        }
        false
    });
    best.map(|b| b.1)
}

/// `most` where a source has a mana ability that costs mana: the most of any choice of activations whose costs can be
/// paid, what they cost taken off
pub(crate) fn most_activated(g: &Game, p: PlayerId, u: &[Unit]) -> u32 {
    if let Some(total) = most_by_gain(g, p, u) {
        return total;
    }
    let mut best = 0;
    each_choice(g, u, |v, chosen, costs| {
        let cost = costs.len() as u32;
        let room = crate::engine::mana_search::most_plain(g, p, &v);
        let can = |total: u32| {
            let plan = |v: &[Unit]| {
                greedy_plan(g, v, total, costs, false)
                    .or_else(|| crate::engine::mana_search::exact(g, v, total, costs, false, None, true))
            };
            enough(&v, total, costs) && counted_plan(&mut v.clone(), chosen, plan).is_some()
        };
        // (what can be paid in all, any less can too: the most is tried first, then the range halved)
        let top = room.saturating_sub(cost);
        if top > best {
            if can(top) {
                best = top;
            } else if can(best + 1) {
                let (mut low, mut high) = (best + 1, top);
                while low + 1 < high {
                    let mid = low + (high - low) / 2;
                    if can(mid) {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                best = low;
            }
        }
        false
    });
    best
}

/// `most_activated` with no search, for the usual board: every ability that adds more than it costs asks generic mana
/// only, any mana it can be paid with will do, and no tap of anything costs life. Then each such ability that can be paid
/// for adds its gain, the cheapest first (the pool only grows). None: search
fn most_by_gain(g: &Game, p: PlayerId, u: &[Unit]) -> Option<u32> {
    if u.iter().any(|w| matches!(w.src, Source::LandAura(_)) || can_hurt(g, w.src) || w.lent_n > 0) {
        return None;
    }
    let plain: Vec<Unit> = u.iter().map(not_activated).collect();
    // (cost, what activating adds beyond the plain ability, that ability's mana)
    let mut gains: Vec<(u32, u32, u32)> = vec![];
    let mut own_too = 0;
    for (w, off) in u.iter().zip(&plain) {
        let Some(act) = w.act else { continue };
        let gain = activated(w).amt.saturating_sub(act.cost() + off.amt);
        if gain == 0 {
            continue;
        }
        if act.pips != [0; 5] || !act.hybrid.is_empty() || act.spec.restr != Restr::None {
            return None;
        }
        // (two with a plain ability of their own: one's cost may take the other's)
        own_too += u32::from(off.amt > 0);
        gains.push((act.cost(), gain, if seeds(g, off) { off.amt } else { 0 }));
    }
    if own_too > 1 {
        return None;
    }
    let mut total = crate::engine::mana_search::most_plain(g, p, &plain);
    if gains.is_empty() {
        return Some(total);
    }
    let mut pool: u32 = plain.iter().filter(|w| seeds(g, w)).map(|w| w.amt).sum();
    // (one that gives up a plain ability of its own goes last, and what starts it must be there without that mana: the
    // others' mana that its plain tap started is not)
    gains.sort_unstable_by_key(|x| (x.2 > 0, x.0));
    let (start, others) = (pool, gains.clone());
    for (cost, gain, own) in gains {
        let reach = match own {
            0 => pool,
            _ => others
                .iter()
                .filter(|x| x.2 == 0)
                .fold(start.saturating_sub(own), |q, x| if q >= x.0 { q.saturating_add(x.1) } else { q }),
        };
        if reach >= cost {
            pool = pool.saturating_add(gain);
            total = total.saturating_add(gain);
        }
    }
    Some(total)
}

/// a payment: how many of each unit's mana it uses, the pips each pays, and what it costs in life
#[derive(Clone)]
pub(crate) struct Plan {
    pub used: Vec<u32>,
    pub col: Vec<String>,
    pub price: Price,
    /// the last resorts it uses up
    pub lr: u32,
}

/// The unit of the land an Aura's unit is on (a tap of that land is what makes the Aura's mana)
pub(crate) fn hosts(g: &Game, u: &[Unit]) -> Vec<Option<usize>> {
    u.iter()
        .map(|w| {
            let Source::LandAura(a) = w.src else { return None };
            let l = g.perm(a).attached?;
            u.iter().position(|h| matches!(h.src, Source::Land(x) | Source::RestrLand(x) if x == l))
        })
        .collect()
}

/// is w an Aura's mana on a land that can't be tapped for it without taking the last of the life?
fn host_kills(g: &Game, u: &[Unit], w: &Unit, life: Option<i32>) -> bool {
    let (Source::LandAura(a), Some(life)) = (w.src, life) else { return false };
    let Some(l) = g.perm(a).attached else { return false };
    u.iter().any(|h| matches!(h.src, Source::Land(x) if x == l) && can_hurt(g, h.src) && tap_price(g, h).loss >= life)
}

/// what tapping the land of unit w costs when none of its own mana is used (`land_aura_taps` taps it for its Aura)
pub(crate) fn tap_price(g: &Game, w: &Unit) -> Price {
    cheapest(g, w, 0, "").map_or_else(Price::default, |x| x.0)
}

/// What the plan's price changes by when unit i is first used: an Aura's mana needs its land tapped (charged once), and
/// a land so charged has that part paid already
pub(crate) fn host_price(g: &Game, u: &[Unit], host: &[Option<usize>], used: &[u32], i: usize) -> Price {
    if used[i] > 0 {
        return Price::default();
    }
    let charged = |h: usize| (0..u.len()).any(|j| j != i && host[j] == Some(h) && used[j] > 0);
    match host[i] {
        Some(h) if used[h] == 0 && !charged(h) => tap_price(g, &u[h]),
        Some(_) => Price::default(),
        None if charged(i) => Price::default() - tap_price(g, &u[i]),
        None => Price::default(),
    }
}

/// A Scion or Spawn shows a convoked spell two units: sacrificed for its mana, or tapped for convoke. Never both for one
/// cost (mana abilities come first, and the creature is tapped as the cost is paid: CR 601.2g-h, 702.51a). For each such
/// unit, the other one; empty where there is none
pub(crate) fn rivals(u: &[Unit]) -> Vec<Option<usize>> {
    let mut v = vec![];
    for (j, w) in u.iter().enumerate().filter(|x| x.1.shape == Shape::Convoke) {
        let Source::Perm(m) = w.src else { continue };
        if let Some(i) = u.iter().position(|x| x.src == Source::Scion(m)) {
            v.resize(u.len(), None);
            (v[i], v[j]) = (Some(j), Some(i));
        }
    }
    v
}

/// is unit i's creature used the other way already (`rivals`)?
pub(crate) fn rival_used(rivals: &[Option<usize>], used: &[u32], i: usize) -> bool {
    rivals.get(i).copied().flatten().is_some_and(|j| used[j] > 0)
}

/// what a payment given unit by unit costs in life, as `Plan::price` of the planner's own (`engine::reserve`)
pub(crate) fn price_of(g: &Game, u: &[Unit], used: &[u32], col: &[String]) -> Price {
    let v = as_planned(u, col);
    let host = if v.iter().any(|w| matches!(w.src, Source::LandAura(_))) { hosts(g, &v) } else { vec![] };
    let mut total = Price::default();
    for (i, w) in v.iter().enumerate() {
        if used[i] > 0 && can_hurt(g, w.src) {
            total = total + cheapest(g, w, used[i], &col[i]).map_or_else(Price::default, |x| x.0);
        } else if used[i] == 0 && (0..host.len()).any(|a| used[a] > 0 && host[a] == Some(i)) {
            total = total + tap_price(g, w); // the land tapped for its Aura's mana alone
        }
    }
    total
}

/// Python's `plan_pay`, with its tie-breaking (the first best unit wins): coloured pips first (the scarcest colour
/// first), then generic mana, one source at a time, never looking back.
/// how much of `n` more generic mana the tap of w already paying `used` mana (pips `col`) can give: Nykthos, one of
/// whose colours paid a pip, makes no more than its devotion to that one
fn generic_room(g: &Game, w: &Unit, lent: bool, used: u32, col: &str, mut n: u32) -> u32 {
    if !lent && w.shape == Shape::Filter && w.act.is_some_and(|a| a.per != [0; 5]) {
        let r = counts(col);
        while n > 0 && !fits(g, w, false, used + n, r) {
            n -= 1;
        }
    }
    n
}

fn greedy_plan(g: &Game, u: &[Unit], generic: u32, pips: &str, pool_first: bool) -> Option<Plan> {
    let mut rem: Vec<u32> = u.iter().map(|w| w.amt).collect();
    let mut used = vec![0u32; u.len()];
    let mut col = vec![String::new(); u.len()];
    // which ability each used unit was tapped for (true: the lent one), and the price of its tap so far
    let mut mode = vec![false; u.len()];
    let mut paid = vec![Price::default(); u.len()];
    let mut total = Price::default();
    let auras = u.iter().any(|w| matches!(w.src, Source::LandAura(_)));
    let host = if auras { hosts(g, u) } else { vec![None; u.len()] };
    let who = u.iter().find_map(|w| payer(g, w.src));
    let rival = rivals(u);
    // the life the AI has left covers it (a person decides for themself)
    let ok = |c: Price| who.is_none_or(|p| within(g, p, c));
    let hurt: Vec<bool> = u.iter().map(|w| can_hurt(g, w.src)).collect();
    let priced = |i: usize, lent: bool, n: u32, col: &str| {
        if hurt[i] { ability_price(g, &u[i], lent, n, col) } else { Price::default() }
    };
    let mut order: Vec<char> = pips.chars().collect();
    // a creature only lent its mana is tapped after the other sources, the smallest attacker first
    let attack: Vec<u32> = u.iter().map(|w| unit_attack(g, w)).collect();
    let tapped = |i: usize| !pool_first || !matches!(u[i].src, Source::Pool(_));
    order.sort_by_key(|&c| {
        (0..u.len())
            .filter(|&i| match c {
                'C' => makes_c(g, &u[i]),
                'S' => seeds(g, &u[i]) || u[i].lent_n > 0,
                'T' => true,
                _ => u[i].colours().has(c.to_ascii_uppercase()),
            })
            .map(|i| rem[i])
            .sum::<u32>()
    }); // stable
    // pool first, not a restricted float, last resorts late, painless first, a tapped source first, attackers late,
    // colours, a lent one mana late
    type PipKey = (bool, bool, bool, bool, bool, u32, u32, bool, u32);
    for c in order {
        let mut best: Option<(usize, PipKey, bool, Price, Price)> = None;
        for (i, w) in u.iter().enumerate() {
            let fresh = used[i] == 0;
            if !fresh && rem[i] == 0 || rival_used(&rival, &used, i) {
                continue;
            }
            // (a unit that can't make this colour by any means: the common case, told at once)
            let of = c.to_ascii_uppercase();
            if !matches!(c, 'C' | 'S' | 'T') && !w.cols.has(of) && !w.lent.has(of) && !w.extra.has(of) {
                continue;
            }
            let mut r = counts(&col[i]);
            count_pip(&mut r, c);
            // a unit of several mana pays only the colours it can make together (`Shape`)
            let own = (fresh || !mode[i]) && fits(g, w, false, used[i] + 1, r);
            let lent = w.lent_n > 0 && (fresh || mode[i]) && fits(g, w, true, used[i] + 1, r);
            if !own && !lent {
                continue;
            }
            let (own_cost, lent_cost) = if hurt[i] {
                let mut pips = col[i].clone();
                pips.push(c);
                let cost = |lent: bool| ability_price(g, w, lent, used[i] + 1, &pips);
                (own.then(|| cost(false)), lent.then(|| cost(true)))
            } else {
                (own.then(Price::default), lent.then(Price::default))
            };
            let (use_lent, price) = match (own_cost, lent_cost) {
                (Some(o), Some(l)) if l.loss < o.loss => (true, l),
                (Some(o), _) => (false, o),
                (None, Some(l)) => (true, l),
                (None, None) => continue,
            };
            let mut next = total - paid[i] + price;
            if auras {
                next = next + host_price(g, u, &host, &used, i);
            }
            if !ok(next) {
                continue;
            }
            // a Lotus already paying a colour is that colour only
            let colours = if w.shape == Shape::One && !col[i].is_empty() { 1 } else { w.colours().count() };
            // the lent ability's one mana gives up the rest of the own one: among equals, the source that loses least
            let lost = if use_lent && fresh { w.amt.saturating_sub(w.lent_n) } else { 0 };
            let k = (
                tapped(i),
                !restricted_float(w.src),
                w.last,
                price.loss > paid[i].loss,
                // (a chosen "{1}, {T}" source is paid for already: its mana goes first)
                fresh && w.shape != Shape::Filter,
                attack[i],
                colours,
                use_lent,
                lost,
            );
            if best.is_none_or(|b| k < b.1) {
                best = Some((i, k, use_lent, price, next));
            }
        }
        let (i, _, use_lent, price, next) = best?;
        if used[i] == 0 {
            mode[i] = use_lent;
            rem[i] = ability(&u[i], use_lent).map_or(0, |a| a.1);
        }
        rem[i] -= 1;
        used[i] += 1;
        col[i].push(c);
        (total, paid[i]) = (next, price);
    }
    let mut need = generic;
    while need > 0 {
        let avail: Vec<(char, u32)> = WUBRG
            .iter()
            .map(|&c| (c, (0..u.len()).filter(|&i| u[i].colours().has(c)).map(|i| rem[i]).sum::<u32>()))
            .collect();
        // Emrakul, the Exigent Doom: its cast untaps the lands, so they pay first (after the painless ones, before the pain)
        let lands_first = g.pay_for.is_some_and(|c| &*g.db.get(c).name == "Emrakul, the Exigent Doom");
        // pool first, Karn's mana first, Treasure last, life late, a tapped source first, pain lands late, attackers late,
        // rocks after lands (Emrakul), waste, colours, scarcity
        type Key = (bool, bool, bool, bool, bool, bool, u32, bool, u32, u32, i64);
        let mut best: Option<(usize, Key, bool, Price, Price)> = None;
        for (i, w) in u.iter().enumerate() {
            let fresh = used[i] == 0;
            if rem[i] == 0 && !(fresh && w.lent_n > 0) || rival_used(&rival, &used, i) {
                continue;
            }
            let pips = &col[i];
            let cost = |lent: bool, n: u32| priced(i, lent, n, pips);
            let host_cost = if auras { host_price(g, u, &host, &used, i) } else { Price::default() };
            // an untouched source whose own ability would cost life pays one generic mana or so with the lent one
            let use_lent = if fresh {
                w.lent_n > 0 && {
                    let own = cost(false, need.min(w.amt));
                    w.amt == 0
                        || (cost(true, need.min(w.lent_n)).loss < own.loss
                            && (need <= w.lent_n || !ok(total + host_cost + own)))
                }
            } else {
                mode[i]
            };
            let left = generic_room(g, w, use_lent, used[i], pips, if fresh && use_lent { w.lent_n } else { rem[i] });
            if left == 0 {
                continue;
            }
            let price = cost(use_lent, used[i] + left.min(need));
            let next = total - paid[i] + price + host_cost;
            if !ok(next) {
                continue;
            }
            let waste = if used[i] > 0 { 0 } else { left.saturating_sub(need) };
            let scarce = avail.iter().filter(|(c, _)| w.colours().has(*c)).map(|x| x.1).min().unwrap_or(0);
            let k = (
                tapped(i),
                !restricted_float(w.src),
                w.last,
                price.loss > paid[i].loss,
                fresh && w.shape != Shape::Filter,
                // (an ability lent to it costs none of the land's life)
                fresh && is_pain(g, w.src) && !use_lent && w.shape != Shape::Lent,
                attack[i],
                lands_first && !matches!(w.src, Source::Land(_) | Source::RestrLand(_) | Source::LandAura(_)),
                waste,
                w.colours().count(),
                -(scarce as i64),
            );
            if best.is_none_or(|b| k < b.1) {
                best = Some((i, k, use_lent, price, next));
            }
        }
        let (i, _, use_lent, price, next) = best?;
        if used[i] == 0 {
            mode[i] = use_lent;
            rem[i] = ability(&u[i], use_lent).map_or(0, |a| a.1);
        }
        let take = generic_room(g, &u[i], mode[i], used[i], &col[i], rem[i].min(need));
        rem[i] -= take;
        used[i] += take;
        need -= take;
        (total, paid[i]) = (next, price);
    }
    activation_order(g, u, &used, &col)?;
    let lr = (0..u.len()).filter(|&i| used[i] > 0 && u[i].last).count() as u32;
    Some(Plan { used, col, price: total, lr })
}

/// `own_used` for a unit whose ability the planner has already chosen (`lent`): is it the one printed on the source?
fn own_used_as(g: &Game, w: &Unit, lent: bool, col: &str) -> bool {
    match w.src {
        Source::Land(l) if exigent_grant(g, l) => match w.shape {
            Shape::Lent => false,
            _ if lent => true,
            Shape::OrC { .. } => !col.chars().all(|c| c == 'C'),
            Shape::Free => !(w.cols.is_empty() && w.amt <= 2),
            _ => true,
        },
        _ => !lent && w.shape != Shape::Lent,
    }
}

fn can_pay_mana(g: &Game, p: PlayerId, generic: u32, pips: &str, convoke: bool) -> bool {
    if crate::human::is_human(g, p) {
        if g.reach == Some(p) {
            return crate::human::mana::could_pay(g, p, generic, pips);
        }
        return crate::human::mana::pool_can_pay(g, p, generic, pips); // practice mode: from the person's pool
    }
    payable(g, &mana_units(g, p, convoke), generic, pips)
}

/// All K'rrik substitutions for a non-spell cost, with any other life cost checked in the same sum.
pub fn ability_payments(
    g: &Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    besides: i32,
    convoke: bool,
) -> Vec<(i32, String)> {
    let phy: String =
        if crate::impls::krrik::out(g, p) { pips.chars().filter(|&c| c == 'B').collect() } else { String::new() };
    symbol_choices(pips, &phy)
        .into_iter()
        .filter(|(life, left)| {
            can_pay_life(g, p, life.saturating_add(besides))
                && (crate::human::is_human(g, p)
                    || *life == 0
                    || g.player(p).life - life >= crate::impls::krrik::LIFE_FLOOR)
                && if crate::human::is_human(g, p) {
                    can_pay_mana(g, p, generic, left, convoke)
                } else {
                    let _life = reserve_life(life.saturating_add(besides));
                    payable(g, &mana_units(g, p, convoke), generic, left)
                }
        })
        .collect()
}

pub fn can_pay(g: &Game, p: PlayerId, generic: u32, pips: &str, convoke: bool) -> bool {
    if paying(g).is_none() && pips.contains('B') && crate::impls::krrik::out(g, p) {
        return !ability_payments(g, p, generic, pips, 0, convoke).is_empty();
    }
    can_pay_mana(g, p, generic, pips, convoke)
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
    can_pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), convoke, 0)
}

pub fn can_pay_spell_with_life(
    g: &Game,
    p: PlayerId,
    c: CardId,
    generic: u32,
    pips: &str,
    convoke: bool,
    life: i32,
) -> bool {
    if !can_pay_life(g, p, life) {
        return false;
    }
    if crate::human::is_human(g, p) {
        if g.reach == Some(p) {
            return crate::human::mana::could_pay_card(g, p, c, generic, pips);
        }
        return crate::human::mana::card_cost_problem(g, p, c, generic, pips).is_none();
    }
    if forbidden_where_held(g, p, c) {
        return false; // as `pay_spell`, so that a check and its payment agree
    }
    if crate::engine::cast::extra_held_from_mana(g, c) {
        let _life = reserve_life(life);
        let cost = Cost::new(generic, pips.to_string());
        return crate::engine::reserve::leaving_extra(&mut g.clone(), p, c, &cost, convoke).unwrap_or(None).is_some();
    }
    let _peek = peek(c);
    let _life = reserve_life(life);
    payable(g, &units(g, p, convoke, false, Some(c)), generic, pips)
}

/// The AI exerts Arena of Glory for a creature spell's haste: its attack choice would send the creature this turn and
/// the plain payment taps Arena anyway (the exert then costs only the next untap), or the haste wins. The {R} comes from
/// another source and Arena's {R}{R} floats, marked, for the spell
#[allow(clippy::too_many_arguments)]
fn exert_for_haste(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str, convoke: bool, life: i32) -> Res {
    let d = g.db.get(c);
    if !d.creature || d.has_kw("haste") || g.active != Some(p) || g.step != Step::Main1 {
        return Ok(());
    }
    let arena_of = |w: &Unit| match (w.src, w.act) {
        (Source::Land(l), Some(a)) if a.spec.gives == ActGives::Untap && a.amt == 2 => Some(l),
        _ => None,
    };
    let u = units(g, p, convoke, false, Some(c));
    let Some((i, arena)) = u.iter().enumerate().find_map(|(i, w)| Some((i, arena_of(w)?))) else { return Ok(()) };
    let planned = {
        let _life = reserve_life(life);
        plan_pay(g, &u, generic, pips)
    };
    let Some((used, col)) = planned else { return Ok(()) };
    // (a plan that needs the two mana exerts it itself)
    if col[i].contains(OWN_FILTER) {
        return Ok(());
    }
    let (sent, lethal) = hasty_attack(g, p, c)?;
    let wins = lethal || crate::impls::combos::combo_needs_haste(g, p, c, generic, pips);
    if !wins && !(sent && used[i] > 0) {
        return Ok(());
    }
    // tried on a copy first: the {R} from the rest, and the spell still paid
    let exert = |g: &mut Game| -> Res<bool> {
        let was = std::mem::replace(&mut g.perm_mut(arena).tapped, true);
        let paid = for_ability(g, arena, |g| pay(g, p, 0, "R", false))?;
        if !paid.ok() {
            g.perm_mut(arena).tapped = was;
            return Ok(false);
        }
        g.perm_mut(arena).data.set(DataKey::Frozen, Val::Int(1));
        let pool = &mut g.player_mut(p).mana;
        pool.add(Kind::R, 2);
        pool.mark_haste(2);
        Ok(true)
    };
    let mut trial = g.clone();
    let still = {
        let ok = exert(&mut trial)?;
        ok && {
            let _peek = peek(c);
            let _life = reserve_life(life);
            payable(&trial, &units(&trial, p, convoke, false, Some(c)), generic, pips)
        }
    };
    if still {
        exert(g)?;
        crate::glog!(g, "    {} exerts {} for haste", g.player(p).name, g.perm(arena).name);
    }
    Ok(())
}

/// would p's own attack choice send creature card c this turn if it had haste, and would that attack kill the defender
/// only with it
fn hasty_attack(g: &Game, p: PlayerId, c: CardId) -> Res<(bool, bool)> {
    let mut h = g.clone();
    let m = h.new_perm(p, Some(c), intern(""), 0, 0);
    let x = h.perm_mut(m);
    (x.sick, x.on_bf) = (false, true);
    h.player_mut(p).perms.push(m);
    h.bf_ver += 1;
    let d = crate::ai::choose_defender(&mut h, p);
    let all = crate::engine::combat::ai_attackers(&h, p).into_iter().map(|a| a.0).collect();
    let atk = crate::ai::filter_attackers(&mut h, p, all);
    let atk = crate::ai::attack_filter(&mut h, p, atk, d);
    let power: i32 = atk.iter().map(|&a| crate::engine::values::epow(&h, a)).sum();
    let sent = atk.contains(&m);
    let life = h.player(d).life;
    Ok((sent, sent && power >= life && power - crate::engine::values::epow(&h, m) < life))
}

/// `can_pay_spell` of the mana alone, whatever else the cost takes (`reserve::hold_for` asks that itself)
pub(crate) fn can_pay_spell_bare(g: &Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> bool {
    if crate::human::is_human(g, p) {
        return crate::human::mana::card_cost_problem(g, p, c, cost.generic(), cost.pips()).is_none();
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
    // (a lock that asks whether c can be paid for, Void Winnower's "is there an odd X", asks this again: its own
    // question is the mana alone)
    thread_local!(static ASKING: std::cell::Cell<Option<CardId>> = const { std::cell::Cell::new(None) });
    let outer = ASKING.get();
    if outer == Some(c) {
        return false;
    }
    ASKING.set(Some(c));
    let forbidden = crate::engine::cast::cast_forbidden(g, p, c, zone);
    ASKING.set(outer);
    forbidden
}

/// Pay a spell's cost, restoring both payment contexts even if payment is interrupted.
pub fn pay_spell(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> Res<Paid> {
    Ok(Paid(pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), convoke, 0)?))
}

pub fn pay_spell_with_life(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    generic: u32,
    pips: &str,
    convoke: bool,
    life: i32,
) -> Res<bool> {
    if forbidden_where_held(g, p, c) || !can_pay_life(g, p, life) {
        return Ok(false);
    }
    // the mana leaves what the spell's additional cost takes (the only creature is not the Scion spent for mana)
    if crate::engine::cast::extra_held_from_mana(g, c) && !crate::human::is_human(g, p) {
        let cost = Cost::new(generic, pips.to_string());
        let held = {
            let _life = reserve_life(life);
            crate::engine::reserve::leaving_extra(g, p, c, &cost, convoke)?
        };
        let Some(held) = held else { return Ok(false) };
        let paid = crate::engine::reserve::holding(g, p, held, |g| {
            Ok(Paid(pay_spell_mana(g, p, c, generic, pips, convoke, life)?))
        })?;
        return Ok(paid.ok());
    }
    pay_spell_mana(g, p, c, generic, pips, convoke, life)
}

/// `pay_spell` without the hold for the spell's additional cost
pub(crate) fn pay_spell_bare(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, convoke: bool) -> Res<Paid> {
    if forbidden_where_held(g, p, c) {
        return Ok(Paid(false));
    }
    Ok(Paid(pay_spell_mana(g, p, c, cost.generic(), cost.pips(), convoke, 0)?))
}

fn pay_spell_mana(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    generic: u32,
    pips: &str,
    convoke: bool,
    life: i32,
) -> Res<bool> {
    if !can_pay_life(g, p, life) {
        return Ok(false);
    }
    // (haste an earlier, abandoned cast of this card paid for is gone)
    g.haste_cast.take_if(|x| x.0 == c);
    if !crate::human::is_human(g, p) {
        exert_for_haste(g, p, c, generic, pips, convoke, life)?;
    }
    let prev = g.pay_for.replace(c);
    let spending = g.player_mut(p).pool.spending.replace(crate::human::mana::Spending::Card(c));
    let result = pay_mana(g, p, generic, pips, convoke, life);
    g.player_mut(p).pool.spending = spending;
    g.pay_for = prev;
    result
}

/// Can p pay for casting c by a cost card code names (a flash line, a blitz, an evoke or an adventure, a protector's
/// cast, another face)? The cost increases and reductions apply to it as to any cast (CR 601.2f)
pub fn can_pay_cast(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> bool {
    let cost = named_cost(g, p, c, generic, pips);
    let life = named_life(g, p, c, pips, &cost);
    can_pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), false, life)
}

/// pay it (`can_pay_cast`); false (nothing paid) if p can't
pub fn pay_cast(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Res<Paid> {
    let cost = named_cost(g, p, c, generic, pips);
    let life = named_life(g, p, c, pips, &cost);
    if !pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), false, life)? {
        return Ok(Paid(false));
    }
    if life > 0 {
        lose_life(g, p, life, Some(p), "life", None)?;
    }
    Ok(Paid(true))
}

/// the life the symbols a `named_cost` dropped from `named` cost (K'rrik)
fn named_life(g: &Game, p: PlayerId, c: CardId, named: &str, cost: &Cost) -> i32 {
    if crate::human::is_human(g, p) { 0 } else { phyrexian_life_with(g, p, c, named, cost.pips()) }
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

/// the life p would lose paying `generic` + `pips` for card c (by the payment `pay_spell` would make), None if it can't
/// be paid: what a choice between ways to spend (converge) costs
pub(crate) fn spell_life(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Option<i32> {
    let _peek = peek(c);
    plan_priced(g, &units(g, p, false, false, Some(c)), generic, pips, false).map(|plan| plan.price.loss)
}

/// The life a price the pipeline quoted from c's own mana cost (`cost_of`, `cost_of_x`, `price_with`, `counter_cost`)
/// leaves unpaid in mana: the symbols it dropped for 2 life each (Phyrexian, K'rrik, Defiler). A person's quote keeps
/// every symbol, and they choose the life in their own menu.
pub fn price_life(g: &Game, p: PlayerId, c: CardId, pips: &str) -> i32 {
    if crate::human::is_human(g, p) { 0 } else { phyrexian_life(g, p, c, pips) }
}

/// Can p pay such a price, mana and life together?
pub fn can_pay_price(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str, convoke: bool) -> bool {
    can_pay_spell_with_life(g, p, c, generic, pips, convoke, price_life(g, p, c, pips))
}

/// Pay such a price: the mana, then the life. False, nothing paid, if either can't be paid. Every executor that pays a
/// quoted price goes through here (or reserves the life with `pay_spell_with_life` and charges it itself).
pub fn pay_price(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str, convoke: bool) -> Res<bool> {
    let life = price_life(g, p, c, pips);
    if !pay_spell_with_life(g, p, c, generic, pips, convoke, life)? {
        return Ok(false);
    }
    if life > 0 {
        // (what hears the life loss may pay mana of its own: this spell's record is kept)
        let spent = crate::engine::cast::take_mana_record(g, p);
        lose_life(g, p, life, Some(p), "life", None)?;
        crate::engine::cast::put_mana_record(g, spent);
    }
    Ok(true)
}
/// Mana usable for this spell, for X and other cast-affordability estimates.
pub fn total_mana_spell(g: &Game, p: PlayerId, c: CardId, convoke: bool) -> u32 {
    let _peek = peek(c);
    crate::engine::mana_search::most(g, p, &units(g, p, convoke, false, Some(c)))
}

/// the sources that may pay for spell `c` (None: an ability or another cost), as `pay_spell` would read them
pub(crate) fn units_for(g: &Game, p: PlayerId, c: Option<CardId>, convoke: bool) -> Vec<Unit> {
    let _peek = peek_for(c);
    units(g, p, convoke, false, c)
}

/// p pays the cost; false (nothing paid) if it can't
pub fn pay(g: &mut Game, p: PlayerId, generic: u32, pips: &str, convoke: bool) -> Res<Paid> {
    if paying(g).is_none() && pips.contains('B') && crate::impls::krrik::out(g, p) {
        return Ok(Paid(pay_ability(g, p, generic, pips, 0, convoke)?));
    }
    Ok(Paid(pay_mana(g, p, generic, pips, convoke, 0)?))
}

/// Pay an ability's mana and K'rrik substitutions; other life is reserved, and paid by the caller.
pub fn pay_ability(g: &mut Game, p: PlayerId, generic: u32, pips: &str, besides: i32, convoke: bool) -> Res<bool> {
    let ways = ability_payments(g, p, generic, pips, besides, convoke);
    if ways.is_empty() {
        return Ok(false);
    }
    let k = if crate::human::is_human(g, p) {
        let phy: String = pips.chars().filter(|&c| c == 'B').collect();
        let Some(k) = crate::human::mana::ask_way(g, p, "K'rrik: ability cost", &phy, pips, &ways)? else {
            return Ok(false);
        };
        k
    } else {
        0
    };
    let (life, left) = &ways[k];
    if !pay_mana(g, p, generic, left, convoke, life.saturating_add(besides))? {
        return Ok(false);
    }
    if *life > 0 {
        lose_life(g, p, *life, Some(p), "life", Some(false))?;
    }
    Ok(true)
}

fn pay_mana(g: &mut Game, p: PlayerId, generic: u32, pips: &str, convoke: bool, reserved: i32) -> Res<bool> {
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
        if ok {
            end_ability_payment(g, p);
        }
        return Ok(ok);
    }
    if !g.spent_keep {
        crate::engine::cast::clear_mana_record(g);
    }
    crate::engine::reserve::float_first(g, p, generic, pips, convoke)?;
    // the X an {X}{X} permanent is priced at, read before the sources are tapped (`Game::priced_x`)
    if let Some(c) = g.pay_for.filter(|&c| g.db.get(c).xcount > 0)
        && let Some(Some(x)) = cardcode::auto_x(g, p, c)
        && generic >= cost_of(g, p, c).generic()
    {
        g.priced_x = Some((c, x.max(0)));
    }
    let u = mana_units(g, p, convoke);
    let planned = {
        let _life = reserve_life(reserved);
        // while more of a plan is still to be paid, the sources are picked so that it can be (`engine::reserve`)
        match crate::engine::reserve::choose(g, p, &u, generic, pips, convoke) {
            Some(x) => Some((x.used, x.col, x.keep)),
            None => plan_pay(g, &u, generic, pips).map(|(used, col)| (used, col, vec![])),
        }
    };
    let Some((used, col, keep)) = planned else { return Ok(false) };
    let u = as_planned(&u, &col).into_owned();
    // (what each tap leaves floating is chosen for the whole payment, before any of it is spent)
    let floats = float_plan(g, Some(p), &u, &used, &col);
    for i in spend_order(g, &u, &used, &col) {
        let w = &u[i];
        if used[i] > 0 {
            spend_unit(g, p, *w, used[i], &col[i])?;
            let on_demand = matches!(w.src, Source::Perm(m) if crate::impls::t6_mana::mana_on_demand(g, m));
            if used[i] < w.amt && floats_leftover(w.src) && !on_demand {
                let lent = uses_lent(g, &u[i], used[i], &col[i]);
                match keep.get(i).copied().filter(|k| !k.is_empty()) {
                    Some(k) => {
                        let way = keeping_way(g, p, &u, &used, &col, i, k);
                        float_add(g, p, &u, i, lent, &col[i], &way);
                    }
                    None => float_add(g, p, &u, i, lent, &col[i], &floats[i]),
                }
                // (Arena of Glory's second {R}, floating, keeps the haste)
                if w.act.is_some_and(|a| a.spec.gives == ActGives::Untap) {
                    g.player_mut(p).mana.mark_haste(w.amt - used[i]);
                }
            }
        }
    }
    if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) {
        land_aura_taps(g, p, &u, &used, &floats)?;
    }
    g.mana_spent = g.mana_spent.saturating_sub(activation_mana(&u, &col));
    end_ability_payment(g, p);
    Ok(true)
}

/// Once the activation cost is paid, later taxes and resolving effects are separate payments.
fn end_ability_payment(g: &mut Game, p: PlayerId) {
    if g.paying_ability.is_some_and(|x| x.0 == p) {
        g.paying_ability = None;
    }
    if matches!(g.player(p).pool.spending, Some(crate::human::mana::Spending::Perm(_))) {
        g.player_mut(p).pool.spending = None;
    }
}

/// The order a payment's units are spent in: as planned, but with life paid as a cost as well as damage, the taps that
/// deal damage go last (CR 119.4 needs the life to pay it, which damage under a floor would have taken)
pub(crate) fn spend_order(g: &Game, u: &[Unit], used: &[u32], col: &[String]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..u.len()).collect();
    if u.iter().any(|w| can_hurt(g, w.src)) {
        let damage = |i: usize| {
            if used[i] == 0 {
                return None;
            }
            let (life, damage) = life_cost(g, &u[i], used[i], &col[i]);
            (life > 0).then_some(damage)
        };
        if order.iter().any(|&i| damage(i) == Some(false)) {
            order.sort_by_key(|&i| damage(i) == Some(true)); // stable
        }
    }
    order
}

/// A payment that used a land or an Aura on it taps the land for all of it: the land is tapped if only the Aura's mana
/// was used, and what was not used (the land's, or another Aura's) floats.
pub(crate) fn land_aura_taps(g: &mut Game, p: PlayerId, u: &[Unit], used: &[u32], floats: &[Floats]) -> Res {
    let auras: Vec<(usize, PermId)> = (0..u.len())
        .filter(|&i| matches!(u[i].src, Source::LandAura(_)))
        .filter_map(|i| Some((i, land_of(g, u[i].src)?)))
        .collect();
    let mut lands: Vec<PermId> = auras.iter().map(|a| a.1).collect();
    lands.sort_unstable_by_key(|l| l.0);
    lands.dedup();
    let none = vec![String::new(); u.len()];
    for l in lands {
        let own = |i: &usize| matches!(u[*i].src, Source::Land(x) | Source::RestrLand(x) if x == l);
        let land_used = (0..u.len()).filter(own).any(|i| used[i] > 0);
        let aura_used = auras.iter().any(|&(i, x)| x == l && used[i] > 0);
        if !land_used && !aura_used {
            continue;
        }
        if !land_used && let Some(i) = (0..u.len()).find(own) {
            let colored = g.mana_colored;
            spend_unit(g, p, u[i], 0, "")?;
            g.mana_colored = colored; // none of the land's mana was spent
            float_leftover(g, p, u, used, &none, i, &floats[i]);
        }
        for &(i, x) in &auras {
            if x == l && used[i] == 0 {
                float_leftover(g, p, u, used, &none, i, &floats[i]);
            }
        }
    }
    Ok(())
}

/// The mana a land or permanent made beyond what the payment used stays in the pool, as in the rules: Gaea's Cradle
/// tapped for four paid one {G} of Sisay's {W}{U}{B}{R}{G} and the other three were lost, so a line that was
/// affordable stopped after its first step. It empties as the step ends (rule 500.4). One colour floats as that
/// colour, none as {C}, several as any; mana of a restricted source keeps its restriction (Mishra's Workshop's
/// {C}{C} after a one-mana artifact still pays only for artifact spells). A source of several mana floats what it could
/// really make: a Lotus tapped for {U}{U}{U} floats blue, a Karoo that paid its {B} floats the {G} (`leftover_groups`).
/// the sources whose unspent mana floats
fn floats_leftover(src: Source) -> bool {
    matches!(
        src,
        Source::Land(_)
            | Source::RestrLand(_)
            | Source::Perm(_)
            | Source::Priest(..)
            | Source::LandAura(_)
            | Source::Treasure // Goldspan Dragon's two mana
    )
}

/// The way the tap of unit i floats its leftover that keeps most of `keep`: the colours a later cost of the same plan
/// needs from this source
fn keeping_way(g: &Game, p: PlayerId, u: &[Unit], used: &[u32], col: &[String], i: usize, keep: Colors) -> Floats {
    let lent = uses_lent(g, &u[i], used[i], &col[i]);
    let pool = &g.player(p).mana;
    let held: [u32; 5] = std::array::from_fn(|k| pool.get(Kind::of_letter(WUBRG[k])));
    let kept = |way: &Floats| way.iter().filter(|x| x.0.cols().intersects(keep)).map(|x| x.1).sum::<u32>();
    let ways = float_ways(g, Some(p), u, used, col, i, lent, used[i], &col[i], held);
    ways.into_iter().min_by_key(|w| std::cmp::Reverse(kept(w))).unwrap_or_default()
}

/// What `mana::pay` would float from the tap of unit i, as pool entries (`engine::reserve`'s count of what a plan
/// leaves). `keep`: see `keeping_way`
pub(crate) fn leftover_floats(
    g: &Game,
    p: PlayerId,
    u: &[Unit],
    used: &[u32],
    col: &[String],
    i: usize,
    keep: Colors,
) -> Vec<(Key, u32)> {
    let w = &u[i];
    let on_demand = matches!(w.src, Source::Perm(m) if crate::impls::t6_mana::mana_on_demand(g, m));
    if used[i] == 0 || used[i] >= w.amt || !floats_leftover(w.src) || on_demand {
        return vec![];
    }
    let lent = uses_lent(g, w, used[i], &col[i]);
    let own_restr = own_restr(g, w, lent, &col[i]);
    keeping_way(g, p, u, used, col, i, keep)
        .into_iter()
        .map(|(kind, n, extra)| {
            let restr = if extra { Restr::None } else { own_restr };
            (Key { restr, kind, keep: Keep::Step }, n)
        })
        .collect()
}

fn float_leftover(g: &mut Game, p: PlayerId, u: &[Unit], used: &[u32], col: &[String], i: usize, left: &Floats) {
    let lent = uses_lent(g, &u[i], used[i], &col[i]);
    float_made(g, p, u, used, col, i, lent, used[i], &col[i], left);
}

/// What a tap floats: kinds and counts, those of a trigger's extra mana apart (`true`)
pub(crate) type Floats = Vec<(Kind, u32, bool)>;

/// the most ways one tap's leftover, and the leftovers of one payment together, are weighed by
const FLOAT_WAYS: usize = 16;
const FLOAT_MIXES: usize = 64;

/// The mana of the tap of unit i (with the lent ability: `lent`) past `n`, of which `pips` paid those colours, floats:
/// with `left` among it, where that can be (what the whole payment means to leave of this tap)
#[allow(clippy::too_many_arguments)]
pub(crate) fn float_made(
    g: &mut Game,
    p: PlayerId,
    u: &[Unit],
    used: &[u32],
    col: &[String],
    i: usize,
    lent: bool,
    n: u32,
    pips: &str,
    left: &Floats,
) {
    let pool = &g.player(p).mana;
    let held: [u32; 5] = std::array::from_fn(|k| pool.get(Kind::of_letter(WUBRG[k])));
    let mut ways = float_ways(g, Some(p), u, used, col, i, lent, n, pips, held);
    let of = |way: &Floats, kind: Kind| way.iter().filter(|x| x.0 == kind).map(|x| x.1).sum::<u32>();
    let at = ways.iter().position(|way| left.iter().all(|x| of(way, x.0) >= of(left, x.0)));
    if let Some(floats) = (!ways.is_empty()).then(|| ways.swap_remove(at.unwrap_or(0))) {
        float_add(g, p, u, i, lent, pips, &floats);
    }
}

/// the restriction the source's own mana carries from this tap
fn own_restr(g: &Game, w: &Unit, lent: bool, pips: &str) -> Restr {
    let pips = &*real_pips(pips);
    // (the lent ability's mana has none of the source's restrictions, and neither has the extra mana of a trigger)
    let own = own_used_as(g, w, lent, &base_pips(w, pips));
    match (w.shape, w.act) {
        (Shape::Filter, Some(act)) if own => act.spec.restr,
        _ if own => source_restr(g, w.src),
        _ => Restr::None,
    }
}

/// puts what the tap of unit i floats in the pool, with the restriction of its source
fn float_add(g: &mut Game, p: PlayerId, u: &[Unit], i: usize, lent: bool, pips: &str, floats: &Floats) {
    let own_restr = own_restr(g, &u[i], lent, pips);
    for &(kind, n, extra) in floats {
        let restr = if extra { Restr::None } else { own_restr };
        g.player_mut(p).mana.add_key(Key { restr, kind, keep: Keep::Step }, n);
    }
}

/// Every way the tap of unit i can float what it has left once `n` of its mana paid, the one that keeps the colours
/// scarcest elsewhere first. `held`: the mana of each colour floating already. `p` (here and in `float_plan`): none
/// where no source tells whose payment it is (Treasures alone): every colour is wanted then
#[allow(clippy::too_many_arguments)]
fn float_ways(
    g: &Game,
    p: Option<PlayerId>,
    u: &[Unit],
    used: &[u32],
    col: &[String],
    i: usize,
    lent: bool,
    n: u32,
    pips: &str,
    held: [u32; 5],
) -> Vec<Floats> {
    let w = &u[i];
    // how much of each colour the player still has from the other units: a Lotus's free choice keeps the scarcer colour
    let wanted = p.map_or(Colors::ALL, |p| wanted_colours(g, p));
    let elsewhere = |c: char| {
        let floating = WUBRG.iter().position(|&x| x == c).map_or(0, |k| held[k]);
        if wanted.has(c) { spare_elsewhere(u, used, col, i, c, floating) } else { u32::MAX }
    };
    // Mana of any colour in a colourless-identity deck has an empty colour set (the identity is empty), but it is not
    // {C}: a Lotus's two leftover mana float as `Kind::Any`, which pays no {C} pip. Real {C} (`makes_colourless`) floats as {C}.
    let any_colour = p.is_some_and(|p| g.player(p).ident.is_empty())
        && w.cols.is_empty()
        && !crate::impls::colourless::makes_colourless(g, w);
    // a pain source that paid no coloured pip was tapped for {C}: a colour would have cost life
    let colourless = colourless_tap(g, w, lent, pips);
    // (a land tapped for its Aura's mana alone may as well be tapped for a colour lent to it: Cabal Stronghold's {C}
    // or Urborg's {B}. Its own first, so that it stands among equals; the lent mana has none of its restrictions)
    let lent_too = used[i] == 0 && n == 0 && !lent && w.lent_n > 0;
    let mut out: Vec<Floats> = vec![];
    for groups in leftover_groups(w, lent, n, pips, elsewhere, colourless) {
        let mut ways: Vec<Floats> = vec![vec![]];
        for (cols, n, extra) in groups {
            let of = float_kinds(cols, n, w.base(), !extra && colourless, any_colour, &elsewhere);
            let with = |a: &Floats, b: &Vec<(Kind, u32)>| {
                a.iter().copied().chain(b.iter().map(|&(k, n)| (k, n, extra))).collect::<Floats>()
            };
            ways = ways.iter().flat_map(|a| of.iter().map(move |b| with(a, b))).take(FLOAT_WAYS).collect();
        }
        for way in ways {
            // (a filter land's mana made three times over floats in threes of a colour)
            let can_be = || {
                let floated = way.iter().flat_map(|x| std::iter::repeat_n(x.0, x.1 as usize));
                let all: String =
                    real_pips(pips).chars().chain(floated.filter_map(|k| k.letter().chars().next())).collect();
                fits(g, w, false, w.amt, counts(&all))
            };
            if out.len() < FLOAT_WAYS && !out.contains(&way) && (times_over(w).is_none() || can_be()) {
                out.push(way);
            }
        }
    }
    if lent_too {
        let ways = float_ways(g, p, u, used, col, i, true, n, pips, held);
        out.extend(ways.into_iter().map(|way| way.into_iter().map(|x| (x.0, x.1, true)).collect::<Floats>()));
    }
    out
}

/// the land a tap of `src` taps: the land itself, or the one its Aura is on
fn land_of(g: &Game, src: Source) -> Option<PermId> {
    match src {
        Source::Land(l) | Source::RestrLand(l) => Some(l),
        Source::LandAura(a) => g.perm(a).attached,
        _ => None,
    }
}

/// the units a payment leaves as they were, and those it floats the rest of: a land or an Aura on it is tapped with
/// the other (`land_aura_taps`)
fn left_untapped(g: &Game, u: &[Unit], used: &[u32], col: &[String]) -> (Vec<Unit>, Vec<usize>) {
    let mut lands: Vec<PermId> = vec![];
    if u.iter().any(|w| matches!(w.src, Source::LandAura(_))) {
        let paying = |i: &usize| used[*i] > 0;
        lands.extend((0..u.len()).filter(paying).filter_map(|i| land_of(g, u[i].src)));
        // (only a land that has an Aura's unit)
        lands.retain(|&l| u.iter().any(|w| matches!(w.src, Source::LandAura(_)) && land_of(g, w.src) == Some(l)));
    }
    let (mut v, mut tapped) = (Vec::with_capacity(u.len()), vec![]);
    for (i, w) in u.iter().enumerate() {
        let with_it = !lands.is_empty() && land_of(g, w.src).is_some_and(|l| lands.contains(&l));
        if used[i] == 0 && !col[i].contains(OWN_FILTER) && !with_it {
            v.push(*w);
        } else {
            tapped.push(i);
        }
    }
    (v, tapped)
}

/// What each tapped unit of a payment floats (nothing for one left untapped). Where sources leave a choice of colours,
/// the choices are taken together: the mix that leaves the most to pay (`worth`), the scarcest colours at a tie
pub(crate) fn float_plan(g: &Game, p: Option<PlayerId>, u: &[Unit], used: &[u32], col: &[String]) -> Vec<Floats> {
    let (untapped, tapped) = left_untapped(g, u, used, col);
    let mut held = [0u32; 5];
    let ways: Vec<Vec<Floats>> = tapped
        .iter()
        .map(|&i| {
            let lent = uses_lent(g, &u[i], used[i], &col[i]);
            let ways = float_ways(g, p, u, used, col, i, lent, used[i], &col[i], held);
            for &(kind, n, _) in ways.first().into_iter().flatten() {
                if let Some(k) = WUBRG.iter().position(|&c| Kind::of_letter(c) == kind) {
                    held[k] += n;
                }
            }
            ways
        })
        .collect();
    let mut pick = vec![0; ways.len()];
    if ways.iter().any(|w| w.len() > 1) {
        let sets = Sets::of(g, p);
        let life = p.map(|p| g.player(p).life);
        let exact = Pools::of(g, u, life).is_some();
        let mut mix = vec![0; ways.len()];
        let mut best = None;
        for _ in 0..FLOAT_MIXES {
            let mut v = untapped.clone();
            for (w, &k) in ways.iter().zip(&mix) {
                v.extend(w.get(k).into_iter().flatten().map(|&(kind, n, _)| float_unit(kind, n)));
            }
            let value = match exact.then(|| Pools::any(g, &v, life)).flatten() {
                Some(pools) => pools.count(&sets, |_| true),
                None => worth(g, &v, &sets, |_| true, life),
            };
            if best.is_none_or(|b| value > b) {
                (best, pick) = (Some(value), mix.clone());
            }
            // the next mix: an odometer over the ways
            let Some(at) = (0..ways.len()).find(|&j| mix[j] + 1 < ways[j].len()) else { break };
            mix[..at].fill(0);
            mix[at] += 1;
        }
    }
    let mut out: Vec<Floats> = vec![vec![]; u.len()];
    for ((i, w), k) in tapped.into_iter().zip(ways).zip(pick) {
        out[i] = w.into_iter().nth(k).unwrap_or_default();
    }
    out
}

fn float_unit(kind: Kind, n: u32) -> Unit {
    Unit::free(Source::float(kind), kind.cols(), n)
}

/// The colours floating mana is worth keeping in for p: those of p's commander, and the coloured pips of the cards p
/// holds (a stolen or off-colour card)
fn wanted_colours(g: &Game, p: PlayerId) -> Colors {
    let pl = g.player(p);
    pl.hand.iter().fold(pl.ident, |of, &c| of.union(Colors::from_letters(&g.db.get(c).pips)))
}

/// The ways `n` leftover mana that could each be of `cols` can float, the scarcest colours first: a source's own tap
/// gives one kind for each. `pain`: a pain
/// source tapped for {C}; `base`: the source's own mana; `elsewhere(c)`: the mana of colour c from the other units
fn float_kinds(
    cols: Colors,
    n: u32,
    base: u32,
    pain: bool,
    any_colour: bool,
    elsewhere: &impl Fn(char) -> u32,
) -> Vec<Vec<(Kind, u32)>> {
    // (a colour the player has no use for comes last: `elsewhere` calls it the most plentiful there is)
    let scarcest = |taken: &[u32; 5]| {
        let key = |k: usize| (elsewhere(WUBRG[k]) == u32::MAX, taken[k], elsewhere(WUBRG[k]));
        (0..5).filter(|&k| cols.has(WUBRG[k])).min_by_key(|&k| key(k)).unwrap()
    };
    if pain {
        vec![vec![(Kind::C, n)]]
    } else if cols.count() > 1 && base == 1 {
        // one mana of a dual land (only its Aura's mana was used): one colour of them
        let first = WUBRG[scarcest(&[0; 5])];
        let rest = WUBRG.iter().copied().filter(|&c| cols.has(c) && c != first);
        std::iter::once(first).chain(rest).map(|c| vec![(Kind::of_letter(c), n)]).collect()
    } else if cols.count() > 1 && cols != Colors::ALL {
        // "two mana in any combination of" some colours: split among them
        let mut taken = [0u32; 5];
        let mut out: Vec<(Kind, u32)> = vec![];
        for _ in 0..n.min(1000) {
            let k = scarcest(&taken);
            taken[k] += 1;
            let kind = Kind::of_letter(WUBRG[k]);
            match out.iter_mut().find(|x| x.0 == kind) {
                Some(x) => x.1 += 1,
                None => out.push((kind, 1)),
            }
        }
        let kinds: Vec<Kind> = WUBRG.iter().copied().filter(|&c| cols.has(c)).map(Kind::of_letter).collect();
        let others = splits(&vec![n; kinds.len()], n)
            .into_iter()
            .map(|t| kinds.iter().copied().zip(t).filter(|x| x.1 > 0).collect::<Vec<_>>());
        std::iter::once(out).chain(others).collect()
    } else if any_colour && cols.is_empty() {
        vec![vec![(Kind::Any, n)]]
    } else {
        vec![vec![(Kind::of_leftover(cols), n)]] // any combination of all five stays one
    }
}

/// the ways to take `n` from counts of at most `caps`, at most `FLOAT_WAYS` of them
fn splits(caps: &[u32], n: u32) -> Vec<Vec<u32>> {
    let mut out = vec![];
    let mut at = vec![0u32; caps.len()];
    loop {
        if at.iter().sum::<u32>() == n {
            out.push(at.clone());
        }
        let Some(k) = (0..caps.len()).find(|&k| at[k] < caps[k].min(n)) else { break };
        if out.len() >= FLOAT_WAYS {
            break;
        }
        at[..k].fill(0);
        at[k] += 1;
    }
    out
}

/// was w's tap one for {C}? A pain source's own ability, with no coloured pip of its own to pay (one a trigger's mana
/// paid did not cost the source any life)
fn colourless_tap(g: &Game, w: &Unit, lent: bool, pips: &str) -> bool {
    !lent && !base_pips(w, &real_pips(pips)).chars().any(|c| c != 'C') && pain_source(g, w.src)
}

/// What unit `w` has left once `n` of its mana paid the coloured `pips` and generic mana, as groups of mana each
/// of which can make `Colors` (a group of one colour is that colour; several colours, any of them): for a unit
/// of several mana only what it could make. The extra mana of triggers is apart (`true`), each in its own colour: a pip
/// is paid from an extra of its colour first, generic mana by what the source made first. `elsewhere(c)`: how much
/// mana of colour `c` the player has from other units, to choose among colours the payment left open.
fn leftover_groups(
    w: &Unit,
    lent: bool,
    n: u32,
    pips: &str,
    elsewhere: impl Fn(char) -> u32,
    colourless: bool,
) -> Vec<Vec<(Colors, u32, bool)>> {
    let pips = &*real_pips(pips);
    let (amt, cols, shape) = if !lent {
        (w.amt, w.cols, w.out_shape())
    } else if w.shape == Shape::Lent {
        (w.amt, w.cols, Shape::One)
    } else {
        (w.lent_n, w.lent, Shape::One)
    };
    if amt <= n {
        return vec![vec![]];
    }
    let x = w.extra;
    let base = amt.saturating_sub(x.total());
    // the pips the extra mana of a named colour pays, those left to what the source made
    let mut fixed = x.col;
    let own_pips: Vec<char> = base_pips(w, pips).chars().collect();
    for c in pips.chars() {
        if let Some(k) = WUBRG.iter().position(|&y| y == c)
            && x.col[k] > 0
        {
            fixed[k] = fixed[k].saturating_sub(1);
        }
    }
    let same = u32::from(x.same);
    // of the rest, what the source made pays what it can: for a unit of one colour a tap or whole sets, the mana of the
    // same type the trigger added pays what is past them. Each colour gets a place first
    let mut first: Vec<char> = vec![];
    let mut more: Vec<char> = vec![];
    for &c in &own_pips {
        if first.contains(&c) {
            more.push(c);
        } else {
            first.push(c);
        }
    }
    let sets = match shape {
        Shape::Each | Shape::OrC { each: true } => Some(base / cols.count().max(1)),
        _ => None,
    };
    let mut mine = String::new();
    let mut spare = sets.map_or(0, |k| base - k * cols.count());
    for &c in first.iter().chain(&more) {
        if mine.chars().count() as u32 >= base {
            break;
        }
        if let Some(k) = sets
            && mine.chars().filter(|&y| y == c).count() as u32 >= k
        {
            if spare == 0 {
                continue;
            }
            spare -= 1;
        }
        mine.push(c);
    }
    let by_same = own_pips.len() as u32 - mine.chars().count() as u32;
    let mut generic = n.saturating_sub(pips.chars().count() as u32);
    let from_base = generic.min(base.saturating_sub(mine.chars().count() as u32));
    generic -= from_base;
    let from_same = generic.min(same.saturating_sub(by_same));
    generic -= from_same;
    for k in fixed.iter_mut() {
        let used = u32::from(*k).min(generic);
        *k -= used as u8;
        generic -= used;
    }
    let one = |c: char| Colors::from_letters(&c.to_string());
    let plain = Unit::shaped(w.src, cols, base, shape);
    let mut ways = vec![];
    // generic mana the source's own paid may as well have been paid by the mana of the same type added to it
    for shift in 0..=from_base.min(same.saturating_sub(by_same + from_same)) {
        let same_left = same.saturating_sub(by_same + from_same + shift);
        for way in plain_leftover(&plain, mine.chars().count() as u32 + from_base - shift, &mine, &elsewhere) {
            let mut out: Vec<(Colors, u32, bool)> = way.into_iter().map(|(c, k)| (c, k, false)).collect();
            for (k, &c) in WUBRG.iter().enumerate() {
                if fixed[k] > 0 {
                    out.push((one(c), u32::from(fixed[k]), true));
                }
            }
            if same_left == 0 {
                ways.push(out);
                continue;
            }
            // "of a type the permanent produced": {C} from a colourless tap, else any one colour the tap made
            let made = own_pips.first().copied();
            if made == Some('C') || (made.is_none() && (cols.is_empty() || colourless)) {
                out.push((Colors::NONE, same_left, true));
                ways.push(out);
                continue;
            }
            let mut colours: Vec<char> = WUBRG.iter().copied().filter(|&c| cols.has(c)).collect();
            colours.sort_by_key(|&c| (made != Some(c), elsewhere(c)));
            // a colour the tap itself made: one it paid; any of its colours where a mana it paid is still of no settled
            // colour; else that of a mana it leaves, which settles it
            let open = base == 0
                || match shape {
                    Shape::Each | Shape::OrC { each: true } => true,
                    Shape::One | Shape::Lent => mine.is_empty() && out.iter().all(|x| x.2),
                    _ => from_base > shift,
                };
            if colours.is_empty() {
                out.push((Colors::NONE, same_left, true));
                ways.push(out);
                continue;
            }
            for c in colours {
                let mut with = out.clone();
                if !open && !mine.contains(c) {
                    let Some(at) = with.iter().position(|x| !x.2 && x.0.has(c)) else { continue };
                    if with[at].0 != one(c) {
                        match with[at].1 {
                            1 => with[at].0 = one(c),
                            _ => {
                                with[at].1 -= 1;
                                with.insert(at, (one(c), 1, false));
                            }
                        }
                    }
                }
                with.push((one(c), same_left, true));
                ways.push(with);
            }
        }
    }
    ways
}

/// `leftover_groups` of what a source made itself: `w.amt` mana of `w.cols` in `w.shape`
fn plain_leftover(w: &Unit, n: u32, pips: &str, elsewhere: &dyn Fn(char) -> u32) -> Vec<Vec<(Colors, u32)>> {
    let left = w.amt.saturating_sub(n);
    if left == 0 {
        return vec![vec![]];
    }
    let one = |c: char| Colors::from_letters(&c.to_string());
    match w.shape {
        Shape::Free | Shape::Convoke => vec![vec![(w.cols, left)]],
        // the granted {C}{C} (only {C} pips paid), else what its own ability has left
        Shape::OrC { each } => {
            if !pips.is_empty() && pips.chars().all(|c| c == 'C') {
                vec![vec![(Colors::NONE, left)]]
            } else if each {
                plain_leftover(&Unit { shape: Shape::Each, ..*w }, n, pips, elsewhere)
            } else {
                vec![vec![(w.cols, left)]]
            }
        }
        Shape::One | Shape::Lent => {
            // the colour it was tapped for: the colour of the pips it paid, else the scarcest the player has elsewhere
            let paid = pips.chars().next().filter(|&c| c != 'C');
            let c = paid.or_else(|| WUBRG.iter().copied().filter(|&c| w.cols.has(c)).min_by_key(|&c| elsewhere(c)));
            let others = WUBRG.iter().copied().filter(|&x| paid.is_none() && w.cols.has(x) && Some(x) != c);
            let first = vec![(c.map_or(Colors::NONE, one), left)];
            std::iter::once(first).chain(others.map(|c| vec![(one(c), left)])).collect()
        }
        Shape::Each | Shape::Filter => {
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
            let all = rem.clone();
            let takes = generic.min(all.iter().map(|r| r.1).sum());
            while generic > 0 {
                // (the colour the player has most of in all, so that what is left is not all of one)
                let most = |r: &&mut (char, u32)| (elsewhere(r.0).saturating_add(r.1), elsewhere(r.0));
                let Some(r) = rem.iter_mut().filter(|r| r.1 > 0).max_by_key(most) else { break };
                r.1 -= 1;
                generic -= 1;
            }
            let caps: Vec<u32> = all.iter().map(|r| r.1).collect();
            let first: Vec<u32> = all.iter().zip(&rem).map(|(a, b)| a.1 - b.1).collect();
            let others = splits(&caps, takes).into_iter().filter(|t| *t != first);
            std::iter::once(first.clone())
                .chain(others)
                .map(|t| {
                    let mut out: Vec<(Colors, u32)> =
                        all.iter().zip(t).filter(|(r, t)| r.1 > *t).map(|(r, t)| (one(r.0), r.1 - t)).collect();
                    if spare > 0 {
                        out.push((w.cols, spare));
                    }
                    out
                })
                .collect()
        }
    }
}

/// how much mana of colour c the units other than i still have or leave floating: a whole set's mana (a Karoo, a
/// Signet) leaves only the colours that paid no pip
/// how much of colour c the player has apart from unit i, to tell which of i's leftover colours to keep: the more, the
/// sooner one is spent. `floating`: the mana of c already in the pool (what the units before i left too: a second
/// Treasure's surplus takes another colour than the first's). Mana ready counts twice what a source that needs mana
/// first could make; a colour that pays what activates an untapped source, and that nothing else ready makes, is the one
/// to keep (0)
fn spare_elsewhere(u: &[Unit], used: &[u32], col: &[String], i: usize, c: char, floating: u32) -> u32 {
    let Some(k) = WUBRG.iter().position(|&x| x == c) else { return 0 };
    let untapped = |j: usize| used[j] == 0 && !col[j].contains(OWN_FILTER);
    let needs_mana = |j: usize| untapped(j) && u[j].shape == Shape::Filter;
    let ready = |but: Option<usize>| -> u32 {
        (0..u.len())
            .filter(|&j| j != i && Some(j) != but && u[j].colours().has(c) && !needs_mana(j))
            // (a unit before i that was tapped has floated what it had left: that is in `floating`)
            .filter(|&j| !(j < i && used[j] > 0))
            .filter(|&j| {
                !(used[j] > 0 && u[j].shape == Shape::Each && u[j].colours().count() > 1 && col[j].contains(c))
            })
            .fold(0, |n, j| n.saturating_add(u[j].amt - used[j].min(u[j].amt)))
    };
    let asks = |a: &Act| a.pips[k] > 0 || a.hybrid.has(c);
    if floating == 0
        && (0..u.len()).any(|j| j != i && untapped(j) && u[j].act.is_some_and(|a| asks(&a)) && ready(Some(j)) == 0)
    {
        return 0;
    }
    let later = (0..u.len()).any(|j| j != i && needs_mana(j) && u[j].act.is_some_and(|a| a.cols.has(c)));
    ready(None).saturating_add(floating).saturating_mul(2).saturating_add(1 + u32::from(later))
}

/// The units left once a payment `plan_pay` planned is made (for a look ahead; `pay` floats the same mana): a unit it
/// did not touch stays as it is, one it used keeps what it could still make (`leftover_groups`).
fn units_left(g: &Game, u: &[Unit], used: &[u32], col: &[String]) -> Vec<Unit> {
    let (mut v, _) = left_untapped(g, u, used, col);
    let p = u.iter().find_map(|w| payer(g, w.src));
    v.extend(float_plan(g, p, u, used, col).into_iter().flatten().map(|(kind, n, _)| float_unit(kind, n)));
    v
}

/// the restriction on the mana a land or permanent makes by its own ability (none for a land under Blood Moon: a
/// plain Mountain)
pub(crate) fn source_restr(g: &Game, src: Source) -> Restr {
    match src {
        Source::Land(l) if !moon_land(g, l) => g.db.get(g.perm(l).card()).mana_restr,
        Source::RestrLand(l) => {
            crate::impls::colourless::restricted_cc(&g.db.get(g.perm(l).card()).name).map_or(Restr::None, |(r, _)| r)
        }
        Source::Perm(m) | Source::Priest(m, _) => mana_card(g, m).map_or(Restr::None, |c| g.db.get(c).mana_restr),
        _ => Restr::None,
    }
}

/// The rest of the cost of the activated ability unit w was tapped for (`activated`), and what using it does: the
/// source m is sacrificed (Chromatic Star), exerted (Arena of Glory), a card is discarded (Bog Witch), an Elf is untapped
/// and taps again (Wirewood Lodge), or this was its use for the turn
fn activation_paid(g: &mut Game, p: PlayerId, w: &Unit, m: PermId, used: bool) -> Res {
    let (Shape::Filter, Some(act), true) = (w.shape, w.act, used) else { return Ok(()) };
    if act.spec.once || !act.spec.tap {
        let used = turn_key(g) * 8 + i64::from((uses_this_turn(g, m) + 1).min(7));
        g.perm_mut(m).data.set(DataKey::ManaUsed, Val::Int(used));
        if act.spec.dies_at > 0 && uses_this_turn(g, m) >= u32::from(act.spec.dies_at) {
            g.perm_mut(m).data.set(DataKey::EotSac, Val::Bool(true));
        }
    }
    if let Some((x, _)) = act.untaps
        && g.perm(x).on_bf
    {
        tapped_again(g, p, x, act.cols, act.amt)?;
    }
    match act.spec.gives {
        ActGives::Nothing => {}
        ActGives::Exhaust => g.perm_mut(m).data.set(DataKey::Exhausted, Val::Bool(true)),
        ActGives::Itself => crate::engine::zones::die(g, m, intern("sac"))?,
        ActGives::Untap => {
            g.perm_mut(m).data.set(DataKey::Frozen, Val::Int(1)); // exerted: it skips its next untap
            // (a person's mana goes to their pool and keeps the haste there; the AI's pays this spell)
            if crate::human::is_human(g, p) {
                g.player_mut(p).pool.haste += act.amt;
            } else if let Some(c) = g.pay_for.filter(|&c| g.db.get(c).creature) {
                g.haste_cast = Some((c, g.turn_stamp()));
            }
        }
        ActGives::Card => {
            if let Some(c) = crate::impls::gix_outlets::spare_discard(g, p, g.pay_for) {
                crate::engine::zones::discard_cards(g, p, &[c])?;
            }
        }
    }
    Ok(())
}

/// permanent x was untapped and tapped for its mana again: what happens when it becomes tapped, and its pain
pub(crate) fn tapped_again(g: &mut Game, p: PlayerId, x: PermId, cols: Colors, amt: u32) -> Res {
    g.perm_mut(x).tapped = true;
    crate::impls::t0_captain::became_tapped(g, x);
    crate::impls::t3_marwyn::on_tapped(g, x)?;
    let col: String = "WUBRG".chars().filter(|&c| cols.has(c)).take(1).collect();
    let (cost, damage) = life_cost(g, &Unit::free(Source::Perm(x), cols, amt), amt, &col);
    if cost > 0 {
        lose_life(g, p, cost, Some(p), "other", Some(damage))?;
    }
    Ok(())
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

/// Use unit w for n mana; col: the coloured pips it paid for (painlands hurt only then). Taps or sacrifices the
/// source and runs its side effects: Treasures, floating mana, on-tap triggers, pain. Python's `spend_unit`.
pub fn spend_unit(g: &mut Game, p: PlayerId, w: Unit, n: u32, col: &str) -> Res {
    if w.shape == Shape::Convoke {
        // no mana is spent and no mana ability used; the creature becomes tapped
        if let Source::Perm(m) = w.src {
            g.perm_mut(m).tapped = true;
            crate::impls::t0_captain::became_tapped(g, m);
            crate::impls::t3_marwyn::on_tapped(g, m)?;
        }
        return Ok(());
    }
    g.mana_spent += n; // the record of mana spent on the spell being paid for
    // which ability it was tapped for, and what that costs (read before anything changes)
    let own = own_used(g, &w, n, col);
    let (cost, damage) = life_cost(g, &w, n, col);
    let lent = uses_lent(g, &w, n, col);
    // (a `Shape::Lent` unit is the lent ability itself: `amt` is its mana)
    let produced = if lent && w.shape != Shape::Lent { w.lent_n } else { w.amt }.saturating_sub(w.extra.total());
    let activation = (col.chars().filter(|&c| activation_pip(c)).count() as u32).min(n);
    let col = &*real_pips(col);
    let trigger_cost = brass_cost(g, w.src); // (City of Brass's own hook deals it)
    // Emrakul's granted {C}{C} is colourless mana even from a land whose own ability makes coloured mana (Void Mirror)
    let grant_paid = !own && !lent && matches!(w.src, Source::Land(l) if exigent_grant(g, l));
    // (a unit with no colours that stands for "any colour" in a colourless-identity deck is coloured mana: E3a; a lent
    // ability makes colours even where the source's own makes none)
    // (a pain source that paid no coloured pip made {C}, which costs nothing)
    let colourless = (w.shape == Shape::Lent && w.cols.is_empty())
        || !lent
            && ((w.cols.is_empty() && crate::impls::colourless::makes_colourless(g, &w))
                || (!col.is_empty() && col.chars().all(|c| c == 'C') && pain_source(g, w.src)));
    let by_extra = col.chars().count() != base_pips(&w, col).chars().count(); // a pip paid by a trigger's mana
    g.mana_colored |= by_extra || (!colourless && !grant_paid && (col.is_empty() || col.chars().any(|c| c != 'C')));
    crate::t6stats::flow_spent(g, p, n); // --- ai-flow
    crate::holdstats::spent(g, p, n);
    if w.src == Source::Treasure {
        g.treasure_paid += 1;
    }
    // what tapping or sacrificing the source sets off can pay costs and cast spells of its own (Trail of Crumbs off a
    // sacrificed Food): this spell's record of what was spent stays as it is
    let record = (g.mana_spent, g.mana_colored, g.pool_colored, g.treasure_paid, g.spent_keep, g.pay_for);
    let how = UnitUse { own, lent, produced, activation, cost, damage, trigger_cost };
    let used = use_source(g, p, w, n, col, how);
    (g.mana_spent, g.mana_colored, g.pool_colored, g.treasure_paid, g.spent_keep, g.pay_for) = record;
    used
}

/// what `spend_unit` reads of a use before anything changes
struct UnitUse {
    own: bool,
    lent: bool,
    produced: u32,
    activation: u32,
    cost: i32,
    damage: bool,
    trigger_cost: i32,
}

/// what using unit w does to its source (`spend_unit`)
fn use_source(g: &mut Game, p: PlayerId, w: Unit, n: u32, col: &str, how: UnitUse) -> Res {
    let UnitUse { own, lent, produced, activation, cost, damage, trigger_cost } = how;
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
        Source::Pool(k) => {
            let creature = g.pay_for.is_some_and(|c| g.db.get(c).creature);
            // Mana spent on a filter's ability is not spent to cast the spell (CR 106.6).
            g.player_mut(p).mana.take_for(k, activation, false);
            if g.player_mut(p).mana.take_for(k, n - activation, creature) > 0
                && let Some(c) = g.pay_for.filter(|&c| g.db.get(c).creature)
            {
                g.haste_cast = Some((c, g.turn_stamp()));
            }
        }
        Source::SacLand(l) => {
            if g.player(p).lands.contains(&l) {
                crate::glog!(g, "    {} sacrifices {} for {{B}} (Rain of Filth)", g.player(p).name, g.perm(l).name);
                crate::impls::lands::sac_land(g, p, l)?;
            }
        }
        Source::Scion(_) | Source::HandCard(_) | Source::Quirion(..) | Source::Symbiote(..) => {
            cardcode::special_unit_paid(g, p, w)?
        }
        Source::LandAura(_) => {} // the land is tapped by its own unit (`land_aura_taps`)
        Source::Land(l) | Source::RestrLand(l) => {
            // a lent or granted ability ({T}: add ...) has none of the land's printed costs (Gemstone Mine's counter) or
            // rider (Cavern of Souls: only its own coloured mana makes the spell uncounterable); what triggers when it
            // becomes tapped still does (City of Brass, Forbidden Orchard)
            if own {
                mana_rider(g, w.src, w);
            }
            g.perm_mut(l).tapped = true;
            activation_paid(g, p, &w, l, !lent)?;
            if let Some(m) = animated_body(g, l) {
                g.perm_mut(m).tapped = true; // the creature an animated land became taps
                crate::impls::t0_captain::became_tapped(g, m);
                crate::impls::t3_marwyn::on_tapped(g, m)?;
            }
            g.tap_cols = Colors::from_letters(col);
            if !moon_land(g, l) && (own || TAP_TRIGGER_LANDS.contains(&&*g.db.get(g.perm(l).card()).name)) {
                cardcode::on_tap_land(g, p, l, n)?;
            }
            // a land that is a creature (Dryad Arbor, an earthbent or animated land) is a creature tapped for mana
            if !g.hooks.is_empty()
                && let Some(c) = animated_body(g, l).or_else(|| g.is_creature(l).then_some(l))
            {
                for (src, imp) in hooks::hooked(g, Event::ManaTapped) {
                    (imp.mana_tapped.unwrap())(g, src, p, c, produced)?;
                }
            }
        }
        Source::Perm(m) | Source::Priest(m, _) => {
            if own {
                mana_rider(g, w.src, w);
            }
            // (Foraging Wickermaw's ability has no {T} in its cost)
            let taps = !matches!(w.act, Some(a) if w.shape == Shape::Filter && !a.spec.tap && !lent);
            if taps {
                g.perm_mut(m).tapped = true;
                crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
                crate::impls::t3_marwyn::on_tapped(g, m)?; // --- Tier 3 (marwyn): Dionus, Legolas
            }
            g.tap_cols = Colors::from_letters(col);
            if own {
                cardcode::on_tap_perm(g, p, m, n)?;
            }
            if !g.hooks.is_empty() {
                for (src, imp) in hooks::hooked(g, Event::ManaTapped) {
                    (imp.mana_tapped.unwrap())(g, src, p, m, produced)?;
                }
            }
            if let Source::Priest(_, s) = w.src {
                crate::impls::mikaeus_cards::priest_sacrifice(g, p, m, s)?; // the sacrifice is part of the cost
            }
            activation_paid(g, p, &w, m, !lent)?;
        }
    }
    // Ancient Tomb's and a pain land's damage, a Talisman's, Mana Confluence's and Treasonous Ogre's life
    if cost > trigger_cost {
        lose_life(g, p, cost - trigger_cost, Some(p), "other", Some(damage))?;
    }
    Ok(())
}

/// the most mana p can make now: what the life total allows together
pub fn total_mana(g: &Game, p: PlayerId, convoke: bool) -> u32 {
    crate::engine::mana_search::most(g, p, &mana_units(g, p, convoke))
}

/// life a cast of c paid for Phyrexian symbols, given the pips it paid with mana (cost_of)
pub fn phyrexian_life(g: &Game, p: PlayerId, c: CardId, pips: &str) -> i32 {
    let d = g.db.get(c);
    if (g.player(p).emblems.contains(&"tamiyo") && g.player(p).hand.contains(&c))
        || (g.player(p).miracle.is_some() && crate::impls::partials::miracle_free(g, p, c))
        || crate::impls::t45_urdragon::free_dragon(g, p, c)
    {
        return 0;
    }
    phyrexian_life_with(g, p, c, &d.pips, pips)
}

/// Charge only actual substitutions, never a coloured reducer's removed symbol.
pub fn phyrexian_life_with(g: &Game, p: PlayerId, c: CardId, base: &str, paid: &str) -> i32 {
    let mut full = base.to_string();
    crate::impls::t45_urdragon::morophon_pips(g, p, c, &mut full);
    let phys = crate::impls::krrik::life_pips_for(g, p, c, &full);
    let missing: usize = "WUBRG"
        .chars()
        .map(|col| phys.matches(col).count().min(full.matches(col).count().saturating_sub(paid.matches(col).count())))
        .sum();
    // a hybrid symbol paid with its other colour is missing from one colour but not from the cost
    2 * missing.min(full.len().saturating_sub(paid.len())) as i32
}

/// A complete candidate for paying a spell. Life choices are independent by colour; identical symbols
/// are counted rather than expanded into exponentially many identical subsets.
#[derive(Clone, Debug)]
pub struct SymbolPayment {
    pub generic: u32,
    pub pips: String,
    pub life: i32,
}

pub fn symbol_choices(pips: &str, phy: &str) -> Vec<(i32, String)> {
    let mut ways = vec![(0, pips.to_string())];
    for col in "WUBRG".chars() {
        let n = pips.matches(col).count().min(phy.matches(col).count());
        let mut more = vec![];
        for (life, left) in &ways {
            let mut left = left.clone();
            for k in 1..=n {
                left = left.replacen(col, "", 1);
                more.push((life + 2 * k as i32, left.clone()));
            }
        }
        ways.extend(more);
    }
    ways.sort_by_key(|w| w.0);
    ways
}

/// Apply the minimum to the chosen mana cost; K'rrik's black symbols are paid later (601.2h).
/// `generic` may already include the minimum for the full quote: retaining it gives the same total.
pub fn symbol_generic(g: &Game, p: PlayerId, c: CardId, generic: u32, full: &str, left: &str) -> u32 {
    if full == left {
        return generic;
    } // the fixed quote already includes the minimum and payment methods such as delve
    let floor = if g.hooks.is_empty() { 0 } else { hooks::max_min_cost(g, p, c) };
    let black = if crate::impls::krrik::out(g, p) {
        full.matches('B').count().saturating_sub(left.matches('B').count())
    } else {
        0
    };
    generic.max(to_u32(floor as i64 - left.chars().count() as i64 - black as i64))
}

/// All choices, before testing mana availability. Every life cost is checked as one sum.
pub fn symbol_payments(
    g: &Game,
    p: PlayerId,
    c: CardId,
    generic: u32,
    full: &str,
    phy: &str,
    besides: i32,
) -> Vec<SymbolPayment> {
    symbol_choices(full, phy)
        .into_iter()
        .filter_map(|(life, pips)| {
            can_pay_life(g, p, life.saturating_add(besides)).then(|| SymbolPayment {
                generic: symbol_generic(g, p, c, generic, full, &pips),
                pips,
                life,
            })
        })
        .collect()
}

/// The AI pays 2 life for a Phyrexian symbol only while its life is above this total before that payment, so at 11 it
/// pays and ends at 9 (PROVISIONAL: it names the 10 the loop always used).
pub const PHYREXIAN_LIFE_FLOOR: i32 = 10;

/// CR 119.4 and 119.8: p can pay n life as a cost when its life total can change and is at least n; 0 life is always
/// payable.
/// the life already set aside for the rest of the cost being paid (`reserve_life`)
pub(crate) fn life_reserved() -> i32 {
    LIFE_RESERVED.with(std::cell::Cell::get)
}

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
/// paying, comes after it. Phyrexian/Defiler life choices change each candidate before the minimum;
/// K'rrik substitutes for its black symbols during payment. `cost_of` is this at x = 0 (for a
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
    let new = cost_of_pipeline(g, p, c, x, pips, None, false, false, None);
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
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), false, false, None)
}

/// what a spell cast for an alternative cost of `generic` and `pips` costs p (601.2f): that cost is the base, then every
/// increase and reduction applies (Jet Medallion takes {1} off madness {1}{B}) with the Trinisphere minimum and the
/// rest. The card may be in any zone (a madness card in exile). X is 0; the card's own mana cost is not looked at.
pub fn cost_of_alt(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Cost {
    // a card's own hybrid symbols keep their choice when the cost passed is its mana cost; any other cost names its colours
    let fixed = pips != &*g.db.get(c).pips;
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), true, fixed, None)
}

/// `cost_of_alt` for a mode that is one way of paying a hybrid cost, with exactly these colours: Vibrance evoked with
/// {R}{R}, whose 3 damage asks what was spent. A cost increase adds generic mana and changes none of them
pub fn cost_of_mode(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Cost {
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), true, true, None)
}

/// `cost_of_alt` for the AI paying now with the most life it can rather than the mana (Mental Misstep cast as a counter:
/// it keeps its blue mana).
pub fn cost_of_alt_by_life(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Cost {
    let fixed = pips != &*g.db.get(c).pips;
    cost_of_pipeline(g, p, c, 0, "", Some((generic as i64, pips)), true, fixed, Some(true))
}

/// An alternative cost's complete price, including its actual life substitutions.
pub fn alternative_payment(g: &Game, p: PlayerId, c: CardId, generic: u32, base: &str) -> SymbolPayment {
    let (generic, pips) = cost_of_alt(g, p, c, generic, base).parts();
    let life = if crate::human::is_human(g, p) { 0 } else { phyrexian_life_with(g, p, c, base, &pips) };
    SymbolPayment { generic, pips, life }
}

/// Pay a chosen alternative cost. `besides` is other life the caller reserves and pays separately.
pub fn pay_alternative(g: &mut Game, p: PlayerId, c: CardId, generic: u32, base: &str, besides: i32) -> Res<bool> {
    let mut w = alternative_payment(g, p, c, generic, base);
    if crate::human::is_human(g, p) {
        let ways = crate::human::legal::payment_ways(g, p, c, w.generic, &w.pips, besides);
        if ways.is_empty() {
            return Ok(false);
        }
        let phy = crate::human::legal::life_symbols(g, p, c, &w.pips);
        let name = g.db.get(c).name.to_string();
        let Some(k) = crate::human::mana::ask_way(g, p, &name, &phy, &w.pips, &ways)? else { return Ok(false) };
        w.generic = symbol_generic(g, p, c, w.generic, &w.pips, &ways[k].1);
        (w.life, w.pips) = ways[k].clone();
    }
    if !pay_spell_with_life(g, p, c, w.generic, &w.pips, false, w.life.saturating_add(besides))? {
        return Ok(false);
    }
    if w.life > 0 {
        lose_life(g, p, w.life, Some(p), "life", Some(false))?;
    }
    Ok(true)
}

/// what a spell cast without paying its mana cost still costs p (rule 118.9c, 601.2f): the {0} base with every increase and
/// reduction applied and the Trinisphere minimum (a cost increase such as Grand Arbiter Augustin IV's {1}, Aura of
/// Silence's {2} or Thalia's {1} is paid even for a free cast; Eminence, Urza's Incubator and the like still take theirs off).
/// The card may be in any zone (a card Cosmic Cube cast from the library). X is 0; no additional cost is counted. Only the
/// Cosmic Cube's code calls it (`impls::t45_urdragon::cube_attack`): every other free cast pays nothing, as before
pub fn cost_of_free(g: &Game, p: PlayerId, c: CardId) -> Cost {
    cost_of_pipeline(g, p, c, 0, "", None, true, false, None)
}

/// `cost_of` for a card without {X} with the AI's choice between mana and life made by the caller (the Doomsday pile's
/// Gitaxian Probe): `by_life` takes the payable way with the most life, else the one with the least.
pub fn cost_of_choosing(g: &Game, p: PlayerId, c: CardId, by_life: bool) -> Cost {
    cost_of_pipeline(g, p, c, 0, &g.db.get(c).pips, None, false, false, Some(by_life))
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
    by_life: Option<bool>,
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
    // 4. after the floor: Trinisphere's minimum, delve, Phyrexian life, K'rrik, Opposition Agent, hybrid (as before).
    // Trinisphere: the minimum applies to the total cost, every mana symbol counted, after every reduction and tax (601.2f)
    // Choices of life for printed Phyrexian symbols and Defiler change the mana total before the minimum.
    // K'rrik instead substitutes at payment, so its black symbols still count toward that minimum.
    let full = pips.clone();
    let floor = if g.hooks.is_empty() { 0 } else { hooks::max_min_cost(g, p, c) };
    let mut min = to_u32(floor as i64);
    gn = gn.max(floor as i64 - full.chars().count() as i64);
    let phy = crate::impls::krrik::life_pips_for(g, p, c, &full);
    if !crate::human::is_human(g, p) && !phy.is_empty() {
        let mut ways = symbol_payments(g, p, c, to_u32(gn), &full, &phy, 0);
        let defiler = crate::impls::blue_cards::defiler_discount(g, p, c);
        let probe = &*d.name == "Gitaxian Probe";
        // the {U} a Defiler removed: a {U} of the cost left out beyond its printed {U/P} symbols
        let by_defiler = |left: &str| {
            let gone = full.matches('U').count().saturating_sub(left.matches('U').count());
            gone.saturating_sub(d.phyrexian.matches('U').count())
        };
        ways.retain(|w| {
            let black = if crate::impls::krrik::out(g, p) {
                full.matches('B').count().saturating_sub(w.pips.matches('B').count())
            } else {
                0
            };
            (black == 0 || pl.life - w.life >= crate::impls::krrik::LIFE_FLOOR)
                && (by_defiler(&w.pips) == 0 || defiler)
                // the Probe has no floor (it is a card for 2 life); it never takes the last life
                && (w.life == 0 || (probe && pl.life > w.life) || pl.life - w.life + 2 > PHYREXIAN_LIFE_FLOOR)
        });
        ways.sort_by_key(|w| (std::cmp::Reverse(by_defiler(&w.pips)), w.life));
        let payable =
            |w: &&SymbolPayment| can_pay_spell_with_life(g, p, c, w.generic, &w.pips, d.tag(Tag::Convoke), w.life);
        // between ways that can both be paid: the mana, but for Gitaxian Probe only when three mana is up (else the AI
        // keeps its blue mana). A caller that has already chosen says which (`cost_of_choosing`, `cost_of_alt_by_life`)
        let by_life = by_life.unwrap_or_else(|| {
            probe
                && !ways.iter().any(|w| {
                    w.life == 0 && payable(&w) && total_mana_spell(g, p, c, false) >= w.generic.saturating_add(3)
                })
        });
        let found = if by_life { ways.iter().rev().find(payable) } else { ways.iter().find(payable) };
        if let Some(w) = found.or_else(|| if defiler { ways.first() } else { ways.last() }) {
            gn = w.generic as i64;
            pips = w.pips.clone();
        }
    }
    // the symbols paid with life that still count toward the minimum: only the {B} K'rrik lets life pay (he substitutes
    // at payment). A printed Phyrexian symbol paid with life is chosen before the total, so it is no mana of it
    // (601.2b, 601.2f: Mental Misstep under Trinisphere costs {3} and 2 life)
    let life = if crate::impls::krrik::out(g, p) {
        full.matches('B').count().saturating_sub(pips.matches('B').count()) as u32
    } else {
        0
    };

    if delve {
        // (delve pays the total, the minimum included: what is left of it is the total from here on)
        raw = gn + cardcode::self_cost(g, p, c) as i64;
        gn = raw.max(0);
        min = 0;
    }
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
    Some((v.iter().map(|x| x.1).sum(), v.iter().fold(Colors::NONE, |a, x| a.union(x.0.cols()))))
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
    let mut v: Vec<Unit> = units_left(g, u, &used, &col);
    // each kind floats as that colour (the same units `mana_units` makes of the pool)
    for (kind, k) in made {
        v.extend((0..k).map(|_| Unit::free(Source::float(kind), kind.cols(), 1)));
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
    if can_plan(g, &u, generic, pips) {
        return true;
    }
    for c in rituals_in_hand(g, p, skip) {
        if let Some(v) = units_after_ritual(g, p, c, &u) {
            u = v;
            if can_plan(g, &u, generic, pips) {
                return true;
            }
        }
    }
    false
}

/// the lands the automatic payment for card c would tap now
pub fn lands_a_cast_taps(g: &mut Game, p: PlayerId, c: CardId) -> Vec<PermId> {
    let (gn, pips) = cost_of(g, p, c).parts();
    let was = g.pay_for.replace(c);
    let u = mana_units(g, p, false);
    g.pay_for = was;
    plan_pay(g, &u, gn, &pips).map_or_else(Vec::new, |(used, _)| lands_used(&u, &used))
}

fn lands_used(u: &[Unit], used: &[u32]) -> Vec<PermId> {
    u.iter()
        .zip(used)
        .filter_map(|(w, &n)| match w.src {
            Source::Land(l) | Source::RestrLand(l) if n > 0 => Some(l),
            _ => None,
        })
        .collect()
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
    let mut v: Vec<Unit> = units_left(g, u, &used, &col);
    let d = g.db.get(c);
    let adds = match crate::impls::common::aura_spec(g, c) {
        // a land Aura's mana comes with its land's tap: there is some only if a host stays untapped
        Some(s) if s.land_mana.is_some() => {
            s.land_mana != Some(LandMana::AnyColour)
                && crate::impls::common::untapped_host(g, p, c, s, &lands_used(u, &used))
        }
        _ => !equip_mana(d),
    };
    if !d.creature
        && adds
        && let Some(spec) = d.activation
    {
        v.push(activation_card_unit(g, p, spec));
    } else if !d.creature
        && adds
        && let Some(rock) = d.tags.str(Tag::Rock)
    {
        let (a, col) = rock.split_once(':').unwrap_or((rock, "C"));
        let amt: u32 = a.parse().unwrap_or(1);
        let cols = tag_colors(col, g.player(p).ident);
        v.push(Unit::shaped(Source::float(Kind::Any), cols, amt, shape_of(&d.tags, col, cols, amt, amt, true)));
    }
    Some(v)
}

/// can units `u` pay `generic` + `pips`, with p's rituals in hand cast first if they must (as `can_pay_with_rituals`)?
pub fn units_pay_with_rituals(g: &Game, p: PlayerId, u: &[Unit], generic: u32, pips: &str, skip: &[CardId]) -> bool {
    if can_plan(g, u, generic, pips) {
        return true;
    }
    let mut u = u.to_vec();
    for c in rituals_in_hand(g, p, skip) {
        if let Some(v) = units_after_ritual(g, p, c, &u) {
            u = v;
            if can_plan(g, &u, generic, pips) {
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
            let now = can_plan(g, &u, cost.generic(), cost.pips());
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
        v.extend((0..n.min(60)).map(|_| Unit::free(Source::float(k), k.cols(), 1)));
        let (mut enabled, mut asked) = (0, 0);
        for (gn, pips, now) in &want {
            if *now {
                continue;
            }
            if can_plan(g, &v, *gn, pips) {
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
/// the AI's choice (`choose_one_colour`), or, in practice mode, the person's own, offered all five colours.
/// All N mana are then that colour.
pub fn pick_one_colour(g: &mut Game, p: PlayerId, n: u32) -> Res<Kind> {
    pick_one_colour_for(g, p, n, &format!("Add {n} mana of one colour: which colour?"))
}

/// `pick_one_colour` with its own question to a person (a colour chosen as a permanent enters)
pub fn pick_one_colour_for(g: &mut Game, p: PlayerId, n: u32, prompt: &str) -> Res<Kind> {
    if !crate::human::is_human(g, p) {
        return Ok(choose_one_colour(g, p, n));
    }
    let cols: Vec<char> = WUBRG.to_vec();
    let name = |c: char| match c {
        'W' => "white",
        'U' => "blue",
        'B' => "black",
        'R' => "red",
        _ => "green",
    };
    let labels: Vec<String> = cols.iter().map(|&c| name(c).to_string()).collect();
    let i = crate::human::choices::choose_one(g, p, "choose", prompt, &labels)?;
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
    let leyline = granted_cols_for(g, p, Colors::NONE, false); // Leyline of the Guildpact: any colour
    if amt == 1 {
        cols = cols.union(leyline);
    }
    let mut own = Unit::shaped(Source::float(Kind::Any), cols, amt, shape_of(t, letters, cols, amt, amt, true));
    // (a land whose ability costs mana: what that ability makes is no more than its cost allows)
    if let Some(spec) = g.db.get(c).activation {
        own = activation_card_unit(g, p, spec);
    }
    if amt == 1 { own } else { lend(own, leyline, 1, false) }
}

// --- ai-fix: B
/// About how much mana p will have on its next turn: every land and mana permanent untapped (Mana Vault and its kind
/// too), a dork no longer summoning sick, and one more land if it holds one. Colours are not counted.
/// is permanent m tapped and held that way through its controller's next untap step (exerted, frozen)?
fn stays_tapped(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.tapped && x.data.int(DataKey::Frozen) > 0
}

pub fn next_turn_mana(g: &Game, p: PlayerId) -> u32 {
    let pl = g.player(p);
    // (a source whose ability costs mana adds what that makes over its cost, and nothing when there is no other mana to
    // pay it with)
    let mut filters = 0u32;
    // the plain mana of such a source, and what activating it adds
    let mut activated_adds = |m: PermId, spec: &'static Spec| {
        let plain = u32::from(spec.plain != Plain::None);
        if let Some(act) = act_of(g, p, Some(m), spec, None, true) {
            let made = Unit { act: Some(kept(act)), ..Unit::free(Source::Perm(m), Colors::NONE, plain) };
            filters += activated(&made).amt.saturating_sub(act.cost()).saturating_sub(plain);
        }
        plain
    };
    let lands: u32 = pl
        .lands
        .iter()
        .filter(|&&l| g.perm(l).on_bf && !stays_tapped(g, l) && !g.perm(l).neutered)
        .map(|&l| {
            let d = g.db.get(g.perm(l).card());
            match d.activation {
                Some(spec) => activated_adds(l, spec),
                None => d.tags.int(Tag::Amt).unwrap_or(1).max(0) as u32,
            }
        })
        .sum();
    let perms: u32 = pl
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased && !g.perm(m).neutered && !stays_tapped(g, m))
        .filter(|&&m| {
            let x = g.perm(m);
            x.cd.is_none_or(|c| !mana_through_others(g, c))
                || x.cd.is_some_and(|c| {
                    crate::impls::common::aura_spec(g, c)
                        .and_then(|s| s.land_mana)
                        .is_some_and(|m| m != LandMana::AnyColour)
                        && x.attached.is_some_and(|l| pl.lands.contains(&l) && g.perm(l).on_bf)
                })
        })
        .filter_map(|&m| Some((m, g.perm(m).cd?)))
        .map(|(m, c)| {
            let t = &g.db.get(c).tags;
            if let Some(spec) = g.db.get(c).activation {
                activated_adds(m, spec)
            } else if let Some(r) = t.str(Tag::Rock) {
                r.split_once(':').map_or(r, |x| x.0).parse().unwrap_or(1)
            } else if t.has(Tag::Dork) || t.has(Tag::Chromemox) {
                1
            } else {
                0
            }
        })
        .sum();
    let drop = u32::from(pl.hand.iter().any(|&c| g.db.get(c).land));
    let others = lands + perms + drop;
    others + if others > 0 { filters } else { 0 }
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
        if x.phased || x.neutered || stays_tapped(g, m) || (!g.auras.is_empty() && cardcode::locked(g, m, "noact")) {
            continue;
        }
        let d = g.db.get(c);
        let t = &d.tags;
        // the untap step's own test (engine/turn.rs): a tapped Mana Vault or a frozen permanent stays tapped
        if x.tapped && (d.tag(Tag::Nountap) || (!g.auras.is_empty() && cardcode::locked(g, m, "frozen"))) {
            continue;
        }
        if let Some(spec) = d.activation {
            let sick = d.types.has(crate::cards::Types::CREATURE) && spec.tap && crate::engine::combat::tap_sick(g, m);
            if !(x.tapped || sick) || no_art_mana && d.types.has(crate::cards::Types::ARTIFACT) {
                continue;
            }
            let (cols, amt) = match spec.plain {
                Plain::Colorless => (Colors::NONE, 1),
                Plain::Tagged(c) => (Colors::from_letters(c), 1),
                Plain::None => (Colors::NONE, 0),
            };
            let act = act_of(g, p, Some(m), spec, None, false);
            if amt > 0 || act.is_some() {
                u.push(with_act(Source::Perm(m), cols, amt, Shape::Free, act));
            }
        } else if t.has(Tag::Chromemox) {
            if x.tapped && !x.colors.is_empty() {
                u.push(Unit::free(Source::Perm(m), x.colors, 1));
            }
        } else if let Some(rock) = t.str(Tag::Rock).filter(|_| !mana_through_others(g, c)) {
            let special = matches!(&*d.name, "Star Compass" | "Fellwar Stone" | "Mox Amber");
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
                u.push(Unit::shaped(Source::Perm(m), cols, amt, shape));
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
                u.push(Unit::shaped(Source::Perm(m), cols, amt, shape_of(t, dork, cols, 1, amt, false)));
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
        // (an ability that costs mana is `marvin_activation`'s)
        if d.activation.is_some_and(|s| s.plain == Plain::None) {
            continue;
        }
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

/// the mana ability with a cost Marvin has from another creature (Selvala's, Bog Witch's ...): the one making most
fn marvin_activation(g: &Game, p: PlayerId, marvin: PermId, pay_for: Option<CardId>, manual: bool) -> Option<Act> {
    let me = g.perm(marvin).name;
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&c| {
            let y = g.perm(c);
            c != marvin && y.name != me && y.on_bf && !y.phased && !y.neutered && g.is_creature(c)
        })
        .filter_map(|c| {
            let d = g.db.get(g.perm(c).cd?);
            let spec = d.activation.filter(|_| !crate::engine::values::stopped(g, &d.name))?;
            act_of(g, p, Some(marvin), spec, pay_for, manual)
        })
        .max_by_key(|a| a.amt)
}

/// the unit for creature m using the mana ability with a cost that card `cd` has (Agatha's Soul Cauldron lends it)
pub(crate) fn borrowed_activation(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Option<Unit> {
    let d = g.db.get(cd);
    let spec = d.activation.filter(|_| !crate::engine::values::stopped(g, &d.name))?;
    let act = act_of(g, p, Some(m), spec, None, crate::human::is_human(g, p))?;
    Some(with_act(Source::Perm(m), Colors::NONE, 0, Shape::Free, Some(act)))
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
