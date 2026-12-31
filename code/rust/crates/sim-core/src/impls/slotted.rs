//! Instants and sorceries card code carries out that have several targets, or modes. Both are chosen as the spell is
//! cast (CR 601.2b-c) and kept on the item (`Ctx::modes`, `Ctx::slots`), so the spell can be answered for any of them
//! and each can be changed; as it resolves the illegal ones are left out, and it does nothing only when all of them
//! are (608.2b). The card's code reads what it was given and picks nothing itself. (One target and no modes:
//! `impls::aimed`; the ability language: `dsl::spell_slots`.)

use crate::cards::{CardDb, Types};
use crate::engine::removal::apply_removal;
use crate::engine::values::{epow, may_target, may_target_player, mv_of, ptypes, pval};
use crate::engine::zones::max_by;
use crate::flow::Res;
use crate::hooks::Registry;
use crate::human::{Target, choices, legal};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};

/// one slot's choice: a permanent, a player, or neither
pub(crate) type Pick = (Option<PermId>, Option<PlayerId>);
pub(crate) const NONE: Pick = (None, None);

/// the AI's choice for a card: its modes (none: the card has no modes) and its targets, in the slots' order. A choice
/// the caller already made (card code that aimed the spell) is read from `ctx`
type Ai = fn(&Game, PlayerId, CardId, &Ctx) -> (Vec<usize>, Vec<Pick>);

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Any,
    Player,
    Creature,
    OwnCreature,
    OwnWalker,
    /// "you don't control" / "an opponent controls"
    TheirCreature,
    TheirCreatureOrWalker,
    CreatureOrWalker,
    Artifact,
    Enchantment,
    Land,
    Walker,
    ArtifactOrCreature,
    ArtifactOrEnchantment,
    /// "for each opponent, ... that player controls": one of each
    OneOfEachTheirs,
    OwnArtifactCreatureOrLand,
    Permanent,
    Nonland,
    /// a nonland permanent with mana value 2 or less
    SmallNonland,
    /// a creature with power 2 or less
    SmallCreature,
}

/// how many targets a part of the card takes
#[derive(Clone, Copy)]
enum N {
    Fixed(usize),
    X,
    /// one, and one more for each kick
    Kicks,
    Opponents,
    /// "any number of"
    AnyNumber,
}

/// one instance of the word "target" (CR 601.2c: its targets differ from each other; two instances may share one)
#[derive(Clone, Copy)]
struct Part {
    want: Want,
    n: N,
    /// how many of them must be chosen ("up to": fewer than n)
    min: usize,
}

const ALL: usize = usize::MAX;

const fn one(want: Want) -> Part {
    Part { want, n: N::Fixed(1), min: ALL }
}

const fn up_to(want: Want, k: usize) -> Part {
    Part { want, n: N::Fixed(k), min: 0 }
}

const fn exactly(want: Want, n: N) -> Part {
    Part { want, n, min: ALL }
}

const fn any_of(want: Want, n: N) -> Part {
    Part { want, n, min: 0 }
}

struct Card {
    name: &'static str,
    /// each mode's label and targets; a card with no modes has one, unlabelled
    modes: &'static [(&'static str, &'static [Part])],
    /// the fewest and most modes chosen (0, 0: the card has none)
    choose: (usize, usize),
    ai: Ai,
    /// it matters by what it is aimed at (`aimed_at`)
    aimed: bool,
}

const fn plain(name: &'static str, parts: &'static [(&'static str, &'static [Part])], ai: Ai) -> Card {
    Card { name, modes: parts, choose: (0, 0), ai, aimed: false }
}

const fn modal(
    name: &'static str,
    modes: &'static [(&'static str, &'static [Part])],
    choose: (usize, usize),
    ai: Ai,
) -> Card {
    Card { name, modes, choose, ai, aimed: false }
}

/// a bite or a charm: see `aimed_at`
const fn aimed(mut card: Card) -> Card {
    card.aimed = true;
    card
}

const BITE: &[(&str, &[Part])] = &[("", &[one(Want::OwnCreature), one(Want::TheirCreatureOrWalker)])];
const BITE_CREATURE: &[(&str, &[Part])] = &[("", &[one(Want::OwnCreature), one(Want::TheirCreature)])];
const BITE_UP_TO: &[(&str, &[Part])] = &[("", &[one(Want::OwnCreature), up_to(Want::TheirCreature, 1)])];
const COMPEL: &[(&str, &[Part])] = &[
    (
        "a creature you control deals damage equal to its power",
        &[one(Want::OwnCreature), one(Want::TheirCreatureOrWalker)],
    ),
    (
        "a planeswalker you control deals damage equal to its loyalty",
        &[one(Want::OwnWalker), one(Want::TheirCreatureOrWalker)],
    ),
];
const OWN_CREATURE: &[(&str, &[Part])] = &[("", &[one(Want::OwnCreature)])];
const ONE_PLAYER: &[(&str, &[Part])] = &[("", &[one(Want::Player)])];
const CASUALTIES: &[(&str, &[Part])] = &[
    ("destroy target artifact", &[one(Want::Artifact)]),
    ("destroy target creature", &[one(Want::Creature)]),
    ("destroy target enchantment", &[one(Want::Enchantment)]),
    ("destroy target land", &[one(Want::Land)]),
    ("destroy target planeswalker", &[one(Want::Walker)]),
];
const DECIMATE: &[(&str, &[Part])] =
    &[("", &[one(Want::Artifact), one(Want::Creature), one(Want::Enchantment), one(Want::Land)])];
const GOLGARI: &[(&str, &[Part])] = &[
    ("all creatures get -1/-1", &[]),
    ("destroy target enchantment", &[one(Want::Enchantment)]),
    ("regenerate each creature you control", &[]),
];
const PRISMARI: &[(&str, &[Part])] = &[
    ("surveil 2, then draw a card", &[]),
    ("1 damage to each of one or two targets", &[Part { want: Want::Any, n: N::Fixed(2), min: 1 }]),
    ("return target nonland permanent to its owner's hand", &[one(Want::Nonland)]),
];
const SILVERQUILL: &[(&str, &[Part])] = &[
    ("two +1/+1 counters on target creature", &[one(Want::Creature)]),
    ("exile target creature with power 2 or less", &[one(Want::SmallCreature)]),
    ("each opponent loses 3 life and you gain 3 life", &[]),
];
const WITHERBLOOM: &[(&str, &[Part])] = &[
    ("you may sacrifice a permanent; if you do, draw two cards", &[]),
    ("you gain 5 life", &[]),
    ("destroy target nonland permanent with mana value 2 or less", &[one(Want::SmallNonland)]),
];
const HELIOD: &[(&str, &[Part])] = &[
    ("destroy X target artifacts and/or enchantments", &[exactly(Want::ArtifactOrEnchantment, N::X)]),
    ("target player gains twice X life", &[one(Want::Player)]),
];
/// Mystic Confluence's targets (its modes are asked by `human::confluence`; only the returns have one)
const CONFLUENCE: &[(&str, &[Part])] = &[
    ("counter target spell unless its controller pays {3}", &[]),
    ("return target creature to its owner's hand", &[one(Want::Creature)]),
    ("draw a card", &[]),
];

static CARDS: &[Card] = &[
    plain("Baral's Expertise", &[("", &[up_to(Want::ArtifactOrCreature, 3)])], crate::impls::t0_stella::baral_picks),
    aimed(plain("Bite Down", BITE, crate::impls::bites::picks)),
    aimed(plain("Hard-Hitting Question", BITE, crate::impls::bites::picks)),
    aimed(modal("Compel Brutality", COMPEL, (1, 1), crate::impls::bites::picks)),
    aimed(plain("Diplomatic Relations", BITE_CREATURE, crate::impls::bites::picks)),
    aimed(plain("Knockout Maneuver", BITE_CREATURE, crate::impls::bites::picks)),
    aimed(plain("Chelonian Tackle", BITE_UP_TO, crate::impls::bites::picks)),
    aimed(plain("Burrog Barrage", BITE_UP_TO, crate::impls::bites::picks)),
    plain("Infectious Bite", BITE_CREATURE, crate::impls::t3_atraxa::infectious_picks),
    modal("Casualties of War", CASUALTIES, (1, 5), crate::impls::fixes::casualties_picks),
    plain("Decimate", DECIMATE, crate::impls::fixes::decimate_picks),
    plain("Chandra's Ignition", OWN_CREATURE, host_picks),
    plain("Nibelheim Aflame", OWN_CREATURE, host_picks),
    plain("River's Rebuke", ONE_PLAYER, rebuke_picks),
    plain("Settle the Wreckage", ONE_PLAYER, settle_picks),
    plain("Comet Storm", &[("", &[exactly(Want::Any, N::Kicks)])], crate::impls::threats::comet_picks),
    plain("Crackle with Power", &[("", &[any_of(Want::Any, N::X)])], crate::engine::cast::crackle_picks),
    plain("Curse of the Swine", &[("", &[exactly(Want::Creature, N::X)])], crate::impls::t0_stella::swine_picks),
    plain("Dismantling Wave", &[("", &[any_of(Want::OneOfEachTheirs, N::Opponents)])], wave_picks),
    plain("Rabid Attack", &[("", &[any_of(Want::OwnCreature, N::AnyNumber)])], crate::impls::sephfs_cards::rabid_picks),
    plain("Eerie Interlude", &[("", &[any_of(Want::OwnCreature, N::AnyNumber)])], crate::impls::galadriel::eerie_picks),
    plain("Repel the Darkness", &[("", &[up_to(Want::Creature, 2)])], crate::impls::bulk_white::repel_picks),
    plain("Hidden Strings", &[("", &[exactly(Want::Permanent, N::Fixed(2))])], crate::impls::t6_blue::strings_picks),
    plain(
        "Ghostly Flicker",
        &[("", &[exactly(Want::OwnArtifactCreatureOrLand, N::Fixed(2))])],
        crate::impls::t12_brago_meren::flicker_spell_picks,
    ),
    plain(
        "Shatterskull Smashing // Shatterskull, the Hammer Pass",
        &[("", &[up_to(Want::CreatureOrWalker, 2)])],
        crate::impls::t6_lands::smash_picks,
    ),
    plain("Shatterskull Smashing", &[("", &[up_to(Want::CreatureOrWalker, 2)])], crate::impls::t6_lands::smash_picks),
    modal("Golgari Charm", GOLGARI, (1, 1), crate::impls::partials::golgari_picks),
    modal("Prismari Charm", PRISMARI, (1, 1), crate::impls::mine::prismari_picks),
    aimed(modal("Silverquill Charm", SILVERQUILL, (1, 1), crate::impls::tymna_cards::silverquill_picks)),
    aimed(modal("Witherbloom Charm", WITHERBLOOM, (1, 1), crate::impls::tymna_cards::witherbloom_picks)),
    modal("Heliod's Intervention", HELIOD, (1, 1), crate::impls::t45_heliod_zur::intervention_picks),
    modal("Mystic Confluence", CONFLUENCE, (3, 3), no_picks),
];

fn find(g: &Game, c: CardId) -> Option<&'static Card> {
    let name = &*g.db.get(c).name;
    CARDS.iter().find(|x| x.name == name)
}

/// is c one of these cards
pub fn has(g: &Game, c: CardId) -> bool {
    find(g, c).is_some()
}

fn no_picks(_g: &Game, _p: PlayerId, _c: CardId, _ctx: &Ctx) -> (Vec<usize>, Vec<Pick>) {
    (vec![], vec![])
}

/// Chandra's Ignition, Nibelheim Aflame: the creature named (`Ctx::host`), else the most powerful one
fn host_picks(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (Vec<usize>, Vec<Pick>) {
    let own = cands(g, p, c, Want::OwnCreature).into_iter().filter_map(|t| match t {
        Target::Perm(m) => Some(m),
        Target::Player(_) => None,
    });
    let own: Vec<PermId> = own.collect();
    let host = ctx.host.filter(|m| own.contains(m)).or_else(|| max_by(&own, |m| epow(g, m) as f64));
    (vec![], vec![(host, None)])
}

/// the opponent whose permanents (those `counts`) are worth the most
fn richest(g: &Game, p: PlayerId, c: CardId, counts: fn(&Game, PermId) -> bool) -> Option<PlayerId> {
    let cols = g.db.get(c).colors;
    let ok: Vec<PlayerId> = g.opps(p).filter(|&q| may_target_player(g, p, q, cols)).collect();
    let worth = |q: PlayerId| g.player(q).perms.iter().filter(|&&m| counts(g, m)).map(|&m| pval(g, m)).sum::<f64>();
    max_by(&ok, worth)
}

/// River's Rebuke: the player the wipe was valued against (`Ctx::victim`), else the richest opponent
fn rebuke_picks(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (Vec<usize>, Vec<Pick>) {
    (vec![], vec![(None, ctx.victim.or_else(|| richest(g, p, c, |_, _| true)))])
}

fn settle_picks(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (Vec<usize>, Vec<Pick>) {
    (vec![], vec![(None, ctx.victim.or_else(|| richest(g, p, c, |g, m| g.is_creature(m))))])
}

/// Dismantling Wave: each opponent's best artifact or enchantment (the one the removal was aimed at among them)
fn wave_picks(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (Vec<usize>, Vec<Pick>) {
    let all: Vec<PermId> = cands(g, p, c, Want::OneOfEachTheirs)
        .into_iter()
        .filter_map(|t| match t {
            Target::Perm(m) => Some(m),
            Target::Player(_) => None,
        })
        .collect();
    let picks = g.opps(p).map(|q| {
        let theirs: Vec<PermId> = all.iter().copied().filter(|&m| g.perm(m).owner == q).collect();
        let m = ctx.target.filter(|m| theirs.contains(m)).or_else(|| max_by(&theirs, |m| pval(g, m)));
        (m, None)
    });
    (vec![], picks.collect())
}

/// Settle the Wreckage: the attacking creatures of the player it targets are exiled, and that player may search for as
/// many basic lands, which enter tapped
fn settle_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(q) = ctx.victim.filter(|&q| g.player(q).alive) else { return Ok(intern("gy")) };
    let attacking: Vec<PermId> =
        g.player(q).perms.iter().copied().filter(|&m| g.is_creature(m) && g.in_combat.contains(&m)).collect();
    crate::engine::removal::apply_wipe(g, p, intern("settle"), Some(c), ctx)?;
    let n = attacking.into_iter().filter(|&m| !g.perm(m).on_bf).count() as u32;
    if n > 0 && !g.over && g.player(q).alive {
        crate::engine::zones::land_ramp(g, q, n, true)?; // one search, shuffled
    }
    Ok(intern("gy"))
}

/// Dismantling Wave: each of its targets is destroyed
fn wave_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let ms: Vec<PermId> = ctx.slots.iter().filter_map(|x| x.0).collect();
    let prev = g.destroyer.replace(p);
    g.batch += 1; // destroyed together
    let batch = g.cur_batch.replace(g.batch);
    let r = ms.into_iter().try_for_each(|m| match g.perm(m).on_bf {
        true => apply_removal(g, Some(p), m, "destroy", Some(c)),
        false => Ok(()),
    });
    g.cur_batch = batch;
    g.destroyer = prev;
    r?;
    Ok(intern("gy"))
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for (name, resolve) in
        [("Dismantling Wave", wave_resolve as crate::hooks::ResolveFn), ("Settle the Wreckage", settle_resolve)]
    {
        if db.id(name).is_some() {
            r.card(db, name)?.resolve = Some(resolve);
        }
    }
    Ok(())
}

/// does how much the spell matters go by what it is aimed at (`cast::spell_imp`): a bite or a charm with an opponent's
/// permanent among its targets. The others weigh as the cards they are (a sweep by what it sweeps)
pub(crate) fn aimed_at(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    let aimed = find(g, c).is_some_and(|x| x.aimed);
    aimed && ctx.face.is_none() && ctx.target.is_some_and(|t| g.perm(t).owner != p)
}

/// is c one of these with a target that is an artifact, not just any permanent
pub(crate) fn takes_artifacts(g: &Game, c: CardId) -> bool {
    find(g, c).is_some_and(|card| {
        let parts = card.modes.iter().flat_map(|m| m.1.iter());
        parts
            .into_iter()
            .any(|x| matches!(x.want, Want::Artifact | Want::ArtifactOrCreature | Want::ArtifactOrEnchantment))
    })
}

/// may some target of c be permanent m (true for a card that isn't one of these, or targets no permanent)
pub(crate) fn takes_some(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    let Some(card) = find(g, c) else { return true };
    let mut parts = card.modes.iter().flat_map(|x| x.1.iter()).filter(|x| x.want != Want::Player).peekable();
    parts.peek().is_none() || parts.any(|x| takes_perm(g, p, c, x.want, m))
}

/// may c be cast with no target at all: each of its targets is "up to" or "any number of" (CR 601.2c)
pub(crate) fn may_cast_none(g: &Game, c: CardId) -> bool {
    find(g, c).is_some_and(|card| card.modes.iter().flat_map(|m| m.1.iter()).all(|x| x.min == 0))
}

/// may be cast and yet not worth it: c does nothing but to its targets, and there is none (Baral's Expertise also casts
/// a spell, Repel the Darkness draws a card)
pub(crate) fn nothing_to_aim(g: &Game, p: PlayerId, c: CardId) -> bool {
    let Some(card) = find(g, c) else { return false };
    let mut parts = card.modes.iter().flat_map(|m| m.1.iter());
    let does_more = matches!(card.name, "Baral's Expertise" | "Repel the Darkness");
    may_cast_none(g, c) && !does_more && parts.all(|x| cands(g, p, c, x.want).is_empty())
}

// ------------------------------------------------------------------ what may be targeted
fn takes_perm(g: &Game, p: PlayerId, c: CardId, want: Want, m: PermId) -> bool {
    let x = g.perm(m);
    if !x.on_bf || x.phased || !may_target(g, p, g.db.get(c).colors, m) {
        return false;
    }
    let is = |t: Types| ptypes(g, m).has(t);
    let creature = g.is_creature(m);
    let walker = is(Types::PLANESWALKER) || x.loyalty.is_some();
    let land = is(Types::LAND);
    let (own, their) = (x.owner == p, x.owner != p);
    match want {
        Want::Any => creature || walker,
        Want::Player => false,
        Want::Creature => creature,
        Want::OwnCreature => creature && own,
        Want::OwnWalker => walker && own,
        Want::TheirCreature => creature && their,
        Want::TheirCreatureOrWalker => (creature || walker) && their,
        Want::CreatureOrWalker => creature || walker,
        Want::Artifact => is(Types::ARTIFACT),
        Want::Enchantment => is(Types::ENCHANTMENT),
        Want::Land => land,
        Want::Walker => walker,
        Want::ArtifactOrCreature => creature || is(Types::ARTIFACT),
        Want::ArtifactOrEnchantment => is(Types::ARTIFACT) || is(Types::ENCHANTMENT),
        Want::OneOfEachTheirs => their && (is(Types::ARTIFACT) || is(Types::ENCHANTMENT)),
        Want::OwnArtifactCreatureOrLand => own && (creature || land || is(Types::ARTIFACT)),
        Want::Permanent => true,
        Want::Nonland => !land,
        Want::SmallNonland => !land && mv_of(g, m) <= 2,
        Want::SmallCreature => creature && epow(g, m) <= 2,
    }
}

fn takes_player(g: &Game, p: PlayerId, c: CardId, want: Want, q: PlayerId) -> bool {
    matches!(want, Want::Any | Want::Player) && may_target_player(g, p, q, g.db.get(c).colors)
}

fn takes(g: &Game, p: PlayerId, c: CardId, want: Want, pick: Pick) -> bool {
    pick.0.is_some_and(|m| takes_perm(g, p, c, want, m)) || pick.1.is_some_and(|q| takes_player(g, p, c, want, q))
}

fn cands(g: &Game, p: PlayerId, c: CardId, want: Want) -> Vec<Target> {
    let perms = g.players.iter().filter(|q| q.alive);
    let perms = perms.flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied());
    let mut out: Vec<Target> = perms.filter(|&m| takes_perm(g, p, c, want, m)).map(Target::Perm).collect();
    let players = g.players.iter().map(|q| q.id).filter(|&q| takes_player(g, p, c, want, q));
    out.extend(players.map(Target::Player));
    out
}

// ------------------------------------------------------------------ the slots of one cast
#[derive(Clone, Copy)]
struct Slot {
    want: Want,
    required: bool,
    /// the instance of "target" it belongs to
    group: usize,
}

/// the slots of c cast with these modes, X and kicks. Once announced, a count the board set ("for each opponent",
/// "any number") is the number taken then
fn layout(g: &Game, p: PlayerId, c: CardId, card: &Card, ctx: &Ctx) -> Vec<Slot> {
    let modes: Vec<usize> = match card.choose {
        (0, _) => vec![0],
        _ => ctx.modes.clone().unwrap_or_default(),
    };
    let parts: Vec<Part> = modes.iter().filter_map(|&m| card.modes.get(m)).flat_map(|m| m.1.iter().copied()).collect();
    let fixed: usize = parts.iter().map(|x| if let N::Fixed(k) = x.n { k } else { 0 }).sum();
    let mut out = vec![];
    for (group, part) in parts.iter().enumerate() {
        let taken = ctx.announced.then(|| ctx.slots.len().saturating_sub(fixed));
        let n = match part.n {
            N::Fixed(k) => k,
            N::X => ctx.x.max(0) as usize,
            N::Kicks => 1 + ctx.kicks as usize,
            N::Opponents => taken.unwrap_or_else(|| g.opps(p).count()),
            N::AnyNumber => taken.unwrap_or_else(|| cands(g, p, c, part.want).len()),
        };
        // a damage divided among the targets gives each at least 1: no more targets than damage (CR 601.2d)
        let n = match card.name.starts_with("Shatterskull") {
            true => n.min(crate::impls::t6_lands::smash_damage(ctx.x.max(0)) as usize),
            false => n,
        };
        out.extend((0..n).map(|i| Slot { want: part.want, required: i < part.min, group }));
    }
    out
}

/// what slot i may take, the other slots as they are in `picks`
fn open_to(g: &Game, p: PlayerId, c: CardId, slots: &[Slot], picks: &[Pick], i: usize) -> Vec<Target> {
    let s = slots[i];
    let others = slots.iter().zip(picks).enumerate().filter(|&(j, (x, _))| j != i && x.group == s.group);
    let others: Vec<Pick> = others.map(|x| *x.1.1).collect();
    let mine = picks.get(i).and_then(|x| x.0).map(|m| g.perm(m).owner);
    let mut out = cands(g, p, c, s.want);
    out.retain(|&t| match t {
        Target::Perm(m) => {
            let taken = others.iter().any(|x| x.0 == Some(m));
            // "for each opponent": another of the same player's, or one of a player no other slot has
            let owner = g.perm(m).owner;
            let each = s.want != Want::OneOfEachTheirs
                || mine.is_none_or(|o| o == owner)
                    && !others.iter().any(|x| x.0.is_some_and(|y| g.perm(y).owner == owner));
            !taken && each
        }
        Target::Player(q) => !others.iter().any(|x| x.1 == Some(q)),
    });
    out
}

/// what slot i of this cast may be changed to (its own words, as at announcement)
pub(crate) fn may_take(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx, i: usize) -> Vec<Target> {
    let Some(card) = find(g, c) else { return vec![] };
    let slots = layout(g, p, c, card, ctx);
    if i >= slots.len() {
        return vec![];
    }
    open_to(g, p, c, &slots, &ctx.slots, i)
}

fn pick_of(t: Target) -> Pick {
    match t {
        Target::Perm(m) => (Some(m), None),
        Target::Player(q) => (None, Some(q)),
    }
}

/// record the targets on the cast, by slot and in the fields everything else reads: an opponent's permanent first
/// (what the spell is aimed at), each once
pub(crate) fn set(g: &Game, p: PlayerId, ctx: &mut Ctx, picks: Vec<Pick>) {
    let mut perms: Vec<PermId> = vec![];
    let mut faces: Vec<PlayerId> = vec![];
    for &(m, q) in &picks {
        perms.extend(m.filter(|m| !perms.contains(m)));
        faces.extend(q.filter(|q| !faces.contains(q)));
    }
    perms.sort_by_key(|&m| g.perm(m).owner == p); // stable
    ctx.target = (!perms.is_empty()).then(|| perms.remove(0));
    ctx.face = faces.first().copied();
    ctx.perms = perms;
    ctx.faces = faces.into_iter().skip(1).collect();
    ctx.slots = picks;
    ctx.announced = true;
}

/// the choices a caller recorded in the older fields, as picks: a person's questions (`human::specs`) and card code
/// that aimed the spell
fn named(card: &Card, ctx: &Ctx) -> Vec<Pick> {
    match card.name {
        "Chandra's Ignition" | "Nibelheim Aflame" if ctx.host.is_some() => return vec![(ctx.host, None)],
        "River's Rebuke" if ctx.victim.is_some() => return vec![(None, ctx.victim)],
        _ => {}
    }
    let perms = ctx.target.into_iter().chain(ctx.perms.iter().copied()).map(|m| (Some(m), None));
    perms.chain(ctx.face.into_iter().chain(ctx.faces.iter().copied()).map(|q| (None, Some(q)))).collect()
}

/// each pick in the first slot that takes it, in order
fn place(g: &Game, p: PlayerId, c: CardId, slots: &[Slot], picks: &[Pick]) -> Vec<Pick> {
    let mut out = vec![NONE; slots.len()];
    for &pick in picks {
        if pick == NONE {
            continue;
        }
        let free = (0..slots.len()).find(|&i| {
            out[i] == NONE
                && takes(g, p, c, slots[i].want, pick)
                && open_to(g, p, c, slots, &out, i).iter().any(|&t| pick_of(t) == pick)
        });
        if let Some(i) = free {
            out[i] = pick;
        }
    }
    out
}

/// the AI's modes and targets for c, written on the cast; a target that must be chosen and that it has no use for is
/// still chosen (an opponent's best first)
fn ai_announce(g: &Game, p: PlayerId, c: CardId, card: &Card, ctx: &mut Ctx) {
    // (a target its caster already named is kept, ward or no ward: it goes to the first slot that takes it)
    let chosen = named(card, ctx);
    let (modes, picks) = (card.ai)(g, p, c, ctx);
    if card.choose.0 > 0 {
        ctx.modes = Some(modes);
    }
    let slots = layout(g, p, c, card, ctx);
    // (one unpaid ward counters all of it, CR 702.21a: none is named that p can't pay on top of those before it,
    // `ward::pays_all`, unless a slot can be filled by nothing else)
    let pays =
        |kept: &[PermId], m: PermId| kept.contains(&m) || crate::engine::ward::pays_all(g, p, &[kept, &[m]].concat());
    let mut kept: Vec<PermId> = chosen.iter().filter_map(|x| x.0).collect();
    let mut all = chosen.clone();
    all.extend(picks.into_iter().filter(|x| !chosen.contains(x)).filter(|&(m, _)| {
        m.is_none_or(|m| {
            let ok = pays(&kept, m);
            kept.extend(ok.then_some(m));
            ok
        })
    }));
    let picks = all;
    let mut out = place(g, p, c, &slots, &picks);
    for i in 0..slots.len() {
        if out[i] != NONE || !slots[i].required {
            continue;
        }
        let mut tg = open_to(g, p, c, &slots, &out, i);
        let named: Vec<PermId> = out.iter().filter_map(|x| x.0).collect();
        let affordable =
            |t: &Target| matches!(*t, Target::Perm(m) if pays(&named, m)) || matches!(t, Target::Player(_));
        if tg.iter().any(affordable) {
            tg.retain(affordable);
        }
        let theirs = |t: Target| match t {
            Target::Perm(m) => (if g.perm(m).owner == p { -1000.0 } else { 1000.0 }) + pval(g, m),
            Target::Player(q) => {
                if q == p {
                    -2000.0
                } else {
                    500.0
                }
            }
        };
        if let Some(t) = max_by(&(0..tg.len()).collect::<Vec<_>>(), |k| theirs(tg[k])) {
            out[i] = pick_of(tg[t]);
        }
    }
    host_fields(card, ctx, &out);
    set(g, p, ctx, out);
    if card.name.starts_with("Shatterskull") {
        crate::impls::t6_lands::divide(g, ctx);
    }
}

/// the older fields card code reads, from the slots: the biter or the creature that does the work (`host`), the
/// player a sweep is of (`victim`)
fn host_fields(card: &Card, ctx: &mut Ctx, picks: &[Pick]) {
    let first = picks.first().copied().unwrap_or_default();
    match card.name {
        "River's Rebuke" | "Settle the Wreckage" => ctx.victim = first.1,
        "Chandra's Ignition" | "Nibelheim Aflame" => ctx.host = first.0,
        _ => {}
    }
}

// ------------------------------------------------------------------ a person's choices
/// the modes c may be cast with: those whose required targets exist
fn open_modes(g: &Game, p: PlayerId, c: CardId, card: &Card) -> Vec<usize> {
    let open = |part: &Part| match part.n {
        N::Fixed(_) => part.min == 0 || !cands(g, p, c, part.want).is_empty(),
        _ => true, // X = 0 takes none
    };
    (0..card.modes.len()).filter(|&i| card.modes[i].1.iter().all(open)).collect()
}

/// why p can't cast c: a target it must have doesn't exist (CR 601.2c)
pub(crate) fn cant_cast(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let card = find(g, c)?;
    let open = open_modes(g, p, c, card);
    let ok = if card.choose.0 > 0 {
        !open.is_empty()
    } else {
        // as many different ones as must differ
        card.modes[0].1.iter().all(|part| match part.n {
            N::Fixed(k) => cands(g, p, c, part.want).len() >= part.min.min(k),
            _ => true,
        })
    };
    (!ok).then(|| format!("{} has no legal target right now.", g.db.get(c).name))
}

/// why p can't cast c, whoever carries it out: it has no target it must have (CR 601.2c), card code's or a card to
/// return from the graveyard
pub(crate) fn lacks_target(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    if let Some(why) = cant_cast(g, p, c) {
        return Some(why);
    }
    let name = &*g.db.get(c).name;
    // (Pull from the Grave returns "up to two")
    let none = name != "Pull from the Grave" && crate::dsl::regrow_cands(g, p, c).is_some_and(|cs| cs.is_empty());
    none.then(|| format!("{name} has no legal target right now."))
}

/// the most X may be, where X is a number of targets that must be chosen
pub(crate) fn x_cap(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Option<u32> {
    let card = find(g, c)?;
    let modes = match card.choose {
        (0, _) => vec![0],
        _ => ctx.modes.clone()?,
    };
    let parts = modes.iter().flat_map(|&m| card.modes[m].1.iter());
    let x = parts.filter(|x| matches!(x.n, N::X) && x.min == ALL);
    x.map(|x| cands(g, p, c, x.want).len() as u32).min()
}

/// are targets chosen only once X is known (or, for Shatterskull Smashing, the damage divided among them)
pub(crate) fn needs_x(g: &Game, c: CardId) -> bool {
    find(g, c).is_some_and(|card| {
        card.name.starts_with("Shatterskull")
            || card.modes.iter().any(|m| m.1.iter().any(|x| matches!(x.n, N::X | N::Kicks)))
    })
}

/// the person chooses c's modes (CR 601.2b). `cancel`: before anything is paid, so they may back out. False: they did
pub(crate) fn ask_modes(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx, cancel: bool) -> Res<bool> {
    let Some(card) = find(g, c) else { return Ok(true) };
    let (min, max) = card.choose;
    if min == 0 || ctx.modes.is_some() {
        return Ok(true);
    }
    let name = g.db.get(c).name.to_string();
    let mut left = open_modes(g, p, c, card);
    let mut picked = vec![];
    while picked.len() < max && !left.is_empty() {
        let labels: Vec<String> = left.iter().map(|&i| card.modes[i].0.to_string()).collect();
        let prompt = if max == 1 {
            format!("{name}: choose one")
        } else {
            format!("{name}: choose a mode ({} of up to {max})", picked.len() + 1)
        };
        let done = if picked.len() >= min { Some("done") } else { cancel.then_some("cancel") };
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, done, None)? else {
            if picked.len() >= min {
                break;
            }
            return Ok(false);
        };
        picked.push(left.remove(k));
    }
    picked.sort_unstable(); // (carried out in the printed order)
    ctx.modes = Some(picked);
    Ok(true)
}

fn prompt(name: &str, ctx: &Ctx, i: usize, n: usize) -> (String, &'static str) {
    match name {
        "Crackle with Power" => {
            let x = ctx.x;
            let pr = format!("{name}: {} damage to which target? ({} of up to {x})", 5 * x, i + 1);
            (pr, "no more targets")
        }
        "Prismari Charm" if ctx.modes.as_deref() == Some(&[1]) => match i {
            0 => (format!("{name}: 1 damage to which target?"), "no target"),
            _ => (format!("{name}: a second target?"), "no second target"),
        },
        _ if n > 1 => (format!("{name}: choose a target ({} of {n})", i + 1), "no target"),
        _ => (format!("{name}: choose a target"), "no target"),
    }
}

/// the person chooses c's targets (CR 601.2c) for the slots the cast has none for yet. False: they backed out
pub(crate) fn ask_targets(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx, cancel: bool) -> Res<bool> {
    let Some(card) = find(g, c) else { return Ok(true) };
    let slots = layout(g, p, c, card, ctx);
    let mut picks = place(g, p, c, &slots, &named(card, ctx));
    let name = g.db.get(c).name.to_string();
    let mut stopped = None; // the instance of "target" the person wants no more of
    for i in 0..slots.len() {
        if picks[i] != NONE || stopped == Some(slots[i].group) {
            continue;
        }
        let tg = open_to(g, p, c, &slots, &picks, i);
        if tg.is_empty() {
            continue;
        }
        let mut labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
        let (pr, none) = prompt(&name, ctx, i, slots.len());
        if !slots[i].required {
            labels.push(none.to_string());
        }
        let Some(k) = choices::choose(g, p, "target", &pr, &labels, cancel.then_some("cancel"), None)? else {
            return Ok(false);
        };
        match tg.get(k) {
            Some(&t) => picks[i] = pick_of(t),
            // (one of each opponent: the next slot is the next player's)
            None if slots[i].want != Want::OneOfEachTheirs => stopped = Some(slots[i].group),
            None => {}
        }
    }
    host_fields(card, ctx, &picks);
    set(g, p, ctx, picks);
    if card.name.starts_with("Shatterskull") {
        crate::impls::t6_lands::ask_division(g, p, ctx)?;
    }
    Ok(true)
}

/// CR 601.2b-c as c is cast: its modes and targets go on the cast, a person's asked and the AI's chosen. False: c is
/// not one of these cards
pub(crate) fn announce(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res<bool> {
    let Some(card) = find(g, c).filter(|x| !elsewhere(x, ctx)) else { return Ok(false) };
    if ctx.announced {
        return Ok(true);
    }
    if crate::human::is_human(g, p) {
        ask_modes(g, p, c, ctx, false)?;
        ask_targets(g, p, c, ctx, false)?;
    } else {
        ai_announce(g, p, c, card, ctx);
    }
    Ok(true)
}

/// does the mode `modes` of the modal spell `name` do its target good? (all the other targeted modes harm theirs)
fn helps(name: &str, modes: Option<&[usize]>) -> bool {
    matches!((name, modes), ("Silverquill Charm", Some([0])) | ("Heliod's Intervention", Some([1])))
}

/// "you may choose new targets for the copy" (CR 707.10c), the AI's: each target it has may become the AI's pick for
/// that slot; a slot the spell left empty stays empty, so a copy never has more targets than the spell. Also the new
/// controller's choice of a spell that changes hands
pub(crate) fn copy_ai(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> bool {
    let Some(card) = find(g, c) else { return false };
    if !ctx.announced {
        ai_announce(g, p, c, card, ctx);
        return true;
    }
    // (the modes, X and kicks are the spell's)
    let mut fresh = Ctx { modes: ctx.modes.clone(), x: ctx.x, kicks: ctx.kicks, ..Ctx::default() };
    ai_announce(g, p, c, card, &mut fresh);
    let slots = layout(g, p, c, card, ctx);
    let mut picks = ctx.slots.clone();
    picks.resize(slots.len(), NONE);
    if fresh.modes == ctx.modes {
        for i in 0..slots.len() {
            let new = fresh.slots.get(i).copied().unwrap_or(NONE);
            if picks[i] != NONE && new != NONE && open_to(g, p, c, &slots, &picks, i).iter().any(|&t| pick_of(t) == new)
            {
                picks[i] = new;
            }
        }
    }
    // other modes than the spell's: nothing above fits it, so under a mode that harms its target, one of p's own goes to
    // an opponent's if one will do
    if fresh.modes != ctx.modes && !helps(card.name, ctx.modes.as_deref()) {
        for i in 0..slots.len() {
            let own = match picks[i] {
                (Some(m), _) => g.player(p).perms.contains(&m),
                (_, q) => q == Some(p),
            };
            if !own {
                continue;
            }
            let theirs = open_to(g, p, c, &slots, &picks, i).into_iter().filter_map(|t| match t {
                Target::Perm(m) => (!g.player(p).perms.contains(&m)).then(|| (pick_of(t), pval(g, m))),
                Target::Player(q) => (q != p).then(|| (pick_of(t), 0.0)),
            });
            if let Some((best, _)) = theirs.max_by(|a, b| a.1.total_cmp(&b.1)) {
                picks[i] = best;
            }
        }
    }
    host_fields(card, ctx, &picks);
    set(g, p, ctx, picks);
    true
}

/// slot i of the cast now holds `to` (a redirect, CR 115.7): the fields card code reads follow the slots
pub(crate) fn change_slot(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx, i: usize, to: Pick) -> bool {
    let Some(card) = find(g, c) else { return false };
    let mut picks = ctx.slots.clone();
    let Some(slot) = picks.get_mut(i) else { return false };
    *slot = to;
    host_fields(card, ctx, &picks);
    set(g, p, ctx, picks);
    true
}

/// ... a person's: each target kept or changed on its own
pub(crate) fn copy_person(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res<bool> {
    let Some(card) = find(g, c) else { return Ok(false) };
    if !ctx.announced && ctx.slots.iter().all(|&x| x == NONE) {
        // (of a spell put on the stack with nothing chosen: chosen now)
        ask_modes(g, p, c, ctx, false)?;
        return ask_targets_again(g, p, c, ctx).map(|()| true);
    }
    let slots = layout(g, p, c, card, ctx);
    let mut picks = ctx.slots.clone();
    picks.resize(slots.len(), NONE);
    let name = g.db.get(c).name.to_string();
    for i in 0..slots.len() {
        let old = picks[i].0.map(Target::Perm).or(picks[i].1.map(Target::Player));
        let Some(old) = old else { continue };
        let tg = open_to(g, p, c, &slots, &picks, i);
        let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
        let keep = format!("keep the same target ({})", legal::describe_target(g, p, old));
        let pr = format!("The copy of {name}: choose target {}", i + 1);
        if let Some(k) = choices::choose(g, p, "target", &pr, &labels, Some(&keep), None)? {
            picks[i] = pick_of(tg[k]);
        }
    }
    host_fields(card, ctx, &picks);
    set(g, p, ctx, picks);
    Ok(true)
}

fn ask_targets_again(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    let Some(card) = find(g, c) else { return Ok(()) };
    let slots = layout(g, p, c, card, ctx);
    let mut picks = vec![NONE; slots.len()];
    let name = g.db.get(c).name.to_string();
    for i in 0..slots.len() {
        let tg = open_to(g, p, c, &slots, &picks, i);
        if tg.is_empty() {
            continue;
        }
        let mut labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
        let (pr, none) = prompt(&name, ctx, i, slots.len());
        if !slots[i].required {
            labels.push(none.to_string());
        }
        if let Some(k) = choices::choose(g, p, "target", &pr, &labels, None, None)?
            && let Some(&t) = tg.get(k)
        {
            picks[i] = pick_of(t);
        }
    }
    host_fields(card, ctx, &picks);
    set(g, p, ctx, picks);
    Ok(())
}

/// a Mystic Confluence whose modes `human::confluence` did not choose: the AI's, cast as a soft counter or to draw
fn elsewhere(card: &Card, ctx: &Ctx) -> bool {
    card.name == "Mystic Confluence" && ctx.modes.is_none()
}

// ------------------------------------------------------------------ as it resolves
/// every target it has is illegal now: it does nothing (CR 608.2b)
pub(crate) fn all_lost(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    let Some(card) = find(g, c) else { return false };
    if ctx.slots.iter().all(|&x| x == NONE) {
        return false; // (a counterspell with no permanent targets checks its spell as it resolves)
    }
    // with a spell among its targets, it does nothing only when that one is gone too
    if ctx.counter.is_some_and(|t| g.stack.iter().any(|x| x.id == t && !x.countered)) {
        return false;
    }
    let slots = layout(g, p, c, card, ctx);
    !slots.iter().zip(&ctx.slots).any(|(s, &pick)| takes(g, p, c, s.want, pick))
}

/// the cast as its card code reads it: the illegal targets blank in their slots. A sweep keeps none in the target
/// fields (it is not removal aimed at them). None: not one of these cards
pub(crate) fn resolving(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Option<Ctx>> {
    let Some(card) = find(g, c).filter(|x| !elsewhere(x, ctx)) else { return Ok(None) };
    let mut ctx = ctx.clone();
    if !ctx.announced {
        announce(g, p, c, &mut ctx)?; // (put on the stack by a path that announced nothing: chosen now)
    }
    let slots = layout(g, p, c, card, &ctx);
    let mut picks = ctx.slots.clone();
    picks.resize(slots.len(), NONE);
    for (s, pick) in slots.iter().zip(&mut picks) {
        if !takes(g, p, c, s.want, *pick) {
            *pick = NONE;
        }
    }
    host_fields(card, &mut ctx, &picks);
    set(g, p, &mut ctx, picks);
    if g.db.get(c).tags.has(crate::tag::Tag::Wipe) {
        (ctx.target, ctx.face) = (None, None);
        (ctx.perms, ctx.faces) = (vec![], vec![]);
    }
    Ok(Some(ctx))
}
