//! Tier 6, batch `copies`: the copy cards (clones, token-copy sorceries, spell copiers, Peter Parker's Camera,
//! Volatile Stormdrake).
//!
//! - **Enter as a copy** (Clone, Sakashima the Impostor, Clever Impersonator, Phantasmal Image, Flesh Duplicate, Copy
//!   Artifact, Mirrormade, Sculpting Steel, Mockingbird, Copy Enchantment): the `enter_copy` slot (engine/zones.rs
//!   `enter`). "You may": a person picks any permanent the Oracle text allows (`copy_targets`: tokens, commanders and
//!   their own legends included) or declines; the AI takes the one worth most to it (`enter_copy_value`, which judges the
//!   legend rule). The exceptions (`CopyExc`) are part of the copy, so a copy of the copy has them too (`copy_of_perm`).
//!   The clone's own card stays in `phys` (it goes to the graveyard, and returns from a blink, as the clone) and the
//!   copied card's enters effects are the ones that fire. **Mockingbird** is cast through an option that picks X and the
//!   target (`Ctx::target`, read back from `cast_target`). The abilities a copy is given (Sakashima's return, Estrid's
//!   Invocation's blink, Phantasmal Image's sacrifice) live here.
//! - **Token-copy sorceries** (Heat Shimmer, Molten Duplication, Electroduplicate, Flash Photography): `resolve` +
//!   `prio`; flashback is the `fb=` tag.
//! - **Twincast, Flare of Duplication**: cast from hand in response to a worthwhile instant or sorcery, as Dualcaster
//!   Mage is (`hand_cast`); Flare's alternative cost sacrifices a red nontoken creature.

use super::mine::{etb_value, is_legendary, spell_copy_value};
use crate::cards::Colors;
use crate::cards::{COPIED_ARTIFACT_TOKEN, COPIED_TOKEN, CardDb, Types};
use crate::engine::cast::{cast_card, copy_spell, on_cast};
use crate::engine::life::check_state;
use crate::engine::mana::{can_pay, can_pay_spell, cost_of_x, pay, pay_spell};
use crate::engine::stack::counter_window;
use crate::engine::values::{epow, is_artifact_perm, pval, pval_copied, uncopied_power, untargetable};
use crate::engine::zones::{die, max_by, token_copy_with};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{CopyExc, CopyOf, Ctx, DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

use super::partials::at_once;

// ------------------------------------------------------------------ what can be copied
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    /// any nonland permanent (Clever Impersonator)
    Any,
    /// any creature (Clone, Phantasmal Image, Heat Shimmer, Mockingbird)
    Creature,
    /// an artifact (Copy Artifact, Sculpting Steel)
    Artifact,
    /// an artifact or an enchantment (Mirrormade)
    ArtOrEnch,
    /// an enchantment (Copy Enchantment, Estrid's Invocation)
    Enchantment,
    /// an artifact or a creature (Phyrexian Metamorph)
    ArtOrCreature,
    /// any permanent (Sakashima's Protege, Flash Photography)
    Permanent,
    /// a creature you control (Electroduplicate)
    OwnCreature,
    /// an artifact or creature you control (Molten Duplication)
    OwnArtOrCreature,
}

/// the token-copy spells' kind of target
fn kind_of(name: &str) -> Kind {
    match name {
        "Flash Photography" => Kind::Permanent,
        "Electroduplicate" => Kind::OwnCreature,
        "Molten Duplication" => Kind::OwnArtOrCreature,
        _ => Kind::Creature,
    }
}

/// may a token-copy spell copy permanent x for p: any permanent the Oracle text allows (a token, a commander, a legend
/// p has already: the legend rule then lets p keep one), "you control" for Molten Duplication and Electroduplicate
fn copyable(g: &Game, p: PlayerId, x: PermId, kind: Kind) -> bool {
    let pm = g.perm(x);
    pm.on_bf
        && !pm.phased
        && of_kind(g, x, kind)
        && (!matches!(kind, Kind::OwnCreature | Kind::OwnArtOrCreature) || pm.owner == p)
}

/// the permanents p's token-copy spell may target (hexproof and the like keep an opponent's out)
pub(crate) fn token_targets(g: &Game, p: PlayerId, kind: Kind) -> Vec<PermId> {
    copy_targets(g, kind)
        .into_iter()
        .filter(|&x| copyable(g, p, x, kind) && (g.perm(x).owner == p || !untargetable(g, x)))
        .collect()
}

/// what entering as a copy of x does for p: `etb_value`, but a copy loses none of x's counters or Auras
fn copy_etb(g: &Game, p: PlayerId, x: PermId) -> f64 {
    let mut v = etb_value(g, p, x);
    v += 0.5 * g.perm(x).plus.max(0) as f64;
    if !g.auras.is_empty() && g.is_creature(x) {
        v += 2.0 * crate::impls::common::auras_on(g, x).len() as f64;
    }
    v
}

/// would a copy of x be a creature with no toughness (a printed 0/0 that lives by its counters)?
fn dies_as_copy(g: &Game, x: PermId) -> bool {
    let pm = g.perm(x);
    let Some(cd) = pm.cd else { return false }; // a token's size is what is copied
    if !g.is_creature(x) || pm.exc.pt.is_some() || pm.data.get(DataKey::Land).is_some() {
        return false;
    }
    // the copy has the card's toughness, not the one an effect that took its abilities set
    let base = if pm.neutered { g.db.get(cd).tgh } else { crate::engine::values::etgh(g, x) - pm.plus - pm.eot_pt.1 };
    base <= 0 && crate::impls::karn_engines::enters_with(g, cd, false) == 0
}

/// what a copy of x is worth to p: the worth of what is copied (no counters or pumps), plus what entering does
pub(crate) fn copy_value(g: &Game, p: PlayerId, x: PermId) -> f64 {
    if dies_as_copy(g, x) {
        return 0.5 * copy_etb(g, p, x).max(0.0) - 1.0;
    }
    let mut v = pval_copied(g, x) + 0.5 * copy_etb(g, p, x).max(0.0);
    v += crate::impls::karn_gilded_cards::reaper_king_bonus_perm(g, p, x); // a Scarecrow's copy makes Reaper King destroy
    let mana =
        g.perm(x).copy_cd().and_then(|c| g.db.get(c).tags.str(Tag::Rock).or_else(|| g.db.get(c).tags.str(Tag::Dork)));
    if let Some(r) = mana {
        v += 0.5 * r.split(':').next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0); // a rock or a dork: mana
    }
    if g.perm(x).copy_cd().is_some_and(|c| name_of(g, c) == "Cursed Mirror") {
        // a copy of the Mirror may enter as a hasty copy of the best creature
        v += creature_copies(g)
            .into_iter()
            .filter(|&y| y != x && !legend_dup(g, p, y, &Default::default()))
            .map(|y| pval_copied(g, y) + 0.5 * copy_etb(g, p, y).max(0.0))
            .fold(0.0, f64::max);
    }
    v
}

fn name_of(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

// ------------------------------------------------------------------ what may be copied
/// is x of the kind? (its current types: a token made as an artifact is one, an animated land is a creature)
fn of_kind(g: &Game, x: PermId, kind: Kind) -> bool {
    let mut ty = crate::engine::chars::card_types(g, x); // a copy may have types in addition
    if g.perm(x).data.get(DataKey::Land).is_some() {
        ty = Types::union(ty, Types::LAND); // the creature standing in for an animated land
    }
    let creature = g.is_creature(x);
    let art = is_artifact_perm(g, x);
    match kind {
        Kind::Any => !ty.has(Types::LAND),
        Kind::Creature | Kind::OwnCreature => creature,
        Kind::Artifact => art,
        Kind::ArtOrEnch => art || ty.has(Types::ENCHANTMENT),
        Kind::Enchantment => ty.has(Types::ENCHANTMENT),
        Kind::ArtOrCreature | Kind::OwnArtOrCreature => art || creature,
        Kind::Permanent => true,
    }
}

/// "a copy of any ... on the battlefield": every permanent of the kind, tokens, commanders and legends included, lands
/// too where the kind allows them (an artifact land). Phased-out permanents don't exist. Nothing is targeted, so
/// hexproof, shroud and protection don't matter.
pub(crate) fn copy_targets(g: &Game, kind: Kind) -> Vec<PermId> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        let lands = q.lands.iter().filter(|l| !q.perms.contains(l));
        for &x in q.perms.iter().chain(lands) {
            if g.perm(x).on_bf && !g.perm(x).phased && of_kind(g, x, kind) {
                out.push(x);
            }
        }
    }
    out
}

pub(crate) use crate::engine::values::mana_value;

/// is cd the blank card of a copy of a token with no card record?
pub(crate) fn is_blank(g: &Game, cd: CardId) -> bool {
    matches!(name_of(g, cd), COPIED_TOKEN | COPIED_ARTIFACT_TOKEN)
}

/// The copy of permanent t: its copiable values (CR 707.2) with the exceptions it was itself copied with (707.9b), and
/// the copier's `own` on top. What only lasts a while (`revert_to`) is not copiable. A token with no card record and a
/// face-down permanent (a 2/2 with no name or abilities) are built on a blank card.
pub(crate) fn copy_of_perm(g: &Game, t: PermId, own: CopyExc) -> Option<CopyOf> {
    // the creature standing in for an animated land is the land (the animation is not copiable)
    let t = match g.perm(t).data.get(DataKey::Land) {
        Some(&Val::Land(l)) => l,
        _ => t,
    };
    let x = &crate::engine::remade::unchanged(g, t); // no effect that changed it is copiable
    let facedown = x.cd.is_some() && x.data.truthy(DataKey::Facedown);
    let blank = facedown || x.cd.is_none_or(|c| is_blank(g, c));
    let mut o = if facedown { CopyExc::default() } else { x.exc };
    o.revert_to = None;
    let cd = if blank {
        let art = !facedown && is_artifact_perm(g, t);
        g.db.id(if art { COPIED_ARTIFACT_TOKEN } else { COPIED_TOKEN })?
    } else {
        x.cd?
    };
    if facedown {
        o.pt = Some((2, 2));
        o.colors = Some(Colors::NONE);
        o.nameless = true;
    } else if x.cd.is_none() {
        o.pt = o.pt.or(Some((x.pow, x.tgh)));
        o.colors = o.colors.or(Some(x.colors));
        o.fly |= x.fly;
    }
    // the back face of a transformed permanent is what is copied (CR 707.2)
    o.back = !facedown
        && (x.data.truthy(DataKey::Flipped)
            || x.data.truthy(DataKey::Reflection)
            || crate::impls::card_models3::is_zilortha(x, &g.db));
    let mut exc = o.layer(own);
    // "except it has vanishing 3 if that creature doesn't have vanishing"
    if o.vanishing == 0 && g.db.get(cd).kws.iter().any(|k| &**k == "vanishing") {
        exc.vanishing = 0;
    }
    // a copy of a copy card's permanent has one face only (`Perm::can_transform`)
    exc.one_face |= x.phys.is_some();
    Some(CopyOf { cd, exc, of: Some(t) })
}

/// m is a new copy of the back face `src` shows: the marks of that face, and the characteristics that differ from the
/// front's (the card data holds the front face only)
pub(crate) fn show_back_face(g: &mut Game, p: PlayerId, m: PermId, src: &crate::state::Perm) {
    let turns = g.player(p).turns as i64;
    let zilortha = crate::impls::card_models3::is_zilortha(src, &g.db);
    let face = g.perm(m).cd.map(|c| name_of(g, c).split(" // ").next().unwrap_or("").to_string()).unwrap_or_default();
    let mut shown: (Option<(i32, i32)>, Option<bool>, bool) = (None, None, false); // size, lifelink, animated
    let x = g.perm_mut(m);
    if src.data.truthy(DataKey::Reflection) {
        x.data.set(DataKey::Reflection, Val::Bool(true));
        x.data.set(DataKey::Flipped, Val::Int(turns));
    } else if zilortha {
        // Invasion of Ikoria's back face: a legendary 8/8 creature under its own name
        shown = (Some((8, 8)), None, true);
        if x.exc.name.is_none() {
            x.name = src.name; // "except its name is Sakashima the Impostor" wins over the face's name
        }
    } else {
        x.data.set(DataKey::Flipped, Val::Bool(true));
    }
    if src.data.truthy(DataKey::NotCreature) && face == "Edgar, Charmed Groom" {
        x.data.set(DataKey::NotCreature, Val::Bool(true)); // the Coffin
    }
    let (pt, colors) = match face.as_str() {
        "Kuja, Genome Sorcerer" => (Some((4, 6)), None),
        "Cecil, Dark Knight" => {
            shown.1 = Some(true);
            (Some((4, 4)), Some(Colors::from_letters("W")))
        }
        "Archangel Avacyn" => (Some((6, 5)), Some(Colors::from_letters("R"))),
        _ => (None, None),
    };
    if let Some(pt) = pt.filter(|_| x.exc.pt.is_none()) {
        shown.0 = Some(pt);
    }
    x.exc.colors = x.exc.colors.or(colors);
    crate::engine::remade::under(g, m, |b| {
        if let Some(pt) = shown.0 {
            (b.pow, b.tgh) = pt;
        }
        if let Some(lifelink) = shown.1 {
            (b.dt, b.lifelink) = (false, lifelink);
        }
        b.anim |= shown.2;
    });
    g.selfpt = true;
}

/// the power a copy of x would have
pub(crate) fn copied_power(g: &Game, x: PermId) -> i32 {
    epow(g, x) - uncopied_power(g, x)
}

/// would p's copy of x, with the exceptions `own`, be a second legendary permanent of one name under p? (The legend rule
/// takes one of them away at once: legal, but only the enters effect is gained.)
pub(crate) fn legend_dup(g: &Game, p: PlayerId, x: PermId, own: &CopyExc) -> bool {
    if own.not_legendary || !(own.legendary || is_legendary(g, x)) {
        return false;
    }
    let name: &str = match own.name.or(g.perm(x).exc.name) {
        Some(c) => name_of(g, c),
        None => g.perm(x).name,
    };
    g.player(p).perms.iter().chain(&g.player(p).lands).any(|&y| {
        let z = g.perm(y);
        z.on_bf && !z.phased && z.name == name && is_legendary(g, y)
    })
}

/// what p's copy of x, with the exceptions `own`, is worth: `copy_value`, or only what entering does when the legend
/// rule would take it (or the permanent it copies) away
pub(crate) fn enter_copy_value(g: &Game, p: PlayerId, x: PermId, own: &CopyExc) -> f64 {
    if legend_dup(g, p, x, own) {
        return 0.5 * copy_etb(g, p, x).max(0.0);
    }
    // Mox Diamond's replacement comes with the copy: with no land card to discard the copy card is lost
    if g.perm(x).copy_cd().is_some_and(|c| g.db.get(c).tag(Tag::Moxd))
        && !crate::engine::values::hand_proper(g, p).iter().any(|&c| g.db.get(c).land)
    {
        return -10.0;
    }
    // an Aura the engine can't attach unless it is cast would sit on nothing
    let cd = g.perm(x).cd;
    if cd.is_some_and(|c| {
        let d = g.db.get(c);
        d.has_subtype("aura")
            && crate::impls::common::aura_spec(g, c).is_none()
            && !d.tags.str(Tag::Rem).is_some_and(crate::engine::zones::rem_is_static)
    }) {
        return 0.0;
    }
    let mut v = copy_value(g, p, x);
    // a token with no card is rated as the expendable token it is; the copy of it is a creature that stays (just below
    // a card of the same size with no ability, so that a card with one comes first)
    if g.perm(x).cd.is_none() && g.is_creature(x) {
        v = v.max(0.9 + 0.5 * copied_power(g, x) as f64);
    }
    // Necropotence: card draw on demand (a second one adds nothing)
    let has = |n: &str| g.player(p).perms.iter().any(|&y| g.perm(y).ability_name(&g.db) == n);
    if g.perm(x).copy_name(&g.db) == "Necropotence" && !has("Necropotence") {
        v += 3.0;
    }
    v
}

/// "You may have this enter as a copy": a person picks one of `cands` or declines; the AI takes the one with the highest
/// `value` if that is more than `floor`, else declines
pub(crate) fn may_copy(
    g: &Game,
    p: PlayerId,
    name: &str,
    cands: &[PermId],
    value: &dyn Fn(PermId) -> f64,
    floor: f64,
) -> Option<PermId> {
    if crate::human::is_human(g, p) {
        let prompt = format!("{name}: have it enter as a copy of which permanent?");
        let cancel = Some("don't copy");
        return crate::human::cards::pick_perm(g, p, "target", &prompt, cands, cancel).ok().flatten();
    }
    max_by(cands, value).filter(|&t| value(t) > floor)
}

/// the best permanent among `cands` for p's copy with the exceptions `own`, with its value
fn best_of(g: &Game, p: PlayerId, cands: &[PermId], own: &CopyExc) -> Option<(PermId, f64)> {
    let b = max_by(cands, |x| enter_copy_value(g, p, x, own))?;
    Some((b, enter_copy_value(g, p, b, own)))
}

// ------------------------------------------------------------------ clones
const SAKASHIMA: &str = "Sakashima the Impostor";
/// a declined Sakashima is a 3/1 (`pval`): the AI copies only something better
const SAKASHIMA_BODY: f64 = 2.5;

/// what the clone card may copy
fn clone_kind(name: &str) -> Kind {
    match name {
        "Clever Impersonator" => Kind::Any,
        "Phyrexian Metamorph" => Kind::ArtOrCreature,
        "Copy Artifact" | "Sculpting Steel" => Kind::Artifact,
        "Mirrormade" => Kind::ArtOrEnch,
        "Copy Enchantment" => Kind::Enchantment,
        _ => Kind::Creature,
    }
}

/// the exceptions of a clone card's copy (c: that card)
fn clone_exc(g: &Game, c: CardId) -> CopyExc {
    match name_of(g, c) {
        "Mockingbird" => CopyExc { add_subtype: Some("bird"), fly: true, ..CopyExc::default() },
        "Copy Artifact" => CopyExc { add_types: Types::ENCHANTMENT, ..CopyExc::default() },
        "Phyrexian Metamorph" => CopyExc { add_types: Types::ARTIFACT, ..CopyExc::default() },
        // Illusion in addition, and the sacrifice when it becomes a target
        "Phantasmal Image" => CopyExc { add_subtype: Some("illusion"), shy: true, ..CopyExc::default() },
        // --- Tiers 4/5 (yuriko): "except it's a Ninja in addition to its other creature types"
        "Sakashima's Student" => CopyExc { add_subtype: Some("ninja"), ..CopyExc::default() },
        // --- card-models-2: "except it has vanishing 3 if that creature doesn't have vanishing"
        "Flesh Duplicate" => CopyExc { vanishing: 3, ..CopyExc::default() },
        MECH => CopyExc { vehicle: true, ..CopyExc::default() },
        // its name, legendary in addition, and the return ability
        SAKASHIMA => CopyExc { name: Some(c), legendary: true, returns: true, ..CopyExc::default() },
        _ => CopyExc::default(),
    }
}

/// Mockingbird's creature, chosen as it enters (after every response to the spell): a creature with mana value at most
/// the mana spent to cast it; put onto the battlefield without being cast, no mana was spent. A person picks or
/// declines. The AI takes the best one (the one `mockingbird_go` paid for), or a creature the caller of the cast named
/// with the cost already checked (`g.cast_target`) while it is still there.
fn mockingbird_entry(g: &Game, p: PlayerId, own: &CopyExc) -> Option<PermId> {
    let cands = copy_targets(g, Kind::Creature);
    let spent = if g.entry_was_cast { g.entering_spent } else { 0 };
    let within: Vec<PermId> = cands.iter().copied().filter(|&x| mana_value(g, x) <= spent).collect();
    if crate::human::is_human(g, p) {
        if within.is_empty() {
            return None;
        }
        let labels: Vec<String> =
            within.iter().map(|&m| format!("a copy of {}", crate::human::human::perm_name(g, m))).collect();
        let prompt = format!("Mockingbird enters as a copy of which creature (mana value {spent} or less)?");
        let cancel = Some("don't copy");
        let k = crate::human::choices::choose(g, p, "choose", &prompt, &labels, cancel, None).ok()??;
        return within.get(k).copied();
    }
    if let Some(t) = g.cast_target.filter(|t| g.entry_was_cast && cands.contains(t)) {
        return Some(t);
    }
    may_copy(g, p, MOCKINGBIRD, &within, &|x| enter_copy_value(g, p, x, own), f64::NEG_INFINITY)
}

/// You may have this enter as a copy of a permanent (the Oracle text's kind of target). With nothing copied it enters as
/// itself (a printed 0/0 dies).
pub(crate) fn clone_copy(g: &mut Game, p: PlayerId, c: CardId) -> Option<CopyOf> {
    let name = name_of(g, c).to_string();
    let own = clone_exc(g, c);
    let t = if name == MOCKINGBIRD {
        mockingbird_entry(g, p, &own)?
    } else {
        let kind = clone_kind(&name);
        // the AI: a creature clone is a 0/0 without a copy, so anything does; a noncreature one stays itself rather than
        // lose its card to the legend rule; Sakashima keeps its own body rather than copy a lesser one
        let floor = match kind {
            _ if name == SAKASHIMA => SAKASHIMA_BODY,
            Kind::Creature | Kind::Any | Kind::ArtOrCreature => f64::NEG_INFINITY, // (a Metamorph is a 0/0 too)
            _ => 0.0,
        };
        let mut cands = copy_targets(g, kind);
        if own.vehicle {
            cands.retain(|&x| g.perm(x).owner != p); // "a creature an opponent controls"
        }
        match g.line_copy.filter(|t| g.entry_was_cast && cands.contains(t) && !crate::human::is_human(g, p)) {
            Some(t) => t, // a combo line casts it and names what it copies
            None => may_copy(g, p, &name, &cands, &|x| enter_copy_value(g, p, x, &own), floor)?,
        }
    };
    let copy = copy_of_perm(g, t, own)?;
    crate::glog!(g, "    {} enters as a copy of {}", name, g.perm(t).name);
    Some(copy)
}

/// the AI casts a clone only when something worth copying is out
pub(crate) fn clone_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let kind = clone_kind(name_of(g, c));
    match best_of(g, p, &copy_targets(g, kind), &clone_exc(g, c)) {
        Some((_, v)) if v >= 3.0 => 50 + (3.0 * v).min(25.0) as i32,
        _ => 0,
    }
}

// ------------------------------------------------------------------ Imposter Mech
const MECH: &str = "Imposter Mech";

/// The AI casts the Mech when an opponent's creature is worth copying. It attacks or blocks only once crewed: without
/// 3 power to crew it, only what the copy does on entering counts.
fn mech_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let mut cands = copy_targets(g, Kind::Creature);
    cands.retain(|&x| g.perm(x).owner != p);
    let power: i32 = g.creature_field(p).filter(|&&m| g.is_creature(m)).map(|&m| epow(g, m).max(0)).sum();
    let Some((t, v)) = best_of(g, p, &cands, &clone_exc(g, c)) else { return 0 };
    let v = if power >= 3 { 0.8 * v } else { 0.5 * copy_etb(g, p, t) };
    if v >= 2.0 { 50 + (3.0 * v).min(25.0) as i32 } else { 0 }
}

/// crew 3 as the card itself: the printed 3/1
fn mech_crew(g: &mut Game, src: PermId, p: PlayerId) -> Res {
    crate::impls::discard_engine::crew_vehicle(g, src, p, 3, (3, 1)).map(|_| ())
}

/// crew 3 of a Mech that entered as a copy (it has the copied card's abilities, so no hook of its own): it becomes an
/// artifact creature of the copied size. Run with the other vehicles, before p's first combat.
pub fn crew_mechs(g: &mut Game, p: PlayerId) -> Res {
    let ms: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.perm(m).exc.vehicle).collect();
    for m in ms {
        let pt = (g.perm(m).pow, g.perm(m).tgh);
        crate::impls::discard_engine::crew_vehicle(g, m, p, 3, pt)?;
    }
    Ok(())
}

/// --- Tiers 4/5 (yuriko): what the best creature copy is worth to p (Sakashima's Student's ninjutsu choice; `leaving`:
/// the attacker that goes back to hand first). None: nothing whose copy would live and be worth anything
pub(crate) fn best_creature_copy(g: &Game, p: PlayerId, leaving: PermId) -> Option<f64> {
    let cands: Vec<PermId> = creature_copies(g).into_iter().filter(|&x| x != leaving).collect();
    let own = CopyExc { add_subtype: Some("ninja"), ..CopyExc::default() };
    best_of(g, p, &cands, &own).map(|b| b.1).filter(|&v| v > 0.0)
}

/// --- urdragon (Cursed Mirror): the creatures that may be copied, and the best of them with its copy value
pub(crate) fn creature_copies(g: &Game) -> Vec<PermId> {
    copy_targets(g, Kind::Creature)
}

pub(crate) fn best_creature_copy_perm(g: &Game, p: PlayerId) -> Option<(PermId, f64)> {
    best_of(g, p, &creature_copies(g), &CopyExc::default())
}

// ------------------------------------------------------------------ the abilities a copy is given
/// is m on the battlefield under p with its abilities, carrying the copy exception `has`?
fn given(g: &Game, p: PlayerId, m: PermId, has: fn(&CopyExc) -> bool) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.neutered && x.owner == p && has(&x.exc)
}

/// can p activate m's "{2}{U}{U}: Return it to its owner's hand at the beginning of the next end step" now?
pub(crate) fn can_return(g: &Game, p: PlayerId, m: PermId) -> bool {
    given(g, p, m, |e| e.returns) && !crate::cardcode::ability_locked(g, m, p)
}

/// the cost is paid: the ability goes on the stack, and as it resolves the return is set up
pub(crate) fn return_activated(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let name = "return it at the next end step";
    if crate::engine::stack::ability_window(g, p, Some(m), name, Some(3.0), None)? {
        // one delayed trigger for each activation that resolved, controlled by who activated it (CR 603.7)
        let mut due = match g.perm(m).data.get(DataKey::ReturnEnd) {
            Some(Val::List(l)) => l.clone(),
            _ => vec![],
        };
        due.push(Val::Player(p));
        g.perm_mut(m).data.set(DataKey::ReturnEnd, Val::List(due));
        crate::glog!(g, "    {} returns at the beginning of the next end step", g.perm(m).name);
    }
    Ok(())
}

/// the delayed triggers, at the beginning of each end step (`cardcode::delayed_end_step`): each goes on the stack on its
/// own; the first to resolve returns the permanent, the others find it gone
pub fn end_step_returns(g: &mut Game) -> Res {
    let due: Vec<(PermId, PlayerId)> = (0..g.players.len())
        .flat_map(|q| g.field(PlayerId(q as u8)))
        .flat_map(|m| {
            let l = match g.mark(m, DataKey::ReturnEnd) {
                Some(Val::List(l)) => l.as_slice(),
                _ => &[],
            };
            l.iter().filter_map(move |v| match v {
                Val::Player(q) => Some((m, *q)),
                _ => None,
            })
        })
        .collect();
    for &(m, _) in &due {
        g.unmark(m, DataKey::ReturnEnd);
    }
    for (m, p) in due {
        if !g.player(p).alive {
            continue;
        }
        if crate::engine::stack::trigger_window(g, p, Some(m), "return it to its owner's hand", Some(2.0))?
            && g.perm(m).on_bf
            && !g.perm(m).phased
        {
            crate::glog!(g, "    {} returns to its owner's hand", g.perm(m).name);
            crate::engine::zones::bounce(g, m)?;
        }
    }
    Ok(())
}

/// The AI's use of the return (after combat, so the card is recast on its next turn): when something else on the
/// battlefield is worth much more to copy than what this copy is
pub fn granted_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(true) || g.active != Some(p) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for m in g.player(p).perms.clone() {
        if !can_return(g, p, m) || g.perm(m).data.truthy(DataKey::ReturnEnd) || !can_pay(g, p, 2, "UU", false) {
            continue;
        }
        // (m itself leaves first, so its legendary name is no clash with the next copy)
        let own = CopyExc { not_legendary: true, ..CopyExc::default() };
        let cands: Vec<PermId> = copy_targets(g, Kind::Creature).into_iter().filter(|&x| x != m).collect();
        let Some((t, v)) = best_of(g, p, &cands, &own) else { continue };
        let gain = v - pval(g, m);
        if gain < 3.0 {
            continue;
        }
        out.push(Opt {
            utility: 0.5 + 0.3 * gain,
            label: format!("{}: return to hand, to copy {}", g.perm(m).name, g.perm(t).name),
            act: Some(Action::Plan { f: return_go, arg: m.0 as i64 }),
        });
    }
    Ok(out)
}

fn return_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !can_return(g, p, m) || !can_pay(g, p, 2, "UU", false) {
        return Ok(false);
    }
    pay(g, p, 2, "UU", false)?;
    return_activated(g, p, m)?;
    Ok(true)
}

/// Estrid's Invocation's copy: "At the beginning of your upkeep, you may exile this enchantment. If you do, return it to
/// the battlefield under its owner's control." It comes back as the card and may copy something else. The AI does it when
/// copying again (with the enters effects) is worth more than what it keeps.
fn blink_upkeep(g: &mut Game, p: PlayerId) -> Res {
    for m in g.player(p).perms.clone() {
        if g.over || !given(g, p, m, |e| e.blinks) {
            continue;
        }
        if !crate::engine::stack::trigger_window(g, p, Some(m), "exile and return it", Some(2.0))? || !g.perm(m).on_bf {
            continue;
        }
        let yes = if crate::human::is_human(g, p) {
            let prompt = format!("{}: exile it and return it (it may copy again)?", g.perm(m).name);
            crate::human::choices::yes_no(g, p, &prompt)?
        } else {
            let own = CopyExc { blinks: true, ..CopyExc::default() };
            copy_targets(g, Kind::Enchantment)
                .into_iter()
                .filter(|&x| x != m && g.perm(x).owner == p)
                .any(|x| enter_copy_value(g, p, x, &own) + etb_value(g, p, x).max(0.0) > pval(g, m) + 0.5)
        };
        if yes {
            crate::impls::t2::blink(g, p, m)?;
        }
    }
    Ok(())
}

fn zero_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

// ------------------------------------------------------------------ Mockingbird
const MOCKINGBIRD: &str = "Mockingbird";

/// the cheapest X that reaches the best creature: (X, the creature, its value). The mana spent is the whole cost at X (X + {U}
/// without a reducer or tax).
fn mockingbird_plan(g: &Game, p: PlayerId, c: CardId) -> Option<(u32, PermId, f64)> {
    // priced by `cost_of_x`: a reducer applies to the generic part that includes X, a tax after it
    let payable = |x: u32| {
        let (gn, pips) = cost_of_x(g, p, c, x as i32);
        can_pay_spell(g, p, c, gn, &pips, false)
    };
    if !payable(0) {
        return None;
    }
    let most = crate::ai::brain::max_x(g, p, c, 1, false) as u32;
    // the mana spent (generic and pips, taxes included) is what a copy's mana value may not exceed
    let spent = |x: u32| {
        let (gn, pips) = cost_of_x(g, p, c, x as i32);
        gn + pips.chars().count() as u32
    };
    let limit = spent(most);
    let cands: Vec<PermId> =
        copy_targets(g, Kind::Creature).into_iter().filter(|&x| mana_value(g, x) <= limit).collect();
    let (t, v) = best_of(g, p, &cands, &clone_exc(g, c))?;
    let mv = mana_value(g, t);
    // the smallest X whose whole cost reaches it, which a reducer makes larger than mv - 1 and a tax smaller
    let x = (0..=most).find(|&x| spent(x) >= mv)?;
    if v < 3.0 || !payable(x) {
        return None;
    }
    Some((x, t, v))
}

fn mockingbird_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || !g.player(p).hand.contains(&c) {
        return Ok(vec![]);
    }
    let Some((x, t, v)) = mockingbird_plan(g, p, c) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 1.0 + 0.5 * v,
        label: format!("Mockingbird (X = {x}, copy {})", g.perm(t).name),
        act: Some(Action::Plan { f: mockingbird_go, arg: c.0 as i64 }),
    }])
}

fn mockingbird_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) {
        return Ok(false);
    }
    let Some((x, _, _)) = mockingbird_plan(g, p, c) else { return Ok(false) };
    if !crate::ai::brain::pay_x(g, p, c, x as i32, 1, false)? {
        return Ok(false);
    }
    // what it copies is chosen as it enters (`mockingbird_entry`), and copying targets nothing
    cast_card(g, p, c, "hand", Ctx { x: x as i32, ..Ctx::default() })?;
    Ok(true)
}

// ------------------------------------------------------------------ the token-copy sorceries
/// the copy a sorcery makes: (the permanent copied, its value to p); a hasty copy that goes away is worth its
/// enters effects and one attack, a permanent copy (Flash Photography) its whole worth
fn token_value(g: &Game, p: PlayerId, x: PermId, lasting: bool) -> f64 {
    // (a second legend of one name: one goes at once, so only entering is gained)
    if legend_dup(g, p, x, &CopyExc::default()) {
        return 0.5 * copy_etb(g, p, x).max(0.0);
    }
    if lasting {
        return copy_value(g, p, x);
    }
    let mut v = copy_etb(g, p, x).max(0.0);
    if g.is_creature(x) && !g.perm(x).noatk && !dies_as_copy(g, x) {
        v += 0.3 * copied_power(g, x).max(0) as f64;
    }
    v
}

fn best_token(g: &Game, p: PlayerId, kind: Kind, lasting: bool, only: Option<PermId>) -> Option<(PermId, f64)> {
    let mut cands = token_targets(g, p, kind);
    match only {
        Some(o) => cands.retain(|&x| x == o),
        // (the AI copies no land, and a Phantasmal Image is gone before the spell can copy it)
        None => cands.retain(|&x| !g.perm(x).cd.is_some_and(|c| g.db.get(c).land) && !is_image(g, x)),
    }
    let b = max_by(&cands, |x| token_value(g, p, x, lasting))?;
    Some((b, token_value(g, p, b, lasting)))
}

fn spell_lasting(name: &str) -> bool {
    name == "Flash Photography"
}

/// practice mode: the permanents p may target with token-copy spell card c (None: not one)
pub(crate) fn token_spell_targets(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<PermId>> {
    let n = name_of(g, c);
    ["Heat Shimmer", "Molten Duplication", "Electroduplicate", PHOTO]
        .contains(&n)
        .then(|| token_targets(g, p, kind_of(n)))
}

/// the permanent the AI's token copy spell c targets as it is cast (None: not one, or nothing to copy)
pub(crate) fn ai_token_target(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    let n = name_of(g, c);
    ["Heat Shimmer", "Molten Duplication", "Electroduplicate", PHOTO].contains(&n).then_some(())?;
    best_token(g, p, kind_of(n), spell_lasting(n), None).map(|(t, _)| t)
}

fn token_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let n = name_of(g, c);
    match best_token(g, p, kind_of(n), spell_lasting(n), None) {
        Some((_, v)) if v >= if spell_lasting(n) { 3.5 } else { 2.5 } => 40 + (4.0 * v).min(25.0) as i32,
        _ => 0,
    }
}

/// Create a token that's a copy of a permanent. Heat Shimmer (exiled at the end step) and Electroduplicate (sacrificed
/// at the end step) and Molten Duplication (sacrificed at the next end step) give it haste; Flash Photography's copy
/// stays. A target chosen when the spell was cast (`ctx.target`) is kept if it is still there.
fn token_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let n_owned = name_of(g, c).to_string();
    let n = n_owned.as_str();
    let lasting = spell_lasting(n);
    // a target chosen as it was cast is the only one: gone or no longer legal, the spell does nothing
    let Some((t, _)) = best_token(g, p, kind_of(n), lasting, ctx.target) else {
        crate::glog!(g, "    {n}: no target");
        return Ok("gy");
    };
    if !crate::engine::ward::pay_ward(g, p, t)? || !g.perm(t).on_bf {
        return Ok("gy");
    }
    crate::glog!(g, "    {n}: a token copy of {}", g.perm(t).name);
    // Molten Duplication's token is an artifact in addition to its other types, and it only "gains" haste; the other
    // two copy "except it has haste", which is part of the copy (CR 707.9a): a copy of the token has it too
    let molten = n == "Molten Duplication";
    let own = CopyExc {
        add_types: if molten { Types::ARTIFACT } else { Types::default() },
        haste: !lasting && !molten,
        ..CopyExc::default()
    };
    for m in token_copy_with(g, p, t, &[], own)? {
        if !g.perm(m).on_bf || lasting {
            continue;
        }
        let x = g.perm_mut(m);
        x.sick = false; // haste
        if n == "Heat Shimmer" {
            x.temp = true; // exiled at the end step
        } else {
            x.data.set(DataKey::EotSac, Val::Bool(true)); // sacrificed at the end step
        }
    }
    Ok("gy")
}

/// Flash Photography: it may be cast as though it had flash if it targets a permanent you control, so on an
/// opponent's turn (or at the end of yours) the AI copies its own best permanent
const PHOTO: &str = "Flash Photography";

fn photo_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() && g.active == Some(p) {
        return Ok(vec![]); // its own main phase: the usual cast
    }
    if !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, 2, "UU", false) {
        return Ok(vec![]);
    }
    let mine: Vec<PermId> = g.player(p).perms.clone();
    let cands: Vec<PermId> = mine.into_iter().filter(|&x| copyable(g, p, x, Kind::Permanent)).collect();
    // the copy stays: what it gains (a second legend of a name the AI has goes at once, so only its entering counts)
    let worth = |x: PermId| token_value(g, p, x, true);
    let Some(b) = max_by(&cands, worth) else { return Ok(vec![]) };
    let v = worth(b);
    if v < 4.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 0.8 + 0.3 * v,
        label: format!("{PHOTO} (flash, copy {})", g.perm(b).name),
        act: Some(Action::Plan { f: photo_go, arg: c.0 as i64 | (b.0 as i64) << 32 }),
    }])
}

fn photo_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = (CardId(arg as u16), PermId((arg >> 32) as u32));
    if !g.player(p).hand.contains(&c) || !copyable(g, p, t, Kind::Permanent) || g.perm(t).owner != p {
        return Ok(false);
    }
    if !pay_spell(g, p, c, 2, "UU", false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })?;
    Ok(true)
}

// ------------------------------------------------------------------ Twincast, Flare of Duplication
const TWINCAST: &str = "Twincast";
const FLARE: &str = "Flare of Duplication";

/// a nontoken red creature p can sacrifice to Flare of Duplication that isn't worth more than the copy
fn flare_fodder(g: &Game, p: PlayerId, worth: f64) -> Option<PermId> {
    let cands: Vec<PermId> = g
        .creature_field(p)
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.token
                && g.is_creature(m)
                && x.cd.is_some_and(|c| g.db.get(c).colors.has('R'))
                && !g.player(p).is_commander(x.real_card())
                && pval(g, m) + 1.0 < worth
        })
        .collect();
    cands.iter().copied().min_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)))
}

/// an instant or sorcery spell was cast: copy it with the card in hand when the copy is worth it
fn copier_hook(g: &mut Game, c: CardId, p: PlayerId, spell: CardId) -> Res {
    let sd = g.db.get(spell);
    if g.in_rtf || !g.player(p).hand.contains(&c) || !(sd.instant || sd.sorcery) || spell == c {
        return Ok(());
    }
    let worth = spell_copy_value(g, p, spell);
    let flare = name_of(g, c) == FLARE;
    if worth < if flare { 4.0 } else { 3.0 } {
        return Ok(());
    }
    let by_mana = if flare { can_pay_spell(g, p, c, 1, "RR", false) } else { can_pay_spell(g, p, c, 0, "UU", false) };
    let fodder = if flare && !by_mana { flare_fodder(g, p, worth) } else { None };
    if !by_mana && fodder.is_none() {
        return Ok(());
    }
    g.in_rtf = true;
    let r = copier_go(g, c, p, spell, flare, if by_mana { None } else { fodder });
    g.in_rtf = false;
    r
}

fn copier_go(g: &mut Game, c: CardId, p: PlayerId, spell: CardId, flare: bool, sac: Option<PermId>) -> Res {
    let ctx = g.cur_cast.as_ref().filter(|x| x.0 == spell).map(|x| x.1.clone());
    if let Some(m) = sac {
        crate::glog!(g, "  {} sacrifices {} to cast {}", g.player(p).name, g.perm(m).name, name_of(g, c));
        die(g, m, "sac")?;
    } else if flare {
        pay_spell(g, p, c, 1, "RR", false)?;
    } else {
        pay_spell(g, p, c, 0, "UU", false)?;
    }
    let pl = g.player_mut(p);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(()) };
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts {}: copy {}", g.player(p).name, name_of(g, c), name_of(g, spell));
    on_cast(g, p, c)?;
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    if counter_window(g, p, c, 3.0, vec![])? {
        copy_spell(g, p, spell, ctx.as_ref(), false)?;
        g.player_mut(p).gy.push(c);
    } else {
        g.player_mut(p).gy.push(c);
    }
    check_state(g)
}

// ------------------------------------------------------------------ Peter Parker's Camera
/// enters with three film counters
fn camera_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.perm_mut(src).data.set(DataKey::Counters, Val::Int(3));
    }
    Ok(())
}

/// {2}, {T}, remove a film counter: copy target activated or triggered ability you control. The AI uses it on its own
/// important triggered ability on top of the stack (`stack::ai_respond`, importance 6 or more), and (card-models-2) on
/// its own activated ability of the ability language worth `stack::CAMERA_WORTH` (a tutor): the copy goes on the
/// stack (it can be countered), and its effect runs once more before the original resolves (`stack::copy_trigger`).
/// The abilities that can be copied (`stack::copyable`): triggers the engine can run again (a stack item with its
/// `Trigger`: hook-run, e.g. Godo's enters, and compiled ones) and the compiled activated and loyalty abilities
/// (`stack::ability_window_ex`). The copy chooses its targets anew as it resolves (the AI's best choice: "you may
/// choose new targets for the copy"). Returns true if a copy resolved.
pub fn camera_copy(g: &mut Game, q: PlayerId, item: u32) -> Res<bool> {
    let Some(cam) = g.player(q).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.on_bf
            && !x.phased
            && !x.tapped
            && !x.neutered
            && x.ability_name(&g.db) == "Peter Parker's Camera"
            && x.data.int(DataKey::Counters) > 0
    }) else {
        return Ok(false);
    };
    let Some(it) = g.stack.iter().find(|x| x.id == item).cloned() else { return Ok(false) };
    if it.controller != q || it.countered || !crate::engine::stack::copyable(&it) || !can_pay(g, q, 2, "", false) {
        return Ok(false);
    }
    pay(g, q, 2, "", false)?;
    g.perm_mut(cam).tapped = true;
    let n = g.perm(cam).data.int(DataKey::Counters);
    g.perm_mut(cam).data.set(DataKey::Counters, Val::Int(n - 1));
    crate::glog!(g, "    {} activates Peter Parker's Camera: copies {}", g.player(q).name, it.name);
    // the ability itself is on the stack too: if it is countered, nothing is copied
    let name = "copy target activated or triggered ability";
    if !crate::engine::stack::ability_window(g, q, Some(cam), name, Some(3.0), None)? {
        return Ok(false);
    }
    crate::engine::stack::copy_trigger(g, q, item)
}

// ------------------------------------------------------------------ Volatile Stormdrake
/// When it enters, exchange control of it and target creature an opponent controls. If you do, you get {E}{E}{E}{E},
/// then sacrifice that creature unless you pay {E} equal to its mana value. The AI takes the best creature it can pay
/// the energy for.
fn stormdrake_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src || !g.perm(src).on_bf {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let energy = g.player(o).energy + 4;
    let cands: Vec<PermId> = g
        .opps(o)
        .flat_map(|q| g.creature_field(q).copied().collect::<Vec<_>>())
        .filter(|&x| {
            let y = g.perm(x);
            y.on_bf
                && !y.phased
                && y.cd.is_some()
                && g.is_creature(x)
                && !untargetable(g, x)
                && mana_value(g, x) as i32 <= energy
        })
        .collect();
    let Some(t) = max_by(&cands, |x| pval(g, x)) else { return Ok(()) };
    if pval(g, t) < 2.0 {
        return Ok(()); // a creature not worth giving a 3/2 flyer for
    }
    if !crate::engine::stack::trigger_window(g, o, Some(src), "exchange control", Some(5.0))?
        || !g.perm(t).on_bf
        || !g.perm(src).on_bf
    {
        return Ok(());
    }
    let q = g.perm(t).owner;
    {
        use crate::engine::control::{Duration, gain_control};
        if !crate::engine::control::steal(g, o, t, Duration::Permanent)? {
            return Ok(()); // (a ward on it countered the exchange)
        }
        gain_control(g, q, src, Duration::Permanent); // and they control the Drake
    }
    g.player_mut(o).energy += 4;
    let mv = crate::engine::values::mana_value(g, t) as i32;
    if g.player(o).energy >= mv {
        g.player_mut(o).energy -= mv;
        crate::glog!(g, "    Volatile Stormdrake: {} pays {{E}} x{mv} for {}", g.player(o).name, g.perm(t).name);
    } else {
        crate::glog!(g, "    Volatile Stormdrake: {} sacrifices {}", g.player(o).name, g.perm(t).name);
        die(g, t, "sac")?;
    }
    Ok(())
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for n in [
        "Clone",
        SAKASHIMA,
        "Clever Impersonator",
        "Phantasmal Image",
        "Flesh Duplicate",
        "Copy Artifact",
        "Mirrormade",
        "Sculpting Steel",
        "Copy Enchantment",
        MECH,
    ] {
        let c = r.card(db, n)?;
        c.enter_copy = Some(clone_copy);
        c.prio = Some(clone_prio);
    }
    let c = r.card(db, MOCKINGBIRD)?;
    c.enter_copy = Some(clone_copy);
    c.hand_options = Some(mockingbird_options);
    c.prio = Some(zero_prio);
    for n in ["Heat Shimmer", "Molten Duplication", "Electroduplicate", PHOTO] {
        let c = r.card(db, n)?;
        c.resolve = Some(token_resolve);
        c.prio = Some(token_prio);
    }
    r.card(db, PHOTO)?.hand_options = Some(photo_options);
    for n in [TWINCAST, FLARE] {
        let c = r.card(db, n)?;
        c.hand_cast = Some(copier_hook);
        c.hand_opp_cast = Some(copier_hook);
        c.prio = Some(zero_prio);
    }
    let c = r.card(db, "Peter Parker's Camera")?;
    c.etb = Some(camera_etb);
    at_once(c, Event::Etb, true);
    let c = r.card(db, MECH)?;
    c.prio = Some(mech_prio);
    c.crew = Some(mech_crew);
    at_once(c, Event::Crew, true);
    let c = r.card(db, "Volatile Stormdrake")?;
    c.etb = Some(stormdrake_etb);
    Ok(())
}

// ------------------------------------------------------------------ --- card-models-2: vanishing
/// Vanishing (a copy's exception, `CopyExc::vanishing`: Flesh Duplicate): at the beginning of p's upkeep, a time
/// counter comes off each of p's permanents with vanishing; when the last is removed, p sacrifices it. Called by
/// `turn::upkeep` (the copy has the copied card's hooks, not Flesh Duplicate's).
pub fn vanishing_upkeep(g: &mut Game, p: PlayerId) -> Res {
    blink_upkeep(g, p)?; // Estrid's Invocation
    let ms: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && g.perm(m).exc.vanishing > 0)
        .collect();
    for m in ms {
        if g.over || !g.perm(m).on_bf || g.perm(m).owner != p || g.perm(m).data.int(DataKey::Vanish) <= 0 {
            continue;
        }
        if !crate::engine::stack::trigger_window(g, p, Some(m), "remove a time counter", Some(1.0))? || !g.perm(m).on_bf
        {
            continue;
        }
        let n = g.perm(m).data.int(DataKey::Vanish) - 1;
        g.perm_mut(m).data.set(DataKey::Vanish, Val::Int(n.max(0)));
        if n <= 0 {
            crate::glog!(g, "    {}: the last time counter is removed (vanishing)", g.perm(m).name);
            die(g, m, "sac")?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ --- card-models-2: Phantasmal Image
/// "When this creature becomes the target of a spell or ability, sacrifice it.": m (a copy with that ability: a
/// Phantasmal Image's, or a copy of one) became the target of a spell or ability; the trigger goes on the stack and its controller
/// sacrifices it. True if it was an Image (whether or not the trigger was countered). Called where the engine aims
/// at a permanent: targeted removal (`removal::apply_removal`), an ability aimed as it goes on the stack, equip.
pub fn image_targeted(g: &mut Game, m: PermId) -> Res<bool> {
    let x = g.perm(m);
    if !x.on_bf || x.neutered || !x.exc.shy {
        return Ok(false);
    }
    let o = x.owner;
    let object = g.object.0;
    if object != 0 {
        if g.perm(m).data.get(DataKey::ImageSeen) == Some(&Val::Int(object.into())) {
            return Ok(false); // already this spell or ability's target
        }
        g.perm_mut(m).data.set(DataKey::ImageSeen, Val::Int(object.into()));
    }
    let window = g.keep_object(|g| {
        crate::engine::stack::trigger_window(g, o, Some(m), "sacrifice it (it became a target)", Some(2.0))
    })?;
    if window && g.perm(m).on_bf {
        crate::glog!(g, "    {} sacrifices {} (Phantasmal Image became a target)", g.player(o).name, g.perm(m).name);
        die(g, m, "sac")?;
    }
    Ok(true)
}

/// m is a copy with Phantasmal Image's ability: targeting it sacrifices it, so the AI never equips it
pub fn is_image(g: &Game, m: PermId) -> bool {
    g.perm(m).exc.shy && !g.perm(m).neutered
}
