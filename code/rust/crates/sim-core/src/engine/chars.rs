//! The characteristics pass (Phase 3, CR 613): one place works out what a permanent is (its card types, subtypes,
//! colours, abilities, keywords, power and toughness), in the rules' layer order, and every rule reads it from here.
//! Design: `documents/audit/phase3/chars-design.md`.
//!
//! The layers, and where each is fed from:
//! 1. copy: `Perm::cd` holds the copiable values (a copy's `cd` is the copied card), `Perm::exc` the copy's
//!    exceptions (added types, one creature type, new colours, set P/T);
//! 2. control: `Perm::owner` (the controller), not a characteristic here;
//! 3. text: nothing in the pool changes text;
//! 4. type: printed types, animation (`DataKey::Anim`), `NotCreature`, changeling, Maskwood Nexus, "all types";
//! 5. colour: the copy's colours, devoid, the card's or the token's colours;
//! 6. ability: `Perm::neutered` (abilities lost), keywords from the card, the token, Auras, card code, the ability
//!    language's statics, and the effects that remove one (Colossus Hammer);
//! 7. power and toughness: 7a characteristic-defining (Adeline), 7b set base (Wrecking Ball Arm), 7c the changes
//!    (counters, anthems, equipment, pumps, Elesh Norn's -2/-2), then the floor of 0 on power.
//!
//! Speed: these are the engine's hottest reads (`is_creature` alone has ~900 callers, power and keywords are read
//! in every combat and every evaluation). Each layer has its own reader, computed on demand with the old fast paths
//! (no Aura, no hooked card, ability language off); `chars` builds the whole struct for tests, logs and practice.
//! There is no cache: the game has no state version, and permanents are changed in place everywhere.

use crate::cards::{Colors, Types};
use crate::dsl::model::Ability;
use crate::dsl::{self, DslCtx};
use crate::engine::hooks::hooked;
use crate::engine::values::{card_tag, equipped, has, norn_vs};
use crate::hooks::Event;
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

/// A permanent's characteristics now, every layer applied.
#[derive(Debug, Clone, PartialEq)]
pub struct Chars {
    /// card types (a token is a creature unless its card says otherwise; a copy's added types)
    pub types: Types,
    /// a creature now (animated, or not a creature any more)
    pub creature: bool,
    /// subtypes, lower case
    pub subtypes: Vec<Sym>,
    /// a creature that is every creature type (Maskwood Nexus, Mirror Entity)
    pub all_creature_types: bool,
    pub colors: Colors,
    /// its abilities are on (not lost to Tishana's Tidebinder, Darksteel Mutation, a face-down 2/2 ...)
    pub abilities_on: bool,
    /// the keywords of `KEYWORDS` it has
    pub keywords: Vec<Sym>,
    pub power: i32,
    pub toughness: i32,
}

/// The keywords the engine asks about (`chars` lists which of these a permanent has).
pub const KEYWORDS: [&str; 18] = [
    "flying",
    "haste",
    "lifelink",
    "first strike",
    "trample",
    "vigilance",
    "hexproof",
    "deathtouch",
    "reach",
    "indestructible",
    "fear",
    "double strike",
    "unblockable",
    "toxic",
    "shroud",
    "menace",
    "cant_block",
    "intimidate",
];

/// Every characteristic of m, in layer order.
pub fn chars(g: &Game, m: PermId) -> Chars {
    let creature = is_creature(g, m);
    Chars {
        types: card_types(g, m),
        creature,
        subtypes: subtypes(g, m),
        all_creature_types: creature && all_creature_types(g, m),
        colors: colors(g, m),
        abilities_on: abilities_on(g, m),
        keywords: KEYWORDS.iter().copied().filter(|k| has_keyword(g, m, k)).collect(),
        power: power(g, m),
        toughness: toughness(g, m),
    }
}

// ================================================================== layer 4: type
/// A Spacecraft (`station=N` hand tag: The Seriema) whose charge counters have reached N: it is a creature for as long
/// as they stay there (CR 721.2b: a condition on the counters, not a one-time change). Its printed power and toughness
/// are the permanent's own `pow`/`tgh` (set as it enters, by the card's `as_enters` hook), so a later base-setting
/// effect (Darksteel Mutation, Kenrith's Transformation, Tezzeret's emblem) wins as it does for any creature.
pub(crate) fn station_met(g: &Game, m: &crate::state::Perm) -> bool {
    !m.data.truthy(DataKey::Facedown)
        && m.cd.is_some_and(|c| {
            let d = g.db.get(c);
            d.tag(Tag::Station) && m.data.int(DataKey::Charge) >= d.tags.int_or_0(Tag::Station) as i64
        })
}

/// Is m a creature now (Python's `Perm.creature`): a token, a creature card, or animated. A modal card played as its
/// land face (Witch-Blessed Meadow) is not a creature by its printed face, but a later effect (an animation, a copy
/// that makes it a creature) still can.
pub fn is_creature(g: &Game, m: PermId) -> bool {
    let m = g.perm(m);
    let printed = !m.data.truthy(DataKey::LandFace) // the land face replaces the printed creature type
        && ((m.token && m.cd.is_none_or(|c| g.db.get(c).creature)) // a Powerstone token is an artifact, not a creature
            || m.cd.is_some_and(|c| g.db.get(c).creature));
    (printed
        || m.data.truthy(DataKey::Facedown)
        || m.data.truthy(DataKey::Anim)
        || station_met(g, m) // a Spacecraft with enough charge counters (The Seriema)
        || m.exc.add_types.has(Types::CREATURE)) // --- urdragon: Astral Dragon's tokens are creatures as they enter
        && !m.data.truthy(DataKey::NotCreature) // --- Tiers 4/5 (chulane-kinnan): Enduring Vitality's return
}

/// m's card types, including those a copy has in addition (Copy Artifact's enchantment) and Liquimetal Torque's; a
/// token has creature and what its maker gave it (a Construct is an artifact)
pub fn card_types(g: &Game, m: PermId) -> Types {
    let x = g.perm(m);
    let mut also = x.exc.add_types;
    // made an artifact: a token made as one (a Construct, a Thopter), Liquimetal Torque's mark (until the end of the turn
    // it was put on), or Mycosynth Lattice's "all permanents are artifacts"
    let marked = match x.data.get(DataKey::Artifact) {
        Some(Val::Stamp(st)) => *st == g.turn_stamp(),
        _ => x.data.truthy(DataKey::Artifact),
    };
    if marked || x.cd.is_none() && x.ttypes.contains(&"artifact") || !hooked(g, Event::AllArtifacts).is_empty() {
        also = Types::union(also, Types::ARTIFACT);
    }
    if x.cd.is_none() && x.ttypes.contains(&"enchantment") {
        also = Types::union(also, Types::ENCHANTMENT);
    }
    let base = if x.data.truthy(DataKey::LandFace) {
        Types::LAND // the back face is a land, whatever the front face's card data says
    } else if x.data.truthy(DataKey::Facedown) {
        Types::CREATURE // face down: a 2/2 creature and nothing else (CR 708.2)
    } else {
        x.cd.map_or(Types::CREATURE, |c| g.db.get(c).types)
    };
    let base = if station_met(g, x) { Types::union(base, Types::CREATURE) } else { base }; // an artifact creature
    let base = if x.token && (x.data.truthy(DataKey::Artifact) || x.ttypes.contains(&"artifact")) {
        Types::union(base, Types::ARTIFACT)
    } else {
        base
    };
    let base = if x.token && x.ttypes.contains(&"enchantment") { Types::union(base, Types::ENCHANTMENT) } else { base };
    Types::union(base, also)
}

pub const ALL_TYPES: [&str; 19] = [
    "human",
    "warrior",
    "shaman",
    "wizard",
    "elf",
    "goblin",
    "ninja",
    "rogue",
    "zombie",
    "angel",
    "demon",
    "dragon",
    "soldier",
    "knight",
    "cleric",
    "faerie",
    "elemental",
    "druid",
    "spirit",
];
pub const NONCREATURE_TYPES: [&str; 18] = [
    "aura",
    "equipment",
    "vehicle",
    "saga",
    "treasure",
    "food",
    "clue",
    "curse",
    "shrine",
    "artifact",
    "battle",
    "creature",
    "enchantment",
    "instant",
    "kindred",
    "land",
    "planeswalker",
    "sorcery",
];

/// m's subtypes (lower case): printed for Scryfall-built cards, set on tokens by their maker (Python's `subtypes`)
pub fn subtypes(g: &Game, m: PermId) -> Vec<Sym> {
    let x = g.perm(m);
    if let Some(s) = x.eot_type {
        // "becomes a Hero" until end of turn: its creature types are replaced, its other subtypes stay (CR 205.1a)
        let mut kept = printed_subtypes(g, m);
        kept.retain(|t| NONCREATURE_TYPES.contains(t) || LAND_TYPES.contains(t));
        kept.push(s);
        return kept;
    }
    printed_subtypes(g, m)
}

pub const LAND_TYPES: [&str; 11] =
    ["plains", "island", "swamp", "mountain", "forest", "cave", "desert", "gate", "lair", "locus", "sphere"];

fn printed_subtypes(g: &Game, m: PermId) -> Vec<Sym> {
    let x = g.perm(m);
    if x.data.truthy(DataKey::Facedown) {
        return vec![]; // a face-down permanent is a creature with no creature types (CR 708.2)
    }
    if let Some(Val::Str(s)) = x.data.get(DataKey::NewType) {
        // an Elk, an Insect, a Coward: that type, and what it became "in addition" since
        let s: Sym = s;
        let mut all = vec![s];
        all.extend(x.ttypes.iter().copied().filter(|t| *t != s));
        return all;
    }
    // The transformed Saga retains its physical card id for its hooks and zone changes; its copiable back face
    // has Fox and Monk, and no Saga subtype. `as_enters` sets these for copies too.
    if x.exc.pt == Some((3, 4))
        && x.cd.is_some_and(|c| &*g.db.get(c).name == "The Restoration of Eiganjo // Architect of Restoration")
    {
        return x.ttypes.clone();
    }
    if let Some(s) = x.exc.only_subtype {
        return vec![s]; // a copy that has only this creature type (Preston's Illusions)
    }
    let Some(c) = x.cd else { return x.ttypes.clone() };
    if x.data.truthy(DataKey::LandFace) || x.data.truthy(DataKey::Facedown) {
        return x.ttypes.clone(); // the land face has no creature types
    }
    let d = g.db.get(c);
    let mut s: Vec<Sym> = d.subtypes.iter().map(|t| crate::sym::intern(t)).collect();
    if d.has_kw("changeling") {
        s.extend(ALL_TYPES.iter().copied());
    }
    if s.is_empty() {
        for (t, k) in
            [(Tag::Human, "human"), (Tag::Warrior, "warrior"), (Tag::Shaman, "shaman"), (Tag::Wizard, "wizard")]
        {
            if d.tag(t) {
                s.push(k);
            }
        }
    }
    for t in &x.ttypes {
        if !s.contains(t) {
            s.push(t);
        }
    }
    s
}

/// Maskwood Nexus: p's creatures are every creature type
pub fn maskwood(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| !g.perm(m).phased && is_fx(g, m, NamedFx::AllCreatureTypes))
}

/// m (a creature) is every creature type: Maskwood Nexus, or Mirror Entity's "all types" this turn
fn all_creature_types(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    let changeling = x.cd.is_none()
        && !x.neutered
        && matches!(x.data.get(DataKey::Kws), Some(Val::List(kws)) if kws.contains(&Val::Str("changeling")));
    maskwood(g, x.owner) || x.eot_kw.contains(&"all types") || changeling
}

/// m has subtype t (Mirror Entity and Maskwood Nexus make creatures every type)
pub fn has_subtype(g: &Game, m: PermId, t: &str) -> bool {
    if subtypes(g, m).contains(&t) {
        return true;
    }
    is_creature(g, m) && !NONCREATURE_TYPES.contains(&t) && all_creature_types(g, m)
}

/// m is a Human: its creature types as they are now (`subtypes`: printed, changeling, a token's, the hand tag of a card
/// built without types; none face down, one after a transforming Aura), or every type (Maskwood Nexus)
pub fn is_human_creature(g: &Game, m: PermId) -> bool {
    has_subtype(g, m, "human")
}

// ================================================================== layer 5: colour
/// a permanent's colours (cards: coloured mana symbols in the cost; tokens: their token colour)
pub fn colors(g: &Game, m: PermId) -> Colors {
    let x = g.perm(m);
    // Leyline of the Guildpact (layer 5, after any copy exception of layer 1): a nonland permanent you control is every
    // colour. Lands (manlands and a land's other face too) keep theirs. Only a game with hooked cards pays for the scan
    if !g.hooks.is_empty() && !is_land_perm(g, m) && leyline(g, x.owner) {
        return Colors::from_letters("WUBRG");
    }
    if x.data.truthy(DataKey::Facedown) {
        return Colors::NONE; // face down it is a colourless creature, whatever the card (CR 708.2a)
    }
    if let Some(c) = x.exc.colors {
        return c;
    }
    if x.data.truthy(DataKey::LandFace) || x.data.truthy(DataKey::Facedown) {
        return Colors::NONE; // a land has no colour, whatever the front face costs; nor has a face-down permanent
    }
    match x.cd {
        Some(c) if g.db.get(c).kws.iter().any(|k| &**k == "devoid") => Colors::NONE, // Spawn-Gang Commander
        Some(c) => g.db.get(c).colors,
        None => x.colors,
    }
}

/// m is a land (the card's type, or a land's other face): Leyline's colours skip it
fn is_land_perm(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.data.truthy(DataKey::LandFace) || x.cd.is_some_and(|c| g.db.get(c).land)
}

/// p controls a Leyline of the Guildpact that is on the battlefield, phased in, with its abilities on. A copy of it is
/// found through the copy's card (`cd`). Scans `g.hooks` only: Leyline has card code, so it is listed there.
pub fn leyline(g: &Game, p: PlayerId) -> bool {
    if !g.leyline_deck {
        return false; // no deck holds a Leyline (a copy needs one too): skip the scan of every hooked permanent
    }
    g.hooks.iter().any(|&h| {
        let x = g.perm(h);
        x.owner == p && x.on_bf && !x.phased && !x.neutered && is_fx(g, h, NamedFx::AllColors)
    })
}

// ================================================================== layer 6: ability
/// m's abilities are on (not lost to an effect that removes them)
pub fn abilities_on(g: &Game, m: PermId) -> bool {
    !g.perm(m).neutered
}

/// Refresh the timestamp of a static ability source when it enters or becomes attached (CR 613.7).
/// The existing monotone battlefield generation also invalidates characteristic caches.
pub fn ability_timestamp(g: &mut Game, m: PermId) {
    g.bf_ver += 1;
    g.perm_mut(m).ability_time = g.bf_ver as i64;
}

/// Record when a resolving effect removed the permanent's abilities.
pub fn remove_abilities(g: &mut Game, m: PermId) {
    g.bf_ver += 1;
    let at = g.bf_ver as i64;
    g.perm_mut(m).neutered = true;
    g.perm_mut(m).loss_time = at;
}

/// An effect that had taken m's abilities ended (`ended`: the Aura or Tidebinder that leaves; m itself when it turns
/// face up). They are back unless something still takes them away: m is face down (a face-down creature has none of its
/// card's abilities), another source of removal is still there, or one that nothing ends was applied to it.
pub fn abilities_return(g: &mut Game, m: PermId, ended: PermId) {
    let mut at = g.perm(m).lost_for_good;
    for &a in &g.auras {
        let x = g.perm(a);
        if a != ended && x.on_bf && x.attached == Some(m) && crate::impls::rules::removes_abilities(g, a) {
            at = at.max(x.ability_time);
        }
    }
    for &b in g.players.iter().flat_map(|q| &q.perms) {
        if b != ended
            && g.perm(b).on_bf
            && let Some((bound, t)) = crate::impls::partials::binding(g, b)
            && bound == m
        {
            at = at.max(t);
        }
    }
    let x = g.perm_mut(m);
    x.neutered = x.data.truthy(DataKey::Facedown) || at > 0;
    x.loss_time = at;
    g.bf_ver += 1;
}

/// Does this source grant an ability after the recipient's last ability-removing effect in layer 6?
pub fn grants_after_loss(g: &Game, src: PermId, m: PermId) -> bool {
    let x = g.perm(src);
    x.on_bf && !x.phased && !x.neutered && (!g.perm(m).neutered || x.ability_time > g.perm(m).loss_time)
}

/// Does m have keyword kw (lower case)? Python's `dsl.has_kw`.
pub fn has_keyword(g: &Game, m: PermId, kw: &str) -> bool {
    keyword_from(g, m, kw, true)
}

/// does something give m the keyword `kw` (a card's own printed text aside)?
pub fn granted_keyword(g: &Game, m: PermId, kw: &str) -> bool {
    keyword_from(g, m, kw, false)
}

fn keyword_from(g: &Game, m: PermId, kw: &str, printed: bool) -> bool {
    let x = g.perm(m);
    if loses_keyword(g, m, kw) {
        return false; // Colossus Hammer
    }
    if kw == "haste" && x.data.get(DataKey::SneakAttack).is_some() {
        return true;
    }
    if x.eot_kw.contains(&kw) {
        return true;
    }
    if kw == "trample" && x.data.get(DataKey::Role) == Some(&Val::Bool(true)) {
        return true; // a Monster Role
    }
    if matches!(kw, "menace" | "cant_block") && x.data.truthy(DataKey::Suspect) {
        return true; // suspected
    }
    if kw == "flying" && is_creature(g, m) && g.player(x.owner).elspeth_emblem {
        return true; // Elspeth's emblem
    }
    if kw == "indestructible" && g.player(x.owner).emblems.contains(&crate::impls::vondam_elspeth::EMBLEM) {
        // Elspeth, Knight-Errant's emblem: "Artifacts, creatures, enchantments, and lands you control have indestructible"
        let t = card_types(g, m);
        if is_creature(g, m) || t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT) || t.has(Types::LAND) {
            return true;
        }
    }
    match x.cd {
        None => {
            if let Some(Val::List(v)) = x.data.get(DataKey::Kws)
                && v.iter().any(|k| matches!(k, Val::Str(s) if *s == kw))
            {
                return true; // a token made with keywords (Samurai)
            }
        }
        Some(c) => {
            if printed && !x.neutered && g.db.get(c).has_kw(kw) {
                return true;
            }
        }
    }
    if !g.auras.is_empty() && crate::cardcode::attached_kw(g, m, kw) {
        return true;
    }
    if !g.hooks.is_empty() && crate::cardcode::granted_kw(g, m, kw) {
        return true;
    }
    if kw == "indestructible" && crate::impls::kyodai::grants(g, m) {
        return true; // Kyodai: a resolved duration effect, which neither ability loss nor phasing out of a hook ends
    }
    if !dsl::active(g) {
        return false;
    }
    if let Some(cd) = x.cd.filter(|_| !x.neutered) {
        for a in g.db.get(cd).abilities.iter() {
            if let Ability::Static { kind, keyword, .. } = a {
                match kind.as_str() {
                    "unblockable" if kw == "unblockable" => return true,
                    "cant_block" if kw == "cant_block" => return true,
                    "self_keyword" if keyword.as_deref() == Some(kw) => return true,
                    _ => {}
                }
            }
        }
    }
    let cre = is_creature(g, m);
    for (q, src, ab, i) in dsl::statics(g, "keyword") {
        if let Ability::Static { keyword, filter, .. } = &ab[i]
            && keyword.as_deref() == Some(kw)
            && !g.perm(src).neutered // layer 6: a source that lost its abilities grants nothing
            && (cre || dsl::noncreature_ok(filter.as_ref())) // Tier 3 (aurelia): "permanents you control have" (Avacyn)
            && dsl::matches(g, q, m, filter.as_ref(), Some(src))
        {
            return true;
        }
    }
    for (_, src, ab, i) in dsl::statics(g, "equip_keyword") {
        if let Ability::Static { keyword, .. } = &ab[i]
            && keyword.as_deref() == Some(kw)
            && !g.perm(src).neutered
            && g.perm(src).attached == Some(m)
        {
            return true;
        }
    }
    false
}

// ================================================================== layer 7: power and toughness
/// Power and toughness are clamped to +-POWER_CAP (2^20) when read. A Thrakkus-style doubling can take a creature toward
/// `i32::MAX`; sums over a board (each side holds at most a few hundred creatures) and multiplied damage then wrapped
/// and panicked (release builds check overflow). A million power is lethal ten thousand times over, so the clamp changes
/// no game that stayed in range.
pub const POWER_CAP: i32 = 1 << 20;

/// m's power now (Python's `epow`)
pub fn power(g: &Game, m: PermId) -> i32 {
    // layer 7d: a switched creature's power is what its toughness would be
    let v = if g.perm(m).eot_switch { unswitched_toughness(g, m) } else { unswitched_power(g, m) };
    v.clamp(0, POWER_CAP)
}

/// m's toughness now (Python's `etgh`)
pub fn toughness(g: &Game, m: PermId) -> i32 {
    let v = if g.perm(m).eot_switch { unswitched_power(g, m) } else { unswitched_toughness(g, m) };
    v.clamp(-POWER_CAP, POWER_CAP)
}

fn unswitched_power(g: &Game, m: PermId) -> i32 {
    let x = g.perm(m);
    let p = x.owner;
    let mut v = x.pow + x.plus + static_bonus(g, m);
    if card_tag(g, m, Tag::Adeline) && x.eot_base.is_none() && equipped_base(g, m).is_none() {
        // 7a (Adeline's power) is overridden by a 7b base from an Equipment (Wrecking Ball Arm)
        let n = g.player(p).perms.iter().filter(|&&o| is_creature(g, o) && !g.perm(o).phased).count() as i32;
        v = n + x.plus + static_bonus(g, m);
    }
    if equipped(g, m, Tag::Sword) {
        v += 2;
    }
    if norn_vs(g, p) {
        v -= 2;
    }
    v = v.saturating_add(pt_changes(g, m).0); // --- urdragon: Thrakkus doublings can pass i32
    v = v.saturating_sub(crate::impls::blue_cards::weakened(g, m)); // Mouth of the Storm
    v = v.saturating_add(crate::impls::lili_last_hope::until_pt(g, m).0); // Liliana, the Last Hope's +1
    let pl = g.player(p);
    let cre = is_creature(g, m);
    if pl.pump != 0 && cre {
        v = v.max(pl.pump);
    }
    if cre {
        v = v.saturating_add(pl.pumpadd);
    }
    v
}

fn unswitched_toughness(g: &Game, m: PermId) -> i32 {
    let x = g.perm(m);
    let mut v = x.tgh + x.plus + static_bonus(g, m);
    v = v.saturating_add(pt_changes(g, m).1);
    v = v.saturating_add(crate::impls::lili_last_hope::until_pt(g, m).1); // Liliana, the Last Hope's +1
    if equipped(g, m, Tag::Sword) {
        v += 2;
    }
    if norn_vs(g, x.owner) {
        v -= 2;
    }
    v
}

/// anthems and equipment that change a creature's size (the tagged ones: card code's and auto-tagged)
pub fn static_bonus(g: &Game, m: PermId) -> i32 {
    if !is_creature(g, m) {
        return 0;
    }
    let x = g.perm(m);
    let p = x.owner;
    let tagged = |t: Tag| card_tag(g, m, t);
    let mut b = 0;
    if x.data.truthy(DataKey::Role) {
        b += 1; // a Monster Role
    }
    if has(g, p, Tag::Anthem2) && !tagged(Tag::Anthem2) {
        b += 2; // Elesh Norn, Grand Cenobite
    }
    if has(g, p, Tag::Anthemnh) && !tagged(Tag::Anthemnh) && !is_human_creature(g, m) {
        b += 1; // Mikaeus
    }
    if has(g, p, Tag::Warleader) {
        b += 1; // Warleader's Call
    }
    if x.orig != p && has(g, p, Tag::Garland) {
        b += 2; // Garland: creatures you don't own
    }
    for &o in &g.player(p).perms {
        let y = g.perm(o);
        if o != m
            && !y.phased
            && !y.neutered // layer 6: an anthem that lost its abilities
            && let Some(c) = y.cd
            && let Some(a) = g.db.get(c).tags.int(Tag::Anth)
        {
            // auto-tagged anthems (Commander's Insignia: +1/+1 for each time the commander was cast from the command zone)
            b += if g.db.get(c).named == Some(NamedFx::PerCommandCast) {
                crate::impls::t0_zurgo::command_casts(g, p)
            } else {
                a
            };
        }
    }
    if equipped(g, m, Tag::Flail) {
        b += crate::impls::tymna_cards::colors_among(g, p).count() as i32; // Conqueror's Flail: +1/+1 per colour among your permanents
    }
    if equipped(g, m, Tag::Animist) {
        b += 1;
    }
    if equipped(g, m, Tag::Nim) {
        b += 2; // Nim Deathmantle
    }
    if equipped(g, m, Tag::Helm) {
        b += 2; // Champion's Helm
    }
    b
}

/// Power and toughness changes beyond printed stats and counters: until-end-of-turn pumps, Auras (card code), then
/// the ability language's anthems, equipment bonuses and self-scaling creatures. Python's `dsl.pt`.
pub fn pt_changes(g: &Game, m: PermId) -> (i32, i32) {
    let x = g.perm(m);
    let (mut dp, mut dt) = x.eot_pt;
    if !g.auras.is_empty() || g.selfpt || g.player(x.owner).elspeth_emblem {
        let (a, b) = crate::cardcode::attached_bonus(g, m);
        dp += a;
        dt += b;
    }
    if let Some((bp, bt)) = x.eot_base {
        dp += bp - x.pow; // "base power and toughness N/M until end of turn"
        dt += bt - x.tgh;
    }
    if !dsl::active(g) {
        return (dp, dt);
    }
    let cre = is_creature(g, m);
    // one pass over the statics of the three kinds that change power and toughness (anthem, equip_bonus,
    // bma_anthem); the sums do not depend on the order
    let owner = x.owner;
    for q in g.players.iter().filter(|q| q.alive) {
        for src in q.perms.iter().copied().chain(dsl::land_sources(g, q.id)) {
            let s = g.perm(src);
            let Some(cd) = s.cd else { continue };
            if s.phased || s.owner != q.id || s.neutered {
                continue;
            }
            for a in g.db.get(cd).abilities.iter() {
                let Ability::Static { kind, pow, tgh, filter, per, .. } = a else { continue };
                match kind.as_str() {
                    "anthem" => {
                        if cre && dsl::matches(g, q.id, m, filter.as_ref(), Some(src)) {
                            // --- Tier 3 (marwyn): "+1/+1 for each +1/+1 counter on ~" (Joraga Warcaller)
                            let k = if per.is_some() {
                                dsl::num(g, q.id, per.as_ref(), &DslCtx::base(), Some(src))
                            } else {
                                1
                            };
                            dp += pow.unwrap_or(0) * k;
                            dt += tgh.unwrap_or(0) * k;
                        }
                    }
                    "equip_bonus" => {
                        if s.attached == Some(m) {
                            dp += pow.unwrap_or(0);
                            dt += tgh.unwrap_or(0);
                        }
                    }
                    "bma_anthem" => {
                        if s.plus >= 7 && cre && owner == q.id {
                            dp += 5; // Beastmaster Ascension with 7+ quest counters
                            dt += 5;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some((bp, bt)) = equipped_base(g, m).filter(|_| x.eot_base.is_none()) {
        dp += bp - x.pow; // Wrecking Ball Arm, Hulkbuster Armor: base power and toughness
        dt += bt - x.tgh;
    }
    let shaped = equipped_lords(g, m); // Auriok Steelshaper
    dp += shaped;
    dt += shaped;
    if let Some(cd) = x.cd.filter(|_| !x.neutered) {
        // "*/*" is a characteristic-defining ability (layer 7a): a base set in 7b (Secret Identity, Hulkbuster Armor)
        // replaces it. "+1/+1 for each ..." (7c) still applies on top
        let base_set = x.eot_base.is_some() || equipped_base(g, m).is_some();
        let defines = |base0: &Option<bool>| *base0 == Some(true) || g.db.get(cd).tags.int(Tag::Pow) == Some(0);
        for a in g.db.get(cd).abilities.iter() {
            if let Ability::Static { kind, per, pow, tgh, base0, .. } = a
                && kind == "self_scaling"
                && !(base_set && defines(base0))
            {
                let k = dsl::num(g, x.owner, per.as_ref(), &DslCtx::base(), Some(m));
                dp += pow.unwrap_or(1) * k;
                dt += tgh.unwrap_or(0) * k;
                if *base0 == Some(true) {
                    dt += k;
                }
            }
        }
    }
    (dp, dt)
}

// ================================================================== the named effects (one table)
/// What a card's presence does to other permanents' characteristics, beyond its compiled abilities and tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedFx {
    /// layer 4: its controller's creatures are every creature type (Maskwood Nexus)
    AllCreatureTypes,
    /// layer 4: every land is this basic land type too (WUBRG letter: Yavimaya G, Urborg B)
    LandsAre(char),
    /// layers 4 and 5: its controller's nonland permanents are all colours and their lands every basic land type
    /// (Leyline of the Guildpact; read through `leyline`)
    AllColors,
    /// layer 5: it is all five colours (Transguild Courier: "is all colors", a characteristic-defining ability, so it holds
    /// in every zone: `CardDef::colors` is WUBRG, set where the card is loaded)
    SelfAllColors,
    /// layer 6: the creature it equips loses this keyword (Colossus Hammer: flying)
    EquippedLoses(&'static str),
    /// layer 7b: the creature it equips has this base power and toughness (Wrecking Ball Arm, Hulkbuster Armor)
    EquippedBase(i32, i32),
    /// layer 7c: its auto-tagged anthem is +1/+1 per time its controller cast the commander from the command zone
    /// (Commander's Insignia)
    PerCommandCast,
    /// layer 7c: while it is equipped, its controller's Soldiers and Knights get +1/+1 (Auriok Steelshaper)
    EquippedLord,
}

/// A card name, the layer its effect applies in, and the effect.
#[derive(Debug, Clone, Copy)]
pub struct Named {
    pub name: &'static str,
    pub layer: &'static str,
    pub fx: NamedFx,
}

/// The cards whose characteristic-changing effect is read by name (each was a name check at its use site).
pub const NAMED: [Named; 10] = [
    Named { name: "Maskwood Nexus", layer: "4", fx: NamedFx::AllCreatureTypes },
    Named { name: "Yavimaya, Cradle of Growth", layer: "4", fx: NamedFx::LandsAre('G') },
    Named { name: "Urborg, Tomb of Yawgmoth", layer: "4", fx: NamedFx::LandsAre('B') },
    Named { name: "Leyline of the Guildpact", layer: "4/5", fx: NamedFx::AllColors },
    Named { name: "Transguild Courier", layer: "5", fx: NamedFx::SelfAllColors },
    Named { name: "Colossus Hammer", layer: "6", fx: NamedFx::EquippedLoses("flying") },
    Named { name: "Wrecking Ball Arm", layer: "7b", fx: NamedFx::EquippedBase(7, 7) },
    Named { name: "Hulkbuster Armor", layer: "7b", fx: NamedFx::EquippedBase(9, 9) },
    Named { name: "Commander's Insignia", layer: "7c", fx: NamedFx::PerCommandCast },
    Named { name: "Auriok Steelshaper", layer: "7c", fx: NamedFx::EquippedLord },
];

/// the named effect of a card, if it has one
pub fn named_fx(name: &str) -> Option<NamedFx> {
    NAMED.iter().find(|n| n.name == name).map(|n| n.fx)
}

/// permanent m's named effect is `fx`
fn is_fx(g: &Game, m: PermId, fx: NamedFx) -> bool {
    g.perm(m).cd.is_some_and(|c| g.db.get(c).named == Some(fx))
}

/// the named effects of the Equipment attached to m (among its controller's permanents)
fn equipment_fx(g: &Game, m: PermId) -> impl Iterator<Item = NamedFx> + '_ {
    g.player(g.perm(m).owner).perms.iter().filter_map(move |&e| {
        let x = g.perm(e);
        if x.attached != Some(m) || !x.on_bf || x.neutered || !crate::impls::cloud::is_equipment(g, e) {
            return None;
        }
        g.db.get(x.cd?).named
    })
}

/// some player's land makes every land this basic type (Yavimaya, Urborg); not one that is a plain Mountain under
/// Blood Moon: it has lost that ability (layer 4 depends on layer 6 here)
pub fn lands_are(g: &Game, ch: char) -> bool {
    // (read for every list of mana sources: the card is looked at first, the rest only for one that says so)
    let says = |l: PermId| is_fx(g, l, NamedFx::LandsAre(ch)) && !crate::engine::mana::moon_land(g, l);
    g.players.iter().filter(|q| q.alive).any(|q| q.lands.iter().any(|&l| says(l) && !g.perm(l).phased))
        || g.animated.iter().any(|a| {
            let body = g.perm(a.1); // (the creature an animated land became: `lands::controlled`)
            says(a.2) && body.on_bf && !body.phased && g.player(body.owner).alive
        })
}

/// layer 4: land l's basic land types (WUBRG letters: Plains, Island, Swamp, Mountain, Forest). Blood Moon makes a
/// nonbasic land a Mountain only (its printed types go); Yavimaya and Urborg add Forest and Swamp to every land, and
/// Leyline of the Guildpact and Dryad of the Ilysian Grove every basic type to their controller's lands (Blood Moon wins:
/// the engine has no timestamps).
pub fn land_types(g: &Game, l: PermId) -> Colors {
    if crate::engine::mana::moon_land(g, l) {
        return Colors::from_letters("R");
    }
    let mut t = g.perm(l).cd.map_or(Colors::NONE, |c| g.db.get(c).land_types);
    let owner = g.perm(l).owner;
    if !g.hooks.is_empty() && (leyline(g, owner) || crate::cardcode::dryad_colors(g, owner)) {
        // Leyline of the Guildpact, Dryad of the Ilysian Grove: every basic land type
        t = t.union(Colors::from_letters("WUBRG"));
    }
    for (ch, s) in [('G', "G"), ('B', "B")] {
        if lands_are(g, ch) {
            t = t.union(Colors::from_letters(s));
        }
    }
    t
}

/// m loses keyword kw to an Equipment on it (layer 6: Colossus Hammer)
pub fn loses_keyword(g: &Game, m: PermId, kw: &str) -> bool {
    NAMED.iter().any(|n| matches!(n.fx, NamedFx::EquippedLoses(k) if k == kw))
        && equipment_fx(g, m).any(|f| matches!(f, NamedFx::EquippedLoses(k) if k == kw))
}

/// the base power and toughness an Equipment sets on m (layer 7b: Wrecking Ball Arm 7/7, Hulkbuster Armor 9/9), the
/// largest of those on it
pub fn equipped_base(g: &Game, m: PermId) -> Option<(i32, i32)> {
    equipment_fx(g, m)
        .filter_map(|f| match f {
            NamedFx::EquippedBase(p, t) => Some((p, t)),
            _ => None,
        })
        .max()
}

/// layer 7c, Auriok Steelshaper: as long as it is equipped, each Soldier and Knight you control gets +1/+1
fn equipped_lords(g: &Game, m: PermId) -> i32 {
    // count the equipped Steelshapers first (almost always none, a name compare per permanent); only then pay for the
    // subtype lookup of m
    let pl = g.player(g.perm(m).owner);
    let n = pl
        .perms
        .iter()
        .filter(|&&s| {
            is_fx(g, s, NamedFx::EquippedLord)
                && g.perm(s).on_bf
                && !g.perm(s).phased
                && !crate::impls::cloud::equipment_on(g, s).is_empty()
        })
        .count() as i32;
    if n == 0 || !(has_subtype(g, m, "soldier") || has_subtype(g, m, "knight")) {
        return 0;
    }
    n
}
