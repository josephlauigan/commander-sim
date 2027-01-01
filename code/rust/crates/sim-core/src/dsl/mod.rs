//! The card ability language's interpreter (Python's `cards/dsl.py`): compiled abilities (`model.rs`) run by the
//! engine. Hand-tagged cards keep the engine's own code; both kinds play together in one game.
//!
//!   - `fire`: triggered abilities (enters, dies, attacks, cast, draw, upkeep ...), put on the stack as known triggers
//!   - `resolve_spell`: instants and sorceries
//!   - `pt`, `has_kw`, `protection`, `cost_delta`, `no_lifegain`: static abilities (the token and counter doublers are
//!     read by `engine::repl`)
//!   - `ability_options`: activated, loyalty and equip abilities as choices for the AI
//!   - `card_value`, `value_of`: how much the AI wants to cast a card it has no hand-written priority for

pub mod model;

use crate::ai::hand_key; // --- phase4-hand-off
use crate::cards::{Colors, Types};
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{can_pay, pay, total_mana};
use crate::engine::pool::Kind;
use crate::engine::removal::apply_removal;
use crate::engine::repl::{self, Ctr, On, Path};
use crate::engine::reserve::{self, Held};
use crate::engine::values::{colors_of, epow, etgh, has, has_type, protected_from, pval, threat, untargetable};
use crate::engine::zones::{self, Enter, Tokens, max_by, min_by};
use crate::flow::Res;
use crate::hooks::{TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};
use crate::tag::Tag;
use model::{Ability, Effect, Filter, Num, Sel, To};
use std::sync::Arc;

pub const MAX_DEPTH: u32 = 6;

/// What an effect knows about why it's happening (Python's ctx dict for the interpreter).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DslCtx {
    /// X (Python's default: 3)
    pub x: i32,
    /// a target chosen as the spell was cast
    pub target: Option<PermId>,
    /// the ability's targets and modes were chosen as it went on the stack (CR 601.2c, 603.3c): none is chosen anew as
    /// it resolves, and one no longer legal is not replaced (CR 608.2b)
    pub locked: bool,
    /// the modes chosen as it was cast (`Ctx::modes`) or as it went on the stack
    pub modes: Option<Vec<usize>>,
    /// a spell with several targets: each with the one taken for it
    pub slots: Vec<(Slot, Option<PermId>, Option<PlayerId>)>,
    /// practice mode: the target a person picked for an earlier effect of this ability, with its selection. A later
    /// effect with the same selection ("Target creature you control gets +2/+2 and gains hexproof", which compiles to
    /// two effects) reuses it instead of asking again; the AI already picks the same creature both times
    pub picked: std::cell::RefCell<Vec<(Sel, Option<crate::human::Target>)>>,
    /// a player target a person chose as the spell was cast (practice mode: Glimpse the Unthinkable)
    pub face: Option<PlayerId>,
    /// a card target chosen as the spell was cast (practice mode: Raise Dead), from `Ctx::cards`
    pub card_target: Option<CardId>,
    /// a loyalty ability's target in a graveyard, with its owner, chosen as it was activated
    pub aimed_card: Option<(CardId, PlayerId)>,
    /// the last target's power, toughness and mana value as it was hit
    pub snapshot: Option<(i32, i32, u32)>,
    pub target_owner: Option<PlayerId>,
    /// the permanent and player the trigger is about
    pub event_perm: Option<PermId>,
    pub event_player: Option<PlayerId>,
    /// the spell a cast trigger is about
    pub spell: Option<CardId>,
    /// life opponents lost to this ability so far
    pub lost: i32,
    /// permanents this ability destroyed so far ("for each creature destroyed this way")
    pub destroyed: i32,
    /// the mana value of the permanent sacrificed to pay for this ability
    pub sacrificed_mv: i32,
    /// `x` is the stand-in 3 (no X was chosen): reading it as "X" is counted in `x_fallbacks`
    pub x_default: bool,
    /// the spell has {X} in its cost, so `x` is the X paid and 0 stays 0 (CR 107.3b); otherwise a bare "X" amount reads at
    /// least 1, as it always has
    pub x_paid: bool,
    /// an attack trigger: attacking tokens it makes join the attack
    pub attack: bool,
    /// --- Tiers 1/2 (isshin): an attack trigger: the creatures attacking as it triggered (0 outside one)
    pub atk_count: i32,
}

impl DslCtx {
    pub fn base() -> DslCtx {
        DslCtx { x: 3, x_default: true, ..DslCtx::default() }
    }
}

thread_local! {
    /// how many times a compiled "X" amount was read without any X chosen, so it ran as the stand-in 3 (this thread)
    static X_FALLBACKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// the mana value of the permanent the last paid ability cost sacrificed (0 if none): `activate` hands it to the ability
    static LAST_SAC_MV: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    /// the X the last paid ability cost with an {X} chose (0 if none): `activate` hands it to the effects
    static LAST_X: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// Reads and clears this thread's count of "X" amounts that ran as the stand-in 3. Cardgen's audit flags the cards
/// that can do it (a bare "X" amount on a card with no {X}); tests over whole games assert it stays zero.
pub fn x_fallbacks() -> u32 {
    X_FALLBACKS.with(|c| c.replace(0))
}

pub fn active(g: &Game) -> bool {
    g.dsl_on
}

fn abilities(g: &Game, c: CardId) -> Arc<[Ability]> {
    g.db.get(c).abilities.clone()
}

/// Phase 3 (one arena): q's lands whose compiled abilities work, as ability sources after q's other permanents
/// (`player.perms` first, so everything that ran before keeps its order). Blood Moon: a nonbasic land that is a plain
/// Mountain has no abilities of its own; nor has a card played as its land face (`DataKey::LandFace`: the compiled
/// abilities are the front face's).
pub fn land_sources(g: &Game, q: PlayerId) -> impl Iterator<Item = PermId> + '_ {
    g.player(q).lands.iter().copied().filter(move |&l| {
        let d = g.db.get(g.perm(l).card());
        land_live(d)
            && g.perm(l).on_bf
            && !crate::engine::mana::moon_land(g, l)
            && !g.perm(l).data.truthy(crate::state::DataKey::LandFace)
    })
}

/// Does land card c have a compiled ability that does something (not only a note)? Such a land turns the ability
/// language on as it enters (`Game::add_land`), as a permanent with abilities does (`zones::enter`).
pub fn land_live(d: &crate::cards::CardDef) -> bool {
    d.abilities.iter().any(|a| !matches!(a, Ability::Static { kind, .. } if kind == "note"))
}

/// A channel ability ("discard this card"), compiled as an activated ability with a discard cost and no {T}: it is
/// used from the hand (card code `hand_options`: Boseiju, Otawara), never from the battlefield.
fn channel(cost: &model::Cost) -> bool {
    cost.discard.is_some() && cost.tap != Some(true)
}

// ------------------------------------------------------------------ numbers, filters, players
pub fn num(g: &Game, p: PlayerId, n: Option<&Num>, ctx: &DslCtx, src: Option<PermId>) -> i32 {
    let name = match n {
        None => return 1,
        Some(Num::Int(k)) => return *k,
        Some(Num::Name(s)) => s.as_str(),
    };
    let pl = g.player(p);
    match name {
        "X" => {
            if ctx.x_default {
                X_FALLBACKS.with(|c| c.set(c.get() + 1));
            }
            if ctx.x_paid { ctx.x } else { ctx.x.max(1) }
        }
        "creatures_died_this_turn" => {
            (g.died_count.0 == Some(g.turn_stamp())).then_some(g.died_count.1 as i32).unwrap_or(0)
        }
        "destroyed_this_way" => ctx.destroyed,
        // --- Tiers 1/2 (isshin): "the number of (other) attacking creatures" (Mishra, Claimed by Gix; Commissar
        // Severina Raine): the attack the trigger saw, else the creatures in combat now
        "attacking_creatures" | "other_attacking_creatures" => {
            let n = if ctx.atk_count > 0 {
                ctx.atk_count
            } else {
                g.in_combat.iter().filter(|&&m| g.perm(m).on_bf).count() as i32 // every player's (Galadhrim Ambush)
            };
            // "other": the source itself attacks (its own attack trigger)
            let me = name == "other_attacking_creatures"
                && src.is_some_and(|m| ctx.atk_count > 0 || g.in_combat.contains(&m));
            (n - me as i32).max(0)
        }
        "sacrificed_mv" => ctx.sacrificed_mv,
        "gy_instants_sorceries" => pl.gy.iter().filter(|&&c| g.db.get(c).instant || g.db.get(c).sorcery).count() as i32,
        // --- Tiers 1/2 (brago-meren): "each creature card in your graveyard" (Wight of the Reliquary)
        "gy_creatures" => pl.gy.iter().filter(|&&c| g.db.get(c).creature).count() as i32,
        "colors_among_permanents" => pl
            .perms
            .iter()
            .filter(|&&m| g.perm(m).on_bf && !g.perm(m).phased)
            .fold(Colors::NONE, |acc, &m| acc.union(colors_of(g, m)))
            .count() as i32,
        "creatures_you_control" => pl.perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() as i32,
        "cards_in_hand" => crate::engine::values::hand_count(g, p) as i32,
        "lands_you_control" => crate::impls::lands::count(g, p) as i32, // --- Tiers 1/2 (windgrace)
        "event_player_hand" => ctx.event_player.map_or(0, |q| crate::engine::values::hand_count(g, q) as i32), // that player's hand
        "opponents" => g.opps(p).count() as i32,
        "spells_this_turn" => pl.spells_this_turn as i32,
        "devotion_B" => pl
            .perms
            .iter()
            .filter_map(|&m| g.perm(m).cd)
            .filter(|&c| g.db.get(c).perm)
            .map(|c| g.db.get(c).devotion_to("B") as i32)
            .ssum()
            .min(10),
        "target_power" => ctx.snapshot.map_or(2, |s| s.0),
        "target_toughness" => ctx.snapshot.map_or(2, |s| s.1),
        "target_mv" => ctx.snapshot.map_or(2, |s| s.2 as i32),
        "last_lost" => ctx.lost,
        "event_spell_mv" => ctx.spell.map_or(2, |c| crate::engine::cast::spell_mv(g, c) as i32),
        "source_power" => src.map_or(2, |m| epow(g, m)),
        // --- Tiers 1/2 (lathril): "you gain life equal to its toughness" in an enters trigger (Wolverine Riders)
        "event_toughness" => ctx.event_perm.map_or(0, |m| etgh(g, m).max(0)),
        "event_power" => ctx.event_perm.map_or(0, |m| epow(g, m).max(0)),
        // --- Tiers 1/2 (tatyova-teysa): capped, so a doubling each landfall (Mossborn Hydra) never overflows
        "counters_on_self" => src.map_or(0, |m| g.perm(m).plus.clamp(0, 1_000_000)),
        // --- Tier 3 (marwyn): "each attacking Elf you control" (Dwynen): the creatures p attacked with this turn
        // (`combat::attack_triggers` records them) still on the battlefield
        s if s.starts_with("attacking_type:") => {
            let t = &s[15..];
            if pl.attacking != Some(g.turn_stamp()) {
                return 0;
            }
            let live = |m: PermId| g.perm(m).on_bf && g.perm(m).owner == p && has_type(g, m, t);
            pl.attackers.iter().filter(|&&m| live(m)).count() as i32
        }
        // --- Tiers 1/2 (lathril): "Elves you control plus the number of Elf cards in your graveyard" (Abomination)
        s if s.starts_with("type_you_gy:") => {
            let t = &s[12..];
            let bf = pl.perms.iter().filter(|&&m| !g.perm(m).phased && has_type(g, m, t)).count();
            let gy = pl.gy.iter().filter(|&&c| g.db.get(c).has_subtype(t) || g.db.get(c).has_kw("changeling")).count();
            (bf + gy) as i32
        }
        s if s.starts_with("type_you:") || s.starts_with("type_all:") => {
            let t = &s[9..];
            let qs: Vec<PlayerId> = if s.starts_with("type_you") {
                vec![p]
            } else {
                g.players.iter().filter(|q| q.alive).map(|q| q.id).collect()
            };
            qs.iter()
                .flat_map(|&q| g.player(q).perms.iter())
                .filter(|&&m| !g.perm(m).phased && has_type(g, m, t))
                .count() as i32
        }
        // --- Tiers 4/5 (krenko): "the number of Goblins that entered the battlefield under your control this turn"
        s if s.starts_with("type_entered_you:") => crate::impls::t45_krenko::entered_this_turn(g, p, &s[17..]),
        s if s.starts_with("target_") => 2,
        _ => 2,
    }
}

/// a land on the lands list (not a permanent listed with the others too)
fn in_lands_only(g: &Game, m: PermId) -> bool {
    let pl = g.player(g.perm(m).owner);
    pl.lands.contains(&m) && !pl.perms.contains(&m)
}

fn type_ok(g: &Game, m: PermId, t: &str) -> Option<bool> {
    let ty = g.perm(m).cd.map(|_| crate::engine::values::ptypes(g, m));
    let has_t = |x: Types| ty.is_some_and(|t| t.has(x));
    let cre = g.is_creature(m);
    Some(match t {
        "creature" => cre,
        "artifact" => has_t(Types::ARTIFACT),
        "enchantment" => has_t(Types::ENCHANTMENT),
        "planeswalker" => has_t(Types::PLANESWALKER),
        "land" => in_lands_only(g, m),
        "nonland" => !in_lands_only(g, m),
        "permanent" => true,
        "cp" => cre || has_t(Types::PLANESWALKER),
        "ac" => cre || has_t(Types::ARTIFACT),
        "acp" => cre || has_t(Types::ARTIFACT) || has_t(Types::PLANESWALKER),
        "ce" => cre || has_t(Types::ENCHANTMENT),
        "ae" => has_t(Types::ARTIFACT) || has_t(Types::ENCHANTMENT),
        "cae" => cre || has_t(Types::ARTIFACT) || has_t(Types::ENCHANTMENT),
        "cep" => cre || has_t(Types::ENCHANTMENT) || has_t(Types::PLANESWALKER),
        "nonartifact_creature" => cre && !has_t(Types::ARTIFACT),
        "noncreature" => !cre,
        _ => return None,
    })
}

/// does permanent m satisfy filter f, from the point of view of player p (the ability's controller)?
pub fn matches(g: &Game, p: PlayerId, m: PermId, f: Option<&Filter>, src: Option<PermId>) -> bool {
    let x = g.perm(m);
    if x.phased {
        return false;
    }
    let Some(f) = f else { return true };
    if let Some(t) = &f.kind
        && type_ok(g, m, t) == Some(false)
    {
        return false;
    }
    match f.controller.as_deref() {
        Some("you") if x.owner != p => return false,
        Some("opp") if x.owner == p => return false,
        _ => {}
    }
    if f.other == Some(true) && src == Some(m) {
        return false;
    }
    let cd = x.cd.map(|c| g.db.get(c));
    if let (Some(mx), Some(d)) = (f.max_mv, cd)
        && d.cmc > mx
    {
        return false;
    }
    if let Some(mn) = f.min_mv
        && cd.is_none_or(|d| d.cmc < mn)
    {
        return false;
    }
    if f.max_pow.is_some_and(|v| epow(g, m) > v) || f.min_pow.is_some_and(|v| epow(g, m) < v) {
        return false;
    }
    if f.tapped == Some(true) && !x.tapped {
        return false;
    }
    if f.nontoken == Some(true) && x.token {
        return false;
    }
    if f.token == Some(true) && !x.token {
        return false;
    }
    if f.attacking == Some(true) && !g.in_combat.contains(&m) {
        return false; // Tier 3 (aurelia): "attacking creatures you control" (Blade Historian)
    }
    if f.combat == Some(true) && !(g.in_combat.contains(&m) || g.blocking.contains(&m)) {
        return false;
    }
    if f.min_tgh.is_some_and(|v| etgh(g, m) < v) || f.max_total.is_some_and(|v| epow(g, m) + etgh(g, m) > v) {
        return false;
    }
    if f.any_of.as_ref().is_some_and(|alts| !alts.iter().any(|a| matches(g, p, m, Some(a), src))) {
        return false;
    }
    // "creatures you control with flying" (Alela); "target creature with flying" (Plummet, compiled as `kw`)
    let flying = f.kw.as_ref().filter(|k| *k == "flying");
    if let Some(kw) = f.keyword.as_ref().or(flying)
        && !((kw == "flying" && x.fly) || has_kw(g, m, kw))
    {
        return false;
    }
    if f.basic == Some(false) && cd.is_some_and(|d| d.basic) {
        return false; // "destroy target nonbasic land" (Fissure Vent)
    }
    if f.nonlegendary == Some(true) && cd.is_some_and(|d| d.tag(Tag::Leg)) {
        return false;
    }
    if f.legendary == Some(true) && !cd.is_some_and(|d| d.tag(Tag::Leg)) {
        return false;
    }
    if let Some(st) = f.subtype.as_deref().filter(|s| !s.is_empty()) {
        let ok = match st {
            "warrior" => x.warrior || has_type(g, m, "warrior"),
            "commander" => x.is_cmd, // "commander creatures you control" (Bastion Protector)
            s if s.starts_with("non-") => !has_type(g, m, &s[4..]), // --- Tiers 4/5 (urdragon): Crux of Fate
            "colorless" => crate::engine::chars::colors(g, m).is_empty(), // "colorless creatures you control" (Forsaken Monument)
            _ => has_type(g, m, st),
        };
        if !ok {
            return false;
        }
    }
    true
}

/// does card c (in a library, hand or graveyard) satisfy filter f?
pub fn card_matches(g: &Game, c: CardId, f: Option<&Filter>) -> bool {
    card_matches_except(g, c, f, None)
}

/// `card_matches` for a filter that says "another" (`other`): `except` is the source's own card, which is not
/// another card (Morcant's Loyalist does not return itself). Every field of the filter is read: a field that names a
/// state only a permanent has (`tapped`, `attacking`) matches no card in a library, hand or graveyard; `nontoken` is
/// true of every card; `controller` is the zone the caller searches (your library or graveyard, theirs)
pub fn card_matches_except(g: &Game, c: CardId, f: Option<&Filter>, except: Option<CardId>) -> bool {
    let d = g.db.get(c);
    let empty = Filter::default();
    let f = f.unwrap_or(&empty);
    let ty = |t: Types| d.types.has(t);
    let ok = match f.kind.as_deref() {
        None | Some("any") => true,
        Some("permanent") => d.perm || d.land,
        Some("creature") => d.creature,
        Some("land") => d.land && (f.basic != Some(true) || zones::BASIC_LANDS.contains(&&*d.name)),
        Some("artifact") => ty(Types::ARTIFACT),
        Some("equipment") => d.has_subtype("equipment"), // Steelshaper's Gift: "an Equipment card"
        Some("enchantment") => ty(Types::ENCHANTMENT),
        Some("instant_or_sorcery") => d.instant || d.sorcery,
        Some("noncreature") => !d.creature && !d.land,
        Some("planeswalker") => ty(Types::PLANESWALKER),
        Some("nonland") | Some("spell") => !d.land,
        Some("cp") => d.creature || ty(Types::PLANESWALKER),
        Some("ac") => d.creature || ty(Types::ARTIFACT),
        Some("acp") => d.creature || ty(Types::ARTIFACT) || ty(Types::PLANESWALKER),
        Some("ce") => d.creature || ty(Types::ENCHANTMENT),
        Some("ae") => ty(Types::ARTIFACT) || ty(Types::ENCHANTMENT),
        Some("nonartifact_creature") => d.creature && !ty(Types::ARTIFACT),
        Some(_) => true,
    };
    if !ok {
        return false;
    }
    if f.max_mv.is_some_and(|v| d.cmc > v)
        || f.min_mv.is_some_and(|v| d.cmc < v)
        || f.max_pow.is_some_and(|v| d.pow > v)
        || f.min_pow.is_some_and(|v| d.pow < v)
    {
        return false;
    }
    if f.other == Some(true) && except == Some(c) {
        return false;
    }
    if f.colorless == Some(true) && !d.colors.is_empty() {
        return false;
    }
    if f.tapped == Some(true) || f.attacking == Some(true) || f.token == Some(true) {
        return false; // (a card is no token)
    }
    if f.nonlegendary == Some(true) && d.tag(Tag::Leg) {
        return false;
    }
    if f.legendary == Some(true) && !d.tag(Tag::Leg) {
        return false;
    }
    if let Some(kw) = f.keyword.as_ref().or(f.kw.as_ref())
        && !d.kws.iter().any(|k| **k == **kw)
    {
        return false;
    }
    // one of these colours (the printed colours of the card)
    if let Some(cols) = f.color.as_deref().filter(|c| !c.is_empty())
        && !cols.chars().any(|ch| d.colors.has(ch))
    {
        return false;
    }
    if let Some(st) = f.subtype.as_deref().filter(|s| !s.is_empty()) {
        // a changeling (a Kindred card too) is every creature type, never a land, artifact or enchantment type
        let changeling = d.kws.iter().any(|k| &**k == "changeling");
        let creature_type = |t: &str| {
            !crate::engine::chars::NONCREATURE_TYPES.contains(&t)
                && !["plains", "island", "swamp", "mountain", "forest", "basic", "snow"].contains(&t)
        };
        let has = |t: &str| d.has_subtype(t) || (changeling && creature_type(t));
        let ok = match st.strip_prefix("non-") {
            Some(t) => !has(t),
            None if st == "colorless" => d.colors.is_empty() && !d.land, // not a creature type: a colourless nonland card
            None => has(st),
        };
        if !ok {
            return false;
        }
    }
    true
}

/// the players a 'who' names
pub fn players(g: &Game, p: PlayerId, w: Option<&str>, ctx: &DslCtx) -> Vec<PlayerId> {
    players_from(g, p, w, ctx, Colors::NONE)
}

/// `players`, for an effect from a source of these colours: a player with hexproof from them is no target (Veil)
pub fn players_from(g: &Game, p: PlayerId, w: Option<&str>, ctx: &DslCtx, cols: Colors) -> Vec<PlayerId> {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    match w.unwrap_or("you") {
        "you" => vec![p],
        "each_opponent" => opps,
        "each_player" => g.players.iter().filter(|q| q.alive).map(|q| q.id).collect(),
        w @ ("target_opponent" | "target_player") => {
            if let Some(q) = ctx.face {
                // chosen as the spell was cast (a person, a copy's new target, a redirect): that player, if still a legal
                // target; otherwise nobody (CR 608.2b: no new target is chosen)
                let legal = g.player(q).alive
                    && (w == "target_player" || q != p)
                    && (q == p || !crate::engine::values::player_hexproof_from(g, q, cols))
                    && !g.player(q).ring_prot; // protection from everything (Teferi's Protection, The One Ring)
                return if legal { vec![q] } else { vec![] };
            }
            let ok: Vec<PlayerId> = opps
                .into_iter()
                .filter(|&q| {
                    !crate::engine::values::player_hexproof_from(g, q, cols)
                        && crate::engine::choice::player_legal(g, p, q, &|_, _| true)
                })
                .collect();
            max_by(&ok, |q| threat(g, p, q)).into_iter().collect() // Shalai, Voice of Plenty
        }
        "target_controller" => ctx.target_owner.filter(|&t| g.player(t).alive).into_iter().collect(),
        "event_player" | "defending_player" => ctx.event_player.filter(|&t| g.player(t).alive).into_iter().collect(),
        _ => vec![p],
    }
}

/// `players_from` for an effect that takes something: the AI's own spell aimed at one player is aimed at the most
/// threatening opponent it takes something from
fn aimed_players(
    g: &Game,
    p: PlayerId,
    e: &Effect,
    (ctx, spell, cols): (&DslCtx, Option<CardId>, Colors),
    or: &str,
    has: impl Fn(&Game, PlayerId) -> bool,
) -> Vec<PlayerId> {
    let who = e.who.as_deref().unwrap_or(or);
    let one = matches!(who, "target_player" | "target_opponent");
    if one && spell.is_some() && ctx.face.is_none() && !crate::human::is_human(g, p) {
        let ok: Vec<PlayerId> =
            crate::engine::values::target_opponents(g, p, cols).into_iter().filter(|&q| has(g, q)).collect();
        if let Some(q) = max_by(&ok, |q| threat(g, p, q)) {
            return vec![q];
        }
    }
    players_from(g, p, Some(who), ctx, cols)
}

fn src_colors(g: &Game, src: Option<PermId>, spell: Option<CardId>) -> Colors {
    match (spell, src) {
        (Some(s), _) => g.db.get(s).colors,
        (None, Some(m)) => colors_of(g, m),
        _ => Colors::NONE,
    }
}

/// `_ask_target`: the person picks among cands. A cancelled session (an `Err` from the helper) picks nothing here:
/// this function cannot return the error, and the next engine step stops the game (`tick`).
fn ask_target(
    g: &Game,
    p: PlayerId,
    cands: &[PermId],
    sel: &Sel,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> Option<PermId> {
    let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
        Some(c) => g.db.get(c).name.to_string(),
        None => "An ability".to_string(),
    };
    let labels: Vec<String> =
        cands.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
    let cancel = if sel.upto == Some(true) { Some("no target") } else { None };
    let k = crate::human::choices::choose(g, p, "target", &format!("{what}: choose a target"), &labels, cancel, None)
        .ok()
        .flatten()?;
    Some(cands[k])
}

/// pick the most sensible legal target (or reuse the one chosen as the spell was cast)
pub fn choose_target(
    g: &Game,
    p: PlayerId,
    sel: &Sel,
    harmful: bool,
    ctx: &DslCtx,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> Option<PermId> {
    if let Some((_, t)) = ctx.picked.borrow().iter().find(|(s, _)| s == sel) {
        return match t {
            Some(crate::human::Target::Perm(m)) => Some(*m),
            _ => None,
        };
    }
    let f = sel.filter.as_ref();
    let cols = src_colors(g, src, spell);
    // the limits of the spell's text that no filter says (Valorous Stance destroys only toughness 4 or greater)
    let may = |m: PermId| spell.is_none_or(|c| !harmful || crate::engine::removal::text_ok(g, p, c, m));
    if ctx.locked && sel.sel.as_deref() == Some("target") {
        return ctx.target.filter(|&m| still_legal(g, p, m, f, src, cols) && may(m));
    }
    if let Some(pre) = ctx.target
        && g.perm(pre).on_bf
        && matches(g, p, pre, f, src)
    {
        if may(pre) {
            return Some(pre);
        }
        // not a legal target for this: the AI's mode does nothing; a person, who picked it before the mode, picks again
        if !crate::human::is_human(g, p) {
            return None;
        }
    }
    let kind = f.and_then(|f| f.kind.as_deref());
    let land = kind == Some("land");
    // "target permanent" takes a land: offered to a person, and to the AI for a harmful effect at an opponent's (after
    // every nonland permanent, so the first of equal values is no land; a basic only when there is nothing else)
    let person = crate::human::is_human(g, p);
    let any = kind == Some("permanent") && (person || harmful);
    let mut cands: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| {
            let lands = q.lands.iter().filter(move |&l| land && !q.perms.contains(l));
            q.perms.iter().chain(lands).copied()
        })
        .filter(|&m| {
            matches(g, p, m, f, src)
                && may(m)
                && !(g.perm(m).owner != p
                    && (untargetable(g, m)
                        || protected_from(g, m, cols)
                        || crate::impls::tymna_cards::hexproof_from(g, m, cols)))
        })
        .collect();
    if any {
        let spells = cands.iter().any(|&m| g.perm(m).owner != p);
        let basic = |m: PermId| g.perm(m).cd.is_some_and(|c| g.db.get(c).basic);
        for q in g.players.iter().filter(|q| q.alive && (person || q.id != p)) {
            cands.extend(q.lands.iter().copied().filter(|&m| {
                !q.perms.contains(&m)
                    && (person || !(spells && basic(m)))
                    && matches(g, p, m, f, src)
                    && may(m)
                    && !(q.id != p
                        && (untargetable(g, m)
                            || protected_from(g, m, cols)
                            || crate::impls::tymna_cards::hexproof_from(g, m, cols)))
            }));
        }
    }
    if person && !cands.is_empty() {
        let t = ask_target(g, p, &cands, sel, src, spell); // practice mode: the person picks
        if let Some(m) = t {
            ctx.picked.borrow_mut().push((sel.clone(), Some(crate::human::Target::Perm(m))));
        }
        return t;
    }
    if harmful {
        let opp: Vec<PermId> = cands.iter().copied().filter(|&m| g.perm(m).owner != p).collect();
        if !opp.is_empty() {
            return max_by(&opp, |m| pval(g, m));
        }
        if f.and_then(|f| f.controller.as_deref()) != Some("you") {
            return None;
        }
        return min_by(&cands, |m| pval(g, m)); // a cost on your own: the least valuable
    }
    let mine: Vec<PermId> = cands.iter().copied().filter(|&m| g.perm(m).owner == p).collect();
    if !mine.is_empty() { max_by(&mine, |m| pval(g, m)) } else { max_by(&cands, |m| pval(g, m)) }
}

/// The AI's target for one of the optional targets of an ability with several: the most valuable opposing one whose ward
/// it pays on top of the wards of those already taken (one unpaid ward counters the whole ability, CR 702.21a)
fn paid_target(
    g: &Game,
    p: PlayerId,
    taken: &[PermId],
    sel: &Sel,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> Option<PermId> {
    let cols = src_colors(g, src, spell);
    let mut cands: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            matches(g, p, m, sel.filter.as_ref(), src)
                && !untargetable(g, m)
                && !protected_from(g, m, cols)
                && !crate::impls::tymna_cards::hexproof_from(g, m, cols)
        })
        .collect();
    cands.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
    let mut ranked: Vec<(PermId, usize)> = taken.iter().map(|&m| (m, 0)).collect();
    ranked.extend(cands.iter().map(|&m| (m, 1)));
    let kept = crate::engine::ward::ward_picks(g, p, &ranked, &[taken.len(), 1]);
    kept.into_iter().find(|m| !taken.contains(m) && cands.contains(m))
}

pub fn select(
    g: &Game,
    p: PlayerId,
    sel: &Sel,
    harmful: bool,
    ctx: &DslCtx,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> Vec<PermId> {
    match sel.sel.as_deref() {
        Some("self") => src.filter(|&m| g.perm(m).on_bf).into_iter().collect(),
        Some("all") => g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().copied())
            .filter(|&m| matches(g, p, m, sel.filter.as_ref(), src))
            .collect(),
        Some("event") => ctx.event_perm.into_iter().collect(),
        _ => choose_target(g, p, sel, harmful, ctx, src, spell).into_iter().collect(),
    }
}

/// the lands an "all ..." removal reaches beside the permanents `select` gives (`removal::typed_lands`)
fn all_typed_lands(g: &Game, p: PlayerId, sel: &Sel, src: Option<PermId>) -> Vec<PermId> {
    if sel.sel.as_deref() != Some("all") {
        return vec![];
    }
    let lands = crate::engine::removal::typed_lands(g).into_iter().map(|x| x.1);
    lands.filter(|&m| matches(g, p, m, sel.filter.as_ref(), src)).collect()
}

/// the players whose permanents a "destroy all" effect selected, each once, in the order they first appear (the order
/// the effect's selection can change: a Monument goes last, so its controller may appear twice apart)
pub fn wipe_owners(g: &Game, ms: &[PermId]) -> Vec<PlayerId> {
    let mut hit: Vec<PlayerId> = vec![];
    for &m in ms {
        let o = g.perm(m).owner;
        if !hit.contains(&o) {
            hit.push(o);
        }
    }
    hit
}

fn snapshot(g: &Game, m: PermId, ctx: &mut DslCtx) {
    let x = g.perm(m);
    ctx.snapshot = Some((epow(g, m), x.tgh + x.plus, crate::engine::values::mv_of(g, m)));
    ctx.target_owner = Some(x.owner);
}

/// the AI's creature to blink: a nontoken creature of p's own that gets something from entering again
fn blink_pick(g: &Game, p: PlayerId, sel: &Sel, src: Option<PermId>) -> Option<PermId> {
    let pl_c = g.player(p);
    let (cmd, cmd2) = (pl_c.cmd, pl_c.cmd2);
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && x.orig == p // another player's would return to them
                && x.cd.is_some_and(|c| {
                    // Karn, Gilded Guardian (his own draw, with the guards): his own value; his dsl is empty
                    match crate::impls::karn_gilded::reenter_now(g, p, m) {
                        Some(v) => v > 0.0,
                        None => c != cmd && Some(c) != cmd2 && etb_value(g, c) > 0,
                    }
                })
                && !x.phased
                && matches(g, p, m, sel.filter.as_ref(), src)
        })
        .collect();
    max_by(&cands, |m| {
        crate::impls::karn_gilded::reenter_now(g, p, m).unwrap_or_else(|| etb_value(g, g.perm(m).cd.unwrap()) as f64)
    })
}

// ------------------------------------------------------------------ effects
pub fn execute(
    g: &mut Game,
    p: PlayerId,
    effects: &[Effect],
    src: Option<PermId>,
    ctx: &mut DslCtx,
    spell: Option<CardId>,
    depth: u32,
) -> Res {
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    // Modes are chosen before targets and before any effect: a later mode's ward can counter every mode.
    let expanded;
    let effects = if effects.iter().any(|e| e.kind == "modal") {
        expanded = expand_modes(g, p, effects, src, ctx, spell)?;
        expanded.as_slice()
    } else {
        effects
    };
    let mut targets = vec![];
    let several = effects.iter().filter_map(effect_target).filter(|s| s.sel.as_deref() != Some("player")).count() > 1;
    let announced = (ctx.target, ctx.face);
    for e in effects {
        if let Some(sel) = effect_target(e).filter(|s| s.sel.as_deref() != Some("player")) {
            aim_slot(e, ctx); // several targets: each effect's ward and legality are its own slot's
            if e.kind == "blink" {
                targets.extend(blink_targets(g, p, sel, src, ctx, spell));
                continue;
            }
            if e.kind == "damage" && sel.sel.as_deref() == Some("any_target") {
                if let Some(crate::human::Target::Perm(m)) = any_damage_target(g, p, e, src, ctx, spell, sel)? {
                    targets.push(m);
                }
                continue;
            }
            let harmful = matches!(e.kind.as_str(), "damage" | "destroy" | "exile" | "bounce" | "tuck" | "tap");
            let mut picked = choose_target(g, p, sel, harmful, ctx, src, spell);
            if several
                && harmful
                && sel.upto == Some(true)
                && !crate::human::is_human(g, p)
                && picked.is_some_and(|m| g.perm(m).owner != p)
                && !ctx.picked.borrow().iter().any(|(s, _)| s == sel)
            {
                picked = paid_target(g, p, &targets, sel, src, spell);
            }
            if !ctx.picked.borrow().iter().any(|(s, _)| s == sel) {
                ctx.picked.borrow_mut().push((sel.clone(), picked.map(crate::human::Target::Perm)));
            }
            targets.extend(picked);
        }
    }
    (ctx.target, ctx.face) = announced;
    if targets.is_empty() {
        return execute_inner(g, p, effects, src, ctx, spell, depth);
    }
    crate::engine::removal::at_once(g, |g| {
        for &m in &targets {
            if !crate::engine::damage::ward(g, p, m)? {
                return Ok(());
            }
        }
        execute_inner(g, p, effects, src, ctx, spell, depth)
    })
}
/// Flatten selected modes into one resolution, retaining the mode implied by a target chosen as cast.
fn expand_modes(
    g: &mut Game,
    p: PlayerId,
    effects: &[Effect],
    src: Option<PermId>,
    ctx: &DslCtx,
    spell: Option<CardId>,
) -> Res<Vec<Effect>> {
    let mut out = vec![];
    for e in effects {
        if e.kind != "modal" {
            out.push(e.clone());
            continue;
        }
        let k = (e.choose.unwrap_or(1) as usize).min(e.modes.len());
        let mut picked: Vec<usize> = if let Some(chosen) = &ctx.modes {
            // chosen as it was cast or went on the stack
            chosen.iter().copied().filter(|&i| i < e.modes.len()).collect()
        } else if crate::human::is_human(g, p) {
            let what = spell.or(src.and_then(|m| g.perm(m).cd)).map_or("Choose", |c| &*g.db.get(c).name).to_string();
            let eligible = eligible_modes(g, p, e, k, src, ctx);
            let modes: Vec<_> = eligible.iter().map(|&i| e.modes[i].clone()).collect();
            crate::human::choices::pick_modes(g, p, &modes, k, &what)?.into_iter().map(|i| eligible[i]).collect()
        } else {
            let cols = src_colors(g, src, spell);
            best_modes(g, p, e, k, src, spell, ctx, cols)
        };
        picked.sort_unstable(); // CR 608.2c: chosen modes resolve in their printed order.
        for i in picked {
            out.extend(expand_modes(g, p, &e.modes[i], src, ctx, spell)?);
        }
    }
    Ok(out)
}

/// One actual "any target" choice, shared by preflight and resolution (a face is not a permanent with ward).
fn any_damage_target(
    g: &mut Game,
    p: PlayerId,
    e: &Effect,
    src: Option<PermId>,
    ctx: &DslCtx,
    spell: Option<CardId>,
    sel: &Sel,
) -> Res<Option<crate::human::Target>> {
    use crate::human::Target;
    if let Some((_, t)) = ctx.picked.borrow().iter().find(|(s, _)| s == sel) {
        return Ok(*t);
    }
    let dmg = num(g, p, e.n.as_ref(), ctx, src);
    let from = src.filter(|_| spell.is_none());
    let cols = src_colors(g, src, spell);
    let filter = sel.filter.as_ref();
    let picked = if let Some(q) = ctx.face {
        let ok = !ctx.locked || players_from(g, p, Some("target_player"), ctx, cols).contains(&q);
        ok.then_some(Target::Player(q))
    } else if let Some(m) = ctx.target {
        let ok = !ctx.locked || still_legal(g, p, m, filter, src, cols);
        ok.then_some(Target::Perm(m))
    } else if ctx.locked {
        None
    } else if filter.is_some() && crate::human::is_human(g, p) {
        // "player or planeswalker": only those the words take
        match target_of(e) {
            Some((perms, players, upto)) => {
                let slot = Slot { perms, players, upto, effect: e.clone() };
                let name =
                    spell.or(src.and_then(|m| g.perm(m).cd)).map_or("Damage", |c| &*g.db.get(c).name).to_string();
                match crate::human::choices::slot_target(g, p, &slot, src, spell, &name, None)?.unwrap_or_default() {
                    (Some(m), _) => Some(Target::Perm(m)),
                    (None, q) => q.map(Target::Player),
                }
            }
            None => None,
        }
    } else if crate::human::is_human(g, p) {
        let name = spell.or(src.and_then(|m| g.perm(m).cd)).map_or("Damage", |c| &*g.db.get(c).name).to_string();
        if spell.is_none() {
            crate::human::choices::pick_damage_from(g, p, dmg, &name, src)?
        } else {
            let targets = crate::human::choices::damage_targets(g, p, cols);
            if targets.is_empty() {
                None
            } else {
                let labels: Vec<_> = targets.iter().map(|&t| crate::human::legal::describe_target(g, p, t)).collect();
                let k = crate::human::choices::choose_one(
                    g,
                    p,
                    "target",
                    &format!("{name}: deal {dmg} damage to which target?"),
                    &labels,
                )?;
                Some(targets[k])
            }
        }
    } else {
        let mut faces = crate::engine::choice::target_opps(g, p);
        faces.retain(|&q| !crate::engine::values::player_hexproof_from(g, q, cols));
        let lethal = faces.iter().copied().find(|&q| crate::engine::life::damage_kills(g, Some(p), from, q, dmg));
        let creatures: Vec<_> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.iter().copied())
            .filter(|&m| {
                g.is_creature(m)
                    && !untargetable(g, m)
                    && !protected_from(g, m, cols)
                    && !crate::impls::tymna_cards::hexproof_from(g, m, cols)
                    && matches(g, p, m, filter, src)
                    && etgh(g, m) <= crate::engine::damage::amount(g, Some(p), from, g.perm(m).owner, dmg)
            })
            .collect();
        // a mandatory ping must hit something: at home, it draws nothing and the loop ends
        let home = g.player(p).life > dmg && crate::ai::guards::ping_runs_out(g, p, lethal.is_some());
        home.then_some(Target::Player(p))
            .or(lethal.map(Target::Player))
            .or_else(|| max_by(&creatures, |m| pval(g, m)).filter(|&m| pval(g, m) >= 3.0).map(Target::Perm))
            .or_else(|| crate::engine::life::lowest_face(g, &faces).map(Target::Player))
    };
    ctx.picked.borrow_mut().push((sel.clone(), picked));
    Ok(picked)
}

fn blink_targets(
    g: &mut Game,
    p: PlayerId,
    sel: &Sel,
    src: Option<PermId>,
    ctx: &DslCtx,
    spell: Option<CardId>,
) -> Vec<PermId> {
    if let Some((_, t)) = ctx.picked.borrow().iter().find(|(s, _)| s == sel) {
        return match t {
            Some(crate::human::Target::Perm(m)) => vec![*m],
            _ => vec![],
        };
    }
    if ctx.locked && sel.sel.as_deref() == Some("target") {
        return choose_target(g, p, sel, false, ctx, src, spell).into_iter().collect();
    }
    let ms: Vec<PermId> = if sel.upto == Some(true) || sel.sel.as_deref() == Some("target") {
        // only blink a nontoken creature that gets something from entering again
        let pl_c = g.player(p);
        let (cmd, cmd2) = (pl_c.cmd, pl_c.cmd2);
        let cands: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                let x = g.perm(m);
                g.is_creature(m)
                    && x.cd.is_some_and(|c| {
                        // Karn, Gilded Guardian (his own draw, with the guards): his own value; his dsl is empty
                        match crate::impls::karn_gilded::reenter_now(g, p, m) {
                            Some(v) => v > 0.0,
                            None => c != cmd && Some(c) != cmd2 && etb_value(g, c) > 0,
                        }
                    })
                    && !x.phased
                    && matches(g, p, m, sel.filter.as_ref(), src)
            })
            .collect();
        let mut ms: Vec<PermId> = max_by(&cands, |m| {
            crate::impls::karn_gilded::reenter_now(g, p, m)
                .unwrap_or_else(|| etb_value(g, g.perm(m).cd.unwrap()) as f64)
        })
        .into_iter()
        .collect();
        if crate::human::is_human(g, p) {
            // practice mode: any of yours, or none
            let mine: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| g.is_creature(m) && !g.perm(m).phased && matches(g, p, m, sel.filter.as_ref(), src))
                .collect();
            let up = Sel { upto: Some(true), ..sel.clone() };
            let t = if mine.is_empty() { None } else { ask_target(g, p, &mine, &up, src, spell) };
            ms = t.into_iter().collect();
        }
        ms
    } else {
        select(g, p, sel, false, ctx, src, spell)
    };

    ctx.picked.borrow_mut().push((sel.clone(), ms.first().copied().map(crate::human::Target::Perm)));
    ms
}

fn execute_inner(
    g: &mut Game,
    p: PlayerId,
    effects: &[Effect],
    src: Option<PermId>,
    ctx: &mut DslCtx,
    spell: Option<CardId>,
    depth: u32,
) -> Res {
    // "you may X, then Y" / "you may X. If you do, Z": a person who says no to X skips Y and Z. The AI is never
    // asked and runs X and Y as ever; Z is nested in X (`if_you_do`) and only a person who said yes runs it.
    let human = crate::human::is_human(g, p);
    let mut declined = false;
    for e in effects {
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        if e.cont == Some(true) && declined {
            continue;
        }
        // several targets: each effect acts on its own, if that one is still legal (CR 608.2b)
        aim_slot(e, ctx);
        if e.optional == Some(true) && human {
            declined = !ask_may(g, p, e, src, spell)?;
            if declined {
                continue;
            }
        }
        run(g, p, e, src, ctx, spell, depth)?;
        if human && !e.if_you_do.is_empty() && !g.over && g.player(p).alive {
            execute(g, p, &e.if_you_do, src, ctx, spell, depth + 1)?;
        }
    }
    check_state(g)
}

/// a spell with several targets: what effect `e` acts on is what its slot recorded as the spell was cast
fn aim_slot(e: &Effect, ctx: &mut DslCtx) {
    if !ctx.slots.is_empty()
        && let Some((perms, players, _)) = target_of(e)
        && let Some(&(_, m, q)) = ctx.slots.iter().find(|x| same_slot(&x.0, perms.as_ref(), players))
    {
        (ctx.target, ctx.face) = (m, q);
    }
}

/// "you may ...": the person's yes or no
fn ask_may(g: &mut Game, p: PlayerId, e: &Effect, src: Option<PermId>, spell: Option<CardId>) -> Res<bool> {
    let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
        Some(c) => g.db.get(c).name.to_string(),
        None => "An effect".to_string(),
    };
    let does = match e.kind.as_str() {
        "search" => "search your library".to_string(),
        "reanimate" => "return a creature card from your graveyard to the battlefield".to_string(),
        "regrow" => "return a card from your graveyard to your hand".to_string(),
        "destroy" => "destroy it".to_string(),
        "exile" => "exile it".to_string(),
        "bounce" => "return it to its owner's hand".to_string(),
        "tuck" => "put it into its owner's library".to_string(),
        "blink" => "exile it and return it to the battlefield".to_string(),
        "put_land" => "put a land card from your hand onto the battlefield".to_string(),
        "gain_life" => "gain life".to_string(),
        "lose_life" => "lose life".to_string(),
        "discard" => "discard a card".to_string(),
        "draw" => "draw".to_string(),
        "sacrifice" => "sacrifice".to_string(),
        "token" => "create the token".to_string(),
        "counters" => "put the counters".to_string(),
        "mill" => "mill".to_string(),
        k => k.replace('_', " "),
    };
    crate::human::choices::yes_no(g, p, &format!("{what}: {does}?"))
}

/// a count read for each player an effect reaches, not for its controller ("equal to the number of nonbasic lands that
/// player controls", Price of Progress)
fn per_player_n(e: &Effect) -> Option<fn(&Game, PlayerId) -> i32> {
    match &e.n {
        Some(Num::Name(s)) if s == "that_player_nonbasic_lands" => Some(nonbasic_lands),
        _ => None,
    }
}

fn nonbasic_lands(g: &Game, q: PlayerId) -> i32 {
    crate::impls::lands::controlled(g, q).filter(|&m| g.perm(m).cd.is_some_and(|c| !g.db.get(c).basic)).count() as i32
}

/// p has a use for its own graveyard now: a reanimation spell or Yawgmoth's Will in hand, or a graveyard engine out
fn gy_payoff(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    pl.hand.iter().any(|&c| g.db.get(c).tag(Tag::Rean) || g.db.get(c).tag(Tag::Yawg))
        || pl.perms.iter().any(|&m| g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Rean)))
}

/// "Target player mills N cards" (Glimpse the Unthinkable): the AI mills itself when its graveyard pays off now,
/// else the opponent closest to milling out (a library of N or fewer: that player loses at the next draw), else the
/// one it fears most
fn mill_target(g: &Game, p: PlayerId, k: i32, cols: Colors) -> Option<PlayerId> {
    if gy_payoff(g, p) && g.player(p).library.len() as i32 > k + 5 {
        return Some(p);
    }
    let mut opps = crate::engine::choice::target_opps(g, p);
    opps.retain(|&q| !crate::engine::values::player_hexproof_from(g, q, cols));
    if let Some(q) =
        min_by(&opps, |q| g.player(q).library.len() as f64).filter(|&q| g.player(q).library.len() as i32 <= k)
    {
        return Some(q);
    }
    max_by(&opps, |q| threat(g, p, q))
}

/// what "target player mills N" is worth to p now (value_of)
fn mill_value(g: &Game, p: PlayerId, k: i32) -> f64 {
    match mill_target(g, p, k, Colors::NONE) {
        Some(q) if q == p => 0.25 * k as f64,
        Some(q) if g.player(q).library.len() as i32 <= k => 15.0,
        Some(_) => 0.05 * k as f64,
        None => 0.0,
    }
}

fn sel_or_empty(s: &Option<Sel>) -> Sel {
    s.clone().unwrap_or_default()
}

/// a targeted selection (not "self", "all" or the event's permanent) of an opponent's permanent: its ward is paid first
/// (`ward::pay_ward`); false when the ward counters the effect
fn target_ok(g: &mut Game, p: PlayerId, sel: &Sel, m: PermId) -> Res<bool> {
    if matches!(sel.sel.as_deref(), Some("self" | "all" | "event")) {
        return Ok(true);
    }
    crate::engine::ward::pay_ward(g, p, m)
}

#[allow(clippy::too_many_arguments)]
fn run(
    g: &mut Game,
    p: PlayerId,
    e: &Effect,
    src: Option<PermId>,
    ctx: &mut DslCtx,
    spell: Option<CardId>,
    _depth: u32,
) -> Res {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let kind: Sym = if spell.is_some() { "burn" } else { "triggers" };
    let cols = src_colors(g, src, spell); // the source's colours: a player with hexproof from them is no target
    let n = |g: &Game, ctx: &DslCtx| num(g, p, e.n.as_ref(), ctx, src);
    match e.kind.as_str() {
        "scry" | "surveil" => {
            let k = match &e.n {
                Some(Num::Int(k)) => *k,
                _ => 1,
            };
            crate::cardcode::scry(g, p, k, e.kind == "surveil")?;
        }
        "draw" => {
            // Braingeyser says "target player draws X cards" (written "you draw"): a person names the player as it is
            // cast (`ctx.face`), as does Garth's AI when it can deck an opponent; else it draws for its caster
            let chosen = (spell.is_some_and(|c| &*g.db.get(c).name == "Braingeyser"))
                .then_some(ctx.face)
                .flatten()
                .filter(|&q| g.player(q).alive);
            let chosen = chosen.or_else(|| {
                ctx.face.filter(|&q| ctx.locked && e.who.as_deref() == Some("target_player") && g.player(q).alive)
            });
            let who = match chosen {
                Some(q) => vec![q],
                // the AI's own "target player draws" spell (Stroke of Genius): it targets itself (PROVISIONAL: never an opponent)
                None if spell.is_some() && e.who.as_deref() == Some("target_player") && ctx.face.is_none() => vec![p],
                None => players_from(g, p, Some(e.who.as_deref().unwrap_or("you")), ctx, cols),
            };
            for q in who {
                // "you may draw": a person chooses (the draw by someone else's "may" is asked of that player here).
                // The AI ignores the flag (it was never set before cardgen flagged every "you may" effect).
                if e.optional == Some(true) && q != p && crate::human::is_human(g, q) {
                    let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                        Some(c) => g.db.get(c).name.to_string(),
                        None => "An effect".to_string(),
                    };
                    if !crate::human::choices::yes_no(g, q, &format!("{what}: draw?"))? {
                        continue;
                    }
                }
                let k = n(g, ctx).max(0) as u32;
                // (the AI turns down a "you may draw" that would take the cards its next draws need)
                if e.optional == Some(true) && !crate::ai::guards::may_draw(g, q, k as usize) {
                    continue;
                }
                zones::draw(g, q, k, false)?;
            }
        }
        "damage" => {
            let dmg = n(g, ctx);
            // the permanent dealing it (not a spell): `damage::amount` reads it, for the players too
            let from = src.filter(|_| spell.is_none());
            crate::impls::noncombat_damage::dealing(g, from, |g| {
                // what it comes to against a player of q's, or their permanent: the AI's kill checks
                let eff = |g: &Game, q: PlayerId| crate::engine::damage::amount(g, Some(p), from, q, dmg);
                let to = match &e.to {
                    Some(To::Sel(s)) => (**s).clone(),
                    _ => Sel::default(),
                };
                // a permanent's damage (not a spell's): a source with lifelink gains what it deals (CR 702.15b), read now
                let by = crate::human::choices::by(g, src.filter(|_| spell.is_none()));
                let mut dealt = 0; // what the effect dealt, to gain when the source has lifelink
                match to.sel.as_deref() {
                    Some("any_target") => {
                        if let Some(t) = any_damage_target(g, p, e, src, ctx, spell, &to)? {
                            match t {
                                crate::human::Target::Player(q) => {
                                    dealt = crate::engine::life::lose_life_dealt(g, q, dmg, Some(p), kind, None)?
                                }
                                crate::human::Target::Perm(m) => {
                                    snapshot(g, m, ctx);
                                    // This common target path also handles walkers and battles, and accounts for lifelink.
                                    crate::human::choices::apply_damage_by(
                                        g,
                                        p,
                                        crate::human::Target::Perm(m),
                                        dmg,
                                        "Damage",
                                        kind,
                                        by,
                                    )?;
                                }
                            }
                        }
                    }
                    Some("player") if per_player_n(e).is_some() => {
                        // each player takes its own count, you too (Price of Progress)
                        for q in players_from(g, p, Some(to.who.as_deref().unwrap_or("each_player")), ctx, cols) {
                            let k = per_player_n(e).map_or(0, |f| f(g, q)) * e.mult.unwrap_or(1);
                            if k > 0 {
                                dealt = dealt.saturating_add(crate::engine::life::lose_life_dealt(
                                    g,
                                    q,
                                    k,
                                    Some(p),
                                    kind,
                                    None,
                                )?);
                            }
                        }
                    }
                    Some("player") => {
                        for q in players_from(g, p, Some(to.who.as_deref().unwrap_or("each_opponent")), ctx, cols) {
                            // "each player" includes its controller (Cave-In, Crypt Rats)
                            if q != p || to.who.as_deref() == Some("each_player") {
                                dealt = dealt.saturating_add(crate::engine::life::lose_life_dealt(
                                    g,
                                    q,
                                    dmg,
                                    Some(p),
                                    kind,
                                    None,
                                )?);
                            }
                        }
                    }
                    _ if to.sel.as_deref() == Some("target") => {
                        // one event, however many targets: what it kills dies together
                        let targets = select(g, p, &to, true, ctx, src, spell);
                        crate::engine::removal::at_once(g, |g| {
                            for m in targets {
                                snapshot(g, m, ctx);
                                let d = if g.is_creature(m) || crate::engine::damage::is_walker(g, m) {
                                    crate::engine::life::aimed_damage(g, p, by.map(|x| x.0), m, dmg, spell)?
                                } else if crate::engine::life::toughness_left(g, m) <= eff(g, g.perm(m).owner) {
                                    crate::engine::life::removal_damage(g, p, by.map(|x| x.0), m, dmg, spell)?
                                } else {
                                    0
                                };
                                dealt = dealt.saturating_add(d);
                            }
                            Ok(())
                        })?;
                    }
                    _ => {
                        // several at once: all dealt, then the deaths together
                        let cols = src_colors(g, src, spell);
                        let (mut hits, mut others) = (vec![], vec![]);
                        for m in select(g, p, &to, true, ctx, src, spell) {
                            if protected_from(g, m, cols) {
                                continue;
                            }
                            if g.is_creature(m) {
                                hits.push((m, dmg));
                            } else {
                                others.push(m);
                            }
                        }
                        // (the creatures and planeswalkers of one event)
                        crate::engine::removal::at_once(g, |g| {
                            for m in others {
                                if crate::engine::damage::is_walker(g, m) {
                                    let d = crate::engine::damage::planeswalker(g, p, from, m, dmg, spell)?;
                                    dealt = dealt.saturating_add(d);
                                } else if etgh(g, m) <= eff(g, g.perm(m).owner) {
                                    zones::die(g, m, "destroy")?;
                                }
                            }
                            let d = crate::engine::life::damage_creatures(g, p, from, &hits)?;
                            dealt = dealt.saturating_add(d);
                            Ok(())
                        })?;
                    }
                }
                if let Some((s, ll)) = by {
                    crate::engine::life::lifelink(g, s, ll, dealt)?;
                }
                Ok(())
            })?;
        }
        "destroy" | "exile" | "bounce" | "tuck" => {
            let sel = sel_or_empty(&e.what);
            let mut ms = select(g, p, &sel, true, ctx, src, spell);
            ms.extend(all_typed_lands(g, p, &sel, src));
            if e.kind == "bounce"
                && let Some(t) = src.and_then(|s| crate::impls::garland::ropemaster_target(g, p, s))
            {
                ms = vec![t]; // Peerless Ropemaster re-crowns: our tapped Garland is the target
            }
            if sel.sel.as_deref() == Some("all") {
                // an Eldrazi Monument in the wipe goes last (they are destroyed together, and its controller's
                // creatures are indestructible while it stands): only when some library held one (`monument_deck`)
                if g.monument_deck && e.kind == "destroy" {
                    ms.sort_by_key(|&m| &*g.perm(m).name == crate::impls::marchesa::MONUMENT); // stable: false first
                }
                let wipe_kind: Sym = match e.kind.as_str() {
                    "exile" => "exile",
                    "bounce" => "evac",
                    _ => "destroy",
                };
                let hit = wipe_owners(g, &ms);
                let mut prot = vec![];
                for q in hit {
                    prot.push((q, crate::ai::wipe_response(g, q, wipe_kind, p)?));
                }
                g.batch += 1; // they die at the same time
                let prev_batch = g.cur_batch.replace(g.batch);
                let prev = g.destroyer.replace(p); // Karmic Justice: who destroyed them
                // hold `resolving` as `removal::apply_wipe` does: a wipe opened by a trigger or a loyalty ability (Sunblast
                // Angel, Elspeth Tirel) would otherwise flush the queue between the batch's deaths (CR 603.3)
                g.resolving += 1;
                let r = (|| -> Res {
                    for m in ms {
                        let x = g.perm(m);
                        if !x.on_bf || x.phased {
                            continue;
                        }
                        let q = x.owner;
                        let pr = prot.iter().find(|y| y.0 == q).and_then(|y| y.1);
                        if pr == Some("indes") && e.kind == "destroy" {
                            continue;
                        }
                        if g.player(q).lands.contains(&m) && !g.player(q).perms.contains(&m) {
                            let to = match e.kind.as_str() {
                                "exile" => zones::Zone::Exile,
                                "bounce" => zones::Zone::Hand,
                                "tuck" => zones::Zone::Lib,
                                _ => {
                                    crate::impls::fixes::destroy_land(g, q, m)?;
                                    continue;
                                }
                            };
                            crate::engine::turn::remove_land(g, q, m, Some(to));
                            continue;
                        }
                        match e.kind.as_str() {
                            "destroy" => {
                                zones::die(g, m, "destroy")?;
                                ctx.destroyed += i32::from(!g.perm(m).on_bf);
                            }
                            "exile" => zones::exile_perm(g, m)?,
                            "bounce" => {
                                if g.perm(m).token {
                                    zones::leave(g, m)?
                                } else {
                                    zones::bounce(g, m)?
                                }
                            }
                            _ => zones::tuck(g, m)?,
                        }
                    }
                    Ok(())
                })();
                g.cur_batch = prev_batch;
                g.destroyer = prev;
                g.resolving -= 1;
                r?;
                if g.resolving == 0 && !g.trig_queue.is_empty() {
                    crate::engine::stack::flush_triggers(g)?;
                }
            } else {
                for m in ms {
                    snapshot(g, m, ctx);
                    apply_removal(g, Some(p), m, &e.kind, spell)?;
                    ctx.destroyed += i32::from(e.kind == "destroy" && !g.perm(m).on_bf);
                }
            }
        }
        "token" => {
            let k = n(g, ctx);
            let pw = num(g, p, e.pow.as_ref().or(Some(&Num::Int(1))), ctx, src);
            let tg = match &e.tgh {
                Some(t) => num(g, p, Some(t), ctx, src),
                None => pw,
            };
            let kws = &e.keywords;
            let attacking = e.attacking == Some(true);
            let mut data = crate::state::PermData::default();
            data.set(
                crate::state::DataKey::Kws,
                crate::state::Val::List(kws.iter().map(|k| crate::state::Val::Str(intern(k))).collect()),
            );
            let spec = Tokens {
                data,
                tgh: Some(tg),
                fly: kws.iter().any(|k| k == "flying"),
                dt: kws.iter().any(|k| k == "deathtouch"),
                lifelink: kws.iter().any(|k| k == "lifelink"),
                warrior: e.warrior == Some(true),
                attacking,
                sick: !(kws.iter().any(|k| k == "haste") || attacking),
                types: e.types.iter().flatten().map(|t| intern(t)).collect(),
                color: e.color.as_deref().map(Colors::from_letters), // --- Tiers 1/2 (tatyova-teysa)
                ..Tokens::new(k.max(0) as u32, pw)
            };
            let made = zones::make_tokens(g, p, spec)?;
            if attacking && ctx.attack {
                g.new_attackers.extend(made);
            }
        }
        "treasure" => {
            let k = n(g, ctx);
            zones::add_treasure(g, p, k)?;
        }
        "clue" => {
            let k = n(g, ctx);
            zones::make_artifact_tokens(g, p, "Clue", k)?;
        }
        "gain_life" => {
            let mut k = n(g, ctx) * e.mult.unwrap_or(1);
            if e.per_opponent == Some(true) {
                k *= opps.len().max(1) as i32;
            }
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("you")), ctx, cols) {
                gain(g, q, k)?;
            }
        }
        "lose_life" => {
            let k = n(g, ctx);
            // Starscape Cleric, South Wind Avatar: drains of the life-gain loop, run by its one mechanism
            if spell.is_none()
                && e.who.as_deref() == Some("each_opponent")
                && src.is_some_and(|m| crate::impls::t4::is_drainer(g, m))
            {
                return crate::impls::t4::drain_each(g, p, k);
            }
            // practice mode: "target player loses N life" (Falkenrath Noble's trigger) is the person's pick, themselves
            // included; a player named as a spell or ability was cast or activated (`ctx.face`) is already chosen
            let who = if e.who.as_deref() == Some("target_player") && crate::human::is_human(g, p) {
                let named = ctx.face.filter(|&q| g.player(q).alive);
                match named {
                    Some(q) => vec![q],
                    None => {
                        let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                            Some(c) => g.db.get(c).name.to_string(),
                            None => "An ability".to_string(),
                        };
                        crate::human::gaps_t2::pick_player(g, p, &what, cols)?.into_iter().collect()
                    }
                }
            } else {
                // the AI's own spell aimed at one player takes one it puts out of the game, when there is one
                let kill = spell
                    .filter(|_| matches!(e.who.as_deref(), Some("target_player" | "target_opponent")))
                    .filter(|_| ctx.face.is_none() && !crate::human::is_human(g, p))
                    .and_then(|c| crate::ai::guards::mode_kill(g, p, c, std::slice::from_ref(e)));
                match kill {
                    Some(q) => vec![q],
                    None => players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols),
                }
            };
            for q in who {
                let before = g.player(q).life;
                lose_life(g, q, k, Some(if q != p { p } else { q }), "drain", None)?;
                if q != p {
                    ctx.lost += before - g.player(q).life;
                }
            }
        }
        "counters" => {
            if repl::solemnity(g) {
                return Ok(()); // --- Tiers 4/5 (heliod-zur): Solemnity
            }
            let k = n(g, ctx);
            let sel = e.what.clone().unwrap_or(Sel { sel: Some("self".into()), ..Sel::default() });
            for m in select(g, p, &sel, false, ctx, src, spell) {
                if !target_ok(g, p, &sel, m)? {
                    continue;
                }
                // the counters step: Hardened Scales, the controller's doublers, Vorinclex (Captain Marvel)
                repl::put_counters(g, p, m, k);
            }
        }
        "pump" => {
            let dp = num(g, p, e.pow.as_ref(), ctx, src);
            let dt = num(g, p, e.tgh.as_ref(), ctx, src);
            let sel = sel_or_empty(&e.what);
            for m in select(g, p, &sel, dp < 0, ctx, src, spell) {
                if !target_ok(g, p, &sel, m)? {
                    continue;
                }
                let x = g.perm_mut(m);
                x.eot_pt = (x.eot_pt.0 + dp, x.eot_pt.1 + dt);
            }
            if dt < 0 {
                let all: Vec<PermId> = g.players.iter().flat_map(|q| q.perms.iter().copied()).collect();
                crate::engine::life::die_without_toughness(g, &all)?;
            }
        }
        "set_pt" => {
            let t = total_mana(g, p, false) as i32;
            let pl = g.player_mut(p);
            pl.pump = pl.pump.max(t);
        }
        "grant" => {
            let kw = intern(e.keyword.as_deref().unwrap_or(""));
            let sel = sel_or_empty(&e.what);
            for m in select(g, p, &sel, false, ctx, src, spell) {
                if !target_ok(g, p, &sel, m)? {
                    continue;
                }
                let x = g.perm_mut(m);
                if !x.eot_kw.contains(&kw) {
                    x.eot_kw.push(kw);
                }
            }
        }
        "search" => {
            let by = spell.or_else(|| src.and_then(|m| g.perm(m).cd)).map(|c| g.db.get(c).name.to_string());
            search(g, p, e, ctx.x, by.as_deref().unwrap_or(""))?
        }
        "reanimate" => {
            if crate::impls::t45_winota::jailed(g) {
                return Ok(()); // --- Tiers 4/5 (winota): Soulless Jailer: permanent cards in graveyards can't enter
            }
            let f = e.filter.clone().unwrap_or(Filter { kind: Some("creature".into()), ..Filter::default() });
            let own = spell.or_else(|| src.and_then(|m| g.perm(m).cd)); // "another" card: not the source itself
            if e.all == Some(true) {
                // --- Tiers 1/2 (kaalia-sythis): "return all ... cards from your graveyard to the battlefield"
                let cs: Vec<CardId> =
                    g.player(p).gy.iter().copied().filter(|&c| card_matches_except(g, c, Some(&f), own)).collect();
                let tapped = e.tapped == Some(true);
                let mut lands = vec![];
                for c in cs {
                    let gy = &mut g.player_mut(p).gy;
                    let Some(i) = gy.iter().position(|&x| x == c) else { continue };
                    gy.remove(i);
                    if g.db.get(c).land {
                        lands.push(c);
                    } else {
                        let m = zones::enter(g, p, c, Enter::default())?;
                        if tapped {
                            g.perm_mut(m).tapped = true;
                        }
                    }
                    crate::glog!(g, "    {} returns to the battlefield", g.db.get(c).name);
                }
                let how = crate::engine::turn::PutIn { tapped, ..Default::default() };
                return crate::engine::turn::lands_put_in(g, p, &lands, how);
            }
            let pool = reanimate_pool(g, p, e, &f, own);
            // practice mode: the person picks the card (a target of the ability: no way out)
            let best = if let Some(t) = ctx.aimed_card {
                // (chosen as the ability was activated: that card if it is still there, CR 608.2b)
                pool.contains(&t).then_some(t)
            } else if crate::human::is_human(g, p) && !pool.is_empty() {
                let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                    Some(c) => g.db.get(c).name.to_string(),
                    None => "An effect".to_string(),
                };
                let labels: Vec<String> = pool
                    .iter()
                    .map(|&(c, q)| {
                        let l = crate::human::choices::card_label(g, c);
                        if q == p { l } else { format!("{l} ({})", g.player(q).name) }
                    })
                    .collect();
                let k = crate::human::choices::choose_one(
                    g,
                    p,
                    "target",
                    &format!("{what}: return which card to the battlefield?"),
                    &labels,
                )?;
                Some(pool[k])
            } else {
                reanimate_best(g, &pool)
            };
            if let Some((c, q)) = best {
                let gy = &mut g.player_mut(q).gy;
                let i = gy.iter().position(|&x| x == c).unwrap();
                gy.remove(i);
                zones::enter(g, p, c, Enter { orig: Some(q), ..Enter::default() })?;
                crate::glog!(g, "    {} returns to the battlefield", g.db.get(c).name);
            }
        }
        "regrow" => {
            let own = spell.or_else(|| src.and_then(|m| g.perm(m).cd)); // "another" card: not the source itself
            let cs: Vec<CardId> =
                g.player(p).gy.iter().copied().filter(|&c| card_matches_except(g, c, e.filter.as_ref(), own)).collect();
            // practice mode: the person picks the card (a target of the spell: no way out)
            let pick = if let (Some(_), Some(t)) = (spell, ctx.card_target) {
                // chosen as the spell was cast: that card if it is still there and still a match, otherwise nothing
                // happens (CR 608.2b); no prompt and no new pick
                cs.contains(&t).then_some(t)
            } else if ctx.locked {
                ctx.card_target.filter(|t| cs.contains(t))
            } else if crate::human::is_human(g, p) && !cs.is_empty() {
                let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                    Some(c) => g.db.get(c).name.to_string(),
                    None => "An effect".to_string(),
                };
                let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
                let k = crate::human::choices::choose_one(
                    g,
                    p,
                    "target",
                    &format!("{what}: return which card from your graveyard to your hand?"),
                    &labels,
                )?;
                Some(cs[k])
            } else {
                regrow_pick(g, &cs)
            };
            if let Some(c) = pick {
                let pl = g.player_mut(p);
                let i = pl.gy.iter().position(|&x| x == c).unwrap();
                pl.gy.remove(i);
                pl.hand.push(c);
            }
        }
        "discard" => {
            let has_cards = |g: &Game, q: PlayerId| !g.player(q).hand.is_empty();
            for q in aimed_players(g, p, e, (ctx, spell, cols), "each_opponent", has_cards) {
                let k = n(g, ctx);
                // the discarding player chooses what goes (an AI opponent too: it discards its least useful card, as a
                // player would); only a "discards at random" effect is random
                if e.random != Some(true) {
                    crate::engine::cast::discard_worst(g, q, k.max(0) as u32)?;
                } else {
                    zones::discard_random(g, q, k.max(0) as usize)?;
                }
            }
        }
        "mill" => {
            let qs = if e.who.as_deref() == Some("target_player")
                && (ctx.locked || crate::human::is_human(g, p))
                && ctx.face.is_some_and(|q| g.player(q).alive)
            {
                ctx.face.into_iter().collect() // a person chose the player as they cast it
            } else if e.who.as_deref() == Some("target_player") {
                mill_target(g, p, n(g, ctx), cols).into_iter().collect()
            } else {
                players_from(g, p, Some(e.who.as_deref().unwrap_or("you")), ctx, cols)
            };
            for q in qs {
                let k = n(g, ctx).max(0) as usize;
                // (the AI turns down a "you may mill" that would take the cards its next draws need)
                if e.optional == Some(true) && !crate::ai::guards::may_draw(g, q, k) {
                    continue;
                }
                zones::mill(g, q, k)?;
            }
        }
        "exile_library" => {
            // "exile all but the bottom card of target player's library" (Nicol Bolas, the Arisen)
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("target_player")), ctx, cols) {
                let lib = std::mem::take(&mut g.player_mut(q).library);
                let mut it = lib.into_iter();
                let bottom = it.next();
                for c in it {
                    g.player_mut(q).exile.push(c);
                }
                g.player_mut(q).library.extend(bottom);
            }
        }
        "sacrifice" => {
            let mut f = e.filter.clone().unwrap_or(Filter { kind: Some("creature".into()), ..Filter::default() });
            f.controller = None;
            if f.kind.as_deref() == Some("land") {
                // --- Tier 3 (korvold): "each player sacrifices a land of their choice" (Smallpox): lands are not
                // permanents here, each player gives up its least useful one
                for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols) {
                    for _ in 0..num(g, p, Some(e.n.as_ref().unwrap_or(&Num::Int(1))), ctx, src) {
                        crate::impls::t3_korvold::sac_worst_land(g, q)?;
                    }
                }
                return Ok(());
            }
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols) {
                let times = num(g, p, Some(e.n.as_ref().unwrap_or(&Num::Int(1))), ctx, src);
                for i in 0..times {
                    let cs: Vec<PermId> = g
                        .player(q)
                        .perms
                        .iter()
                        .copied()
                        .filter(|&m| matches(g, q, m, Some(&f), None) && !crate::engine::values::no_sac(g, m))
                        .collect();
                    if crate::human::is_human(g, q) && !cs.is_empty() {
                        // practice mode: the person picks what they sacrifice
                        let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                            Some(c) => g.db.get(c).name.to_string(),
                            None => "An effect".to_string(),
                        };
                        crate::human::choices::sacrifice_permanent(
                            g,
                            q,
                            &cs,
                            &format!(
                                "{what}: sacrifice which {}?{}",
                                f.kind.as_deref().unwrap_or("creature"),
                                if times > 1 { format!(" ({} of {times})", i + 1) } else { String::new() }
                            ),
                        )?;
                    } else if let Some(m) = min_by(&cs, |m| pval(g, m)) {
                        zones::die(g, m, "sac")?;
                    }
                }
            }
        }
        "add_mana" => {
            let k = n(g, ctx).max(0) as u32;
            // Savage Ventmaw: "until end of turn, you don't lose this mana as steps and phases end" (the parser drops it)
            let kept = src.and_then(|m| g.perm(m).cd).is_some_and(|c| &*g.db.get(c).name == "Savage Ventmaw");
            // the mana the card prints (`color`: "BBB", "RRRGGG", "R" for each of k; {C} is colourless); none: any colour
            // no printed colour: "one mana of any color" (k = 1) or "k mana of any one color", all of one chosen colour
            let kinds = if e.color.is_none() && k > 1 {
                vec![(crate::engine::mana::pick_one_colour(g, p, k)?, k)]
            } else {
                Kind::printed(e.color.as_deref(), k)
            };
            for (kind, amt) in kinds {
                if kept { g.player_mut(p).mana.add_kept(kind, amt) } else { g.player_mut(p).mana.add(kind, amt) }
            }
        }
        "extra_combat" => g.player_mut(p).extra_combats += 1,
        "ring_tempt" => crate::cardcode::ring_tempt(g, p)?, // --- Tiers 4/5 (winota): "the Ring tempts you"
        "proliferate" => {
            // the engine's full proliferate: +1/+1 and loyalty counters, Sagas, lands' counters and opponents' poison
            // (this effect used to add +1/+1 counters to your own permanents only)
            let times = if e.n.is_some() { n(g, ctx).max(0) as u32 } else { 1 };
            crate::impls::common::proliferate(g, p, times)?;
        }
        "poison" => {
            // each opponent / each player / target opponent gets N poison counters (Melira stops them; Vorinclex
            // doubles the ones you give)
            let k = if e.n.is_some() { n(g, ctx).max(0) } else { 1 };
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols) {
                if k == 0 || !repl::poison_ok(g, q) {
                    continue;
                }
                let k = repl::give_poison(g, p, q, k, Path::VORINCLEX);
                crate::glog!(g, "    {} gets {} poison counter(s)", g.player(q).name, k);
            }
            crate::engine::life::check_state(g)?;
        }
        "double_counters" => {
            for m in g.player(p).perms.clone() {
                if g.perm(m).plus > 0 {
                    // doubling puts that many more (the counters step: Hardened Scales, Vorinclex ...)
                    repl::put_counters(g, p, m, g.perm(m).plus);
                }
            }
        }
        "amass" => {
            let k = n(g, ctx);
            zones::amass(g, p, k)?;
        }
        "untap" => {
            let sel = sel_or_empty(&e.what);
            if sel.filter.as_ref().and_then(|f| f.kind.as_deref()) == Some("land") && e.n.is_some() {
                // --- Tiers 4/5 (chulane-kinnan): "untap up to five lands": the tapped lands making the most first
                let k = n(g, ctx).max(0) as usize;
                let mut tapped: Vec<_> = g.player(p).lands.iter().copied().filter(|&l| g.perm(l).tapped).collect();
                let worth = |l| {
                    let t = &g.db.get(g.perm(l).card()).tags;
                    10 * t.int(crate::tag::Tag::Amt).unwrap_or(1) as i32
                        + crate::engine::mana::land_colors_added(g, p, l).count() as i32
                };
                tapped.sort_by_key(|&l| -worth(l));
                for l in tapped.into_iter().take(k) {
                    g.perm_mut(l).tapped = false;
                }
            } else if sel.filter.as_ref().and_then(|f| f.kind.as_deref()) == Some("land") {
                for l in g.player(p).lands.clone() {
                    g.perm_mut(l).tapped = false;
                }
            } else {
                for m in select(g, p, &sel, false, ctx, src, spell) {
                    g.perm_mut(m).tapped = false;
                }
            }
        }
        "tap" => {
            let sel = sel_or_empty(&e.what);
            for m in select(g, p, &sel, true, ctx, src, spell) {
                if !target_ok(g, p, &sel, m)? {
                    continue;
                }
                g.perm_mut(m).tapped = true;
            }
        }
        "phase_out" => {
            let sel = sel_or_empty(&e.what);
            for m in select(g, p, &sel, false, ctx, src, spell) {
                if !target_ok(g, p, &sel, m)? {
                    continue;
                }
                g.perm_mut(m).phased = true;
            }
            if !g.control_links.is_empty() {
                crate::engine::control::end_links(g);
            }
        }
        "blink" => {
            let sel = sel_or_empty(&e.what);
            let ms = blink_targets(g, p, &sel, src, ctx, spell);
            for m in ms {
                let x = g.perm(m);
                if let Some(cd) = x.cd
                    && x.owner == p
                    && !x.token
                {
                    let is_cmd = x.is_cmd; // a commander stays the commander through the blink
                    let orig = x.orig;
                    let under = if e.yours == Some(true) { p } else { orig };
                    zones::leave(g, m)?;
                    let n = zones::enter(g, under, cd, Enter { orig: Some(orig), ..Enter::default() })?;
                    g.perm_mut(n).is_cmd = is_cmd;
                    zones::exiled_from_bf(g, m, Some(n))?;
                    crate::glog!(g, "    {} is blinked", g.db.get(cd).name);
                }
            }
        }
        "opp_ramp" => {
            if let Some(q) = ctx.target_owner.filter(|&q| g.player(q).alive) {
                zones::land_ramp(g, q, 1, true)?;
            }
        }
        "opp_token" => {
            if let Some(q) = ctx.target_owner.filter(|&q| g.player(q).alive) {
                let pw = num(g, p, e.pow.as_ref().or(Some(&Num::Int(3))), ctx, src);
                // a token spec of its own when the effect names one ("a 1/1 white Human", Stroke of Midnight)
                let spec = Tokens {
                    types: e.types.iter().flatten().map(|t| intern(t)).collect(),
                    color: e.color.as_deref().map(Colors::from_letters),
                    ..Tokens::new(1, pw)
                };
                zones::make_tokens(g, q, spec)?;
            }
        }
        "opp_treasure" => {
            if let Some(q) = ctx.target_owner.filter(|&q| g.player(q).alive) {
                let k = n(g, ctx);
                zones::add_treasure(g, q, k)?;
            }
        }
        "exile_graveyard" => {
            let has_cards = |g: &Game, q: PlayerId| !g.player(q).gy.is_empty();
            for q in aimed_players(g, p, e, (ctx, spell, cols), "each_player", has_cards) {
                let gy = std::mem::take(&mut g.player_mut(q).gy);
                g.player_mut(q).exile.extend(gy);
            }
        }
        "wheel" => {
            let qs = players_from(g, p, Some(e.who.as_deref().unwrap_or("each_player")), ctx, cols);
            let k = qs.iter().map(|&q| crate::engine::values::hand_count(g, q)).max().unwrap_or(0);
            for &q in &qs {
                let hand = crate::engine::values::hand_proper(g, q);
                zones::discard_cards(g, q, &hand)?;
            }
            for &q in &qs {
                zones::draw(g, q, k as u32, false)?;
            }
        }
        "blight" => {
            // --- Tiers 1/2 (lathril): "each opponent blights 1" (High Perfect Morcant)
            let k = n(g, ctx);
            let qs = players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols);
            crate::impls::t12_lathril::blight(g, &qs, k)?;
        }
        "creature_backlash" => {
            // --- Tiers 4/5 (prosper): each creature deals 1 damage to its controller (Rakdos Charm)
            for q in g.players.iter().filter(|x| x.alive).map(|x| x.id).collect::<Vec<_>>() {
                let k = g.player(q).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() as i32;
                lose_life(g, q, k, Some(q), "triggers", Some(true))?;
            }
        }
        "counter_spell" => {} // counterspells are cast through the engine's response window
        "oracle" => {
            // Thassa's Oracle
            let x: usize = g
                .player(p)
                .perms
                .iter()
                .filter(|&&m| !g.perm(m).phased)
                .filter_map(|&m| g.perm(m).cd)
                .filter(|&c| g.db.get(c).perm)
                .map(|c| g.db.get(c).devotion_to("U"))
                .sum();
            if x >= g.player(p).library.len() {
                return crate::ai::win(g, p, "combo", Some(false)); // an alternate win
            }
            let k = x.min(g.player(p).library.len());
            let mut top: Vec<CardId> = (0..k).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
            if let Some(best) = max_by(&top, |c| crate::engine::tutors::card_worth(g, p, c, false)) {
                let i = top.iter().position(|&c| c == best).unwrap();
                top.remove(i);
                g.rng.shuffle(&mut top);
                let pl = g.player_mut(p);
                pl.library.splice(0..0, top);
                pl.library.push(best);
            }
        }
        "narset_dig" => {
            // Narset -2: the top four, take a noncreature nonland card, the rest on the bottom
            let k = g.player(p).library.len().min(4);
            let mut top: Vec<CardId> = (0..k).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
            let ok: Vec<CardId> = top.iter().copied().filter(|&c| !g.db.get(c).creature && !g.db.get(c).land).collect();
            if let Some(c) = max_by(&ok, |c| crate::engine::tutors::card_worth(g, p, c, false)) {
                let i = top.iter().position(|&x| x == c).unwrap();
                top.remove(i);
                g.player_mut(p).hand.push(c);
                g.player_mut(p).seen.insert(c);
            }
            g.rng.shuffle(&mut top);
            g.player_mut(p).library.splice(0..0, top);
        }
        "impulse" => {
            // exile the top n cards of your library; you may play them this turn (held in hand, `impulse`: the end
            // step exiles those not played)
            let k = (n(g, ctx).max(0) as usize).min(g.player(p).library.len());
            let pl = g.player_mut(p);
            let top: Vec<CardId> = (0..k).map(|_| pl.library.pop().unwrap()).collect();
            for &c in &top {
                pl.hand.push(c);
                pl.seen.insert(c);
            }
            pl.impulse.extend(&top);
        }
        "extra_land" => {
            // you may play an additional land this turn. The AI plays it at once (it plays no lands after combat);
            // a person plays it in a main phase
            // --- Tiers 1/2 (tatyova-teysa): "up to three additional lands" (Summer Bloom): n of them (1 unnamed)
            let k = n(g, ctx).max(1) as u32;
            g.player_mut(p).extra_land_now += k;
            if !crate::human::is_human(g, p) && g.active == Some(p) {
                crate::engine::turn::more_lands(g, p)?;
            }
        }
        "free_gy_spell" => {
            // you may cast an instant or sorcery card with mana value n or less from your graveyard free; exiled
            // instead of going to the graveyard (Sword of Once and Future)
            let k = n(g, ctx).max(0) as u32;
            crate::impls::t0_stella::free_from_gy(g, p, k)?;
        }
        "put_land" => {
            // put a land card from your hand onto the battlefield
            let mut ls: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).land).collect();
            // --- Tiers 1/2 (tatyova-teysa): "from your hand or graveyard" (Bonny Pall): a graveyard land first (it
            // costs no card from hand), the best of each
            let gy_ok = e.from.as_deref() == Some("hand_or_gy");
            if gy_ok {
                ls.extend(g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).land));
            }
            if let Some(c) = max_by(&ls, |c| {
                let t = &g.db.get(c).tags;
                let from_gy = gy_ok && g.player(p).gy.contains(&c);
                t.str(Tag::C).map_or(0, |s| s.chars().count()) as f64 * 10.0
                    + t.has(Tag::F) as i32 as f64
                    + if from_gy { 100.0 } else { 0.0 }
            }) {
                let pl = g.player_mut(p);
                match pl.hand.iter().position(|&x| x == c) {
                    Some(i) => pl.hand.remove(i),
                    None => {
                        let i = pl.gy.iter().position(|&x| x == c).unwrap();
                        pl.gy.remove(i)
                    }
                };
                let l = crate::engine::turn::land_put_in(g, p, c, Default::default())?;
                if g.db.get(c).tag(Tag::F) && g.player(p).lands.last() == Some(&l) {
                    crate::engine::turn::crack_fetch(g, p, l)?;
                }
            }
        }
        "ring_protection" => {
            g.player_mut(p).ring_prot = true; // The One Ring: protection from everything until your next turn
            crate::glog!(g, "    {} gains protection from everything until their next turn", g.player(p).name);
        }
        _ => {}
    }
    Ok(())
}

/// search effects: a land to the battlefield or hand, or a card matching the filter, with the card `by`. One search,
/// however many cards it finds, and one shuffle after it
fn search(g: &mut Game, p: PlayerId, e: &Effect, x: i32, by: &str) -> Res {
    let mut f = e.filter.clone().unwrap_or_default();
    if f.max_mv_x == Some(true) {
        f.max_mv = Some(x.max(0) as u32);
    }
    let to = match &e.to {
        Some(To::Zone(z)) => z.as_str(),
        _ => "hand",
    };
    let k = match &e.n {
        Some(Num::Int(k)) => *k,
        _ => 1,
    };
    let k = k.max(0) as u32;
    let tapped = e.tapped == Some(true);
    if f.kind.as_deref() == Some("land") && to == "battlefield" {
        return zones::land_ramp(g, p, k, tapped);
    }
    // a basic land to hand; "a land card" (Sylvan Scrying) takes any land through the pick below (it took a basic only,
    // so a land tutor never found Gaea's Cradle)
    if f.kind.as_deref() == Some("land") && to == "hand" && f.basic == Some(true) {
        return zones::lands_to_hand(g, p, k);
    }
    let mut found: Vec<CardId> = vec![];
    if crate::human::is_human(g, p) {
        // practice mode: the person searches; "a card" with no quality named must be found
        let named = f != Filter { kind: f.kind.clone(), ..Filter::default() }
            || f.kind.as_deref().is_some_and(|t| t != "any" && t != "card");
        let fc = f.clone();
        let mut prompt = "Search your library".to_string();
        if let Some(t) = f.kind.as_deref().filter(|t| *t != "any") {
            prompt.push_str(&format!(" for {t} card"));
        }
        found = crate::human::choices::search_cards(
            g,
            p,
            &|g: &Game, x: CardId| card_matches(g, x, Some(&fc)),
            k as usize,
            &prompt,
            named,
            false,
        )?;
    } else {
        let mut seen = zones::searchable(g, p); // one search: what it saw as it began
        let legal: Vec<CardId> = seen.iter().copied().filter(|&c| card_matches(g, c, Some(&f))).collect();
        if zones::agent_search(g, p, &legal, k as usize, "search your library", false)? {
            return Ok(()); // (an Opposition Agent's controller made the search)
        }
        for _ in 0..k {
            let cands: Vec<CardId> = seen.iter().copied().filter(|&c| card_matches(g, c, Some(&f))).collect();
            if cands.is_empty() {
                break;
            }
            let wanted = g.loop_wants.iter().copied().find(|c| cands.contains(c));
            let pick = wanted.or_else(|| crate::ai::dsl_search_pick(g, p, &f, &cands));
            let c = pick
                .unwrap_or_else(|| max_by(&cands, |c| card_value(g, p, c) * 1000.0 + g.db.get(c).cmc as f64).unwrap());
            seen.remove(seen.iter().position(|&x| x == c).unwrap());
            if zones::take_found(g, p, c) {
                found.push(c);
            }
        }
        crate::engine::tutors::shuffle_library(g, p);
    }
    if to == "battlefield" {
        let (lands, others): (Vec<CardId>, Vec<CardId>) = found.iter().partition(|&&c| g.db.get(c).land);
        for &c in &found {
            g.player_mut(p).stat("tutored", 1);
            crate::glog!(g, "    {} searches for {}", g.player(p).name, g.db.get(c).name);
        }
        for c in others {
            zones::enter(g, p, c, Enter::default())?;
        }
        let how = crate::engine::turn::PutIn { tapped, ..Default::default() };
        return crate::engine::turn::lands_put_in(g, p, &lands, how);
    }
    for c in found {
        match to {
            "graveyard" => g.player_mut(p).gy.push(c),
            "top" => crate::engine::tutors::put_known_top(g, p, c), // --- ai-fix: B: p knows the card it put there
            _ => {
                g.player_mut(p).hand.push(c);
                g.player_mut(p).seen.insert(c);
            }
        }
        g.player_mut(p).stat("tutored", 1);
        if to != "graveyard" {
            crate::ai::rules::mark_tutored(g, p, c); // --- phase4-rules
        }
        if to == "graveyard" {
            crate::glog!(g, "    {} searches for {}", g.player(p).name, g.db.get(c).name);
        } else {
            crate::engine::tutors::log_found(g, p, c, to, by);
        }
    }
    Ok(())
}

/// an instant or sorcery with compiled abilities resolves
pub fn resolve_spell(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res {
    let mut dctx = DslCtx {
        x: ctx.x,
        target: ctx.target,
        modes: ctx.modes.clone(),
        face: ctx.face,
        card_target: ctx.cards.first().copied(),
        // (a graveyard card announced as the spell was cast, CR 601.2c)
        aimed_card: ctx.rean_target.zip(ctx.rean_src),
        x_paid: g.db.get(c).xcount > 0,
        ..DslCtx::default()
    };
    if !ctx.slots.is_empty() {
        let slots = spell_slots(g, c, ctx.modes.as_deref()).into_iter();
        dctx.slots = slots.zip(&ctx.slots).map(|(s, &(m, q))| (s, m, q)).collect();
    }
    // CR 608.2b: it acts on the target it has as it resolves, never on another
    dctx.locked = ctx.announced
        || ((ctx.target.is_some() || ctx.face.is_some()) && spell_slot(g, c, ctx.modes.as_deref()).is_some());
    if dctx.x == 0 && g.db.get(c).xcount == 0 {
        // Python's ctx.get('x', 3) when no X was chosen: only for a spell with no {X} in its cost that still reads "X" (a real
        // {X} spell resolves with the X paid, 0 when cast without paying its mana cost: CR 107.3b)
        dctx.x = 3;
        dctx.x_default = true;
    }
    for a in abilities(g, c).iter() {
        if let Ability::Spell { effects } = a {
            execute(g, p, effects, None, &mut dctx, Some(c), 0)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ triggers
/// What happened, for the ability language's triggers (Python's keyword arguments to `fire`).
#[derive(Debug, Clone, Default)]
pub struct Fired {
    pub perm: Option<PermId>,
    pub owner: Option<PlayerId>,
    pub dying: Option<PermId>,
    pub was_cast: bool,
    pub player: Option<PlayerId>,
    pub caster: Option<PlayerId>,
    pub spell: Option<CardId>,
    pub attackers: Vec<PermId>,
    pub defender: Option<PlayerId>,
    pub attacker: Option<PermId>,
    /// --- Tier 3 (korvold): the combat damage dealt ("create that many Treasure tokens": X in the trigger)
    pub dmg: Option<i32>,
    /// this firing is itself an additional time its event happened (Ancient Greenwarden's landfall, Isshin's attacks):
    /// its triggers are repeats (`Trigger::repeat`)
    pub repeat: bool,
}

/// An event happened: every compiled triggered ability that cares puts a trigger on the queue. Python's `dsl.fire`.
pub fn fire(g: &mut Game, event: &str, kw: Fired) -> Res {
    fire_where(g, event, kw, &|_, _| true)
}

/// Fire for eligible listener controllers, preserving controller/source order across event-copy passes.
pub fn fire_where(g: &mut Game, event: &str, kw: Fired, keep: &dyn Fn(&Game, PlayerId) -> bool) -> Res {
    if !active(g) || g.over {
        return Ok(());
    }
    if g.dsl_depth > MAX_DEPTH {
        // too deep to nest further: the triggers wait in the queue for the loop already running (none is lost)
        let queued = g.trig_queue.len();
        g.resolving += 1;
        let r = fire_inner(g, event, &kw, keep);
        g.resolving -= 1;
        g.trig_queue.iter_mut().skip(queued).for_each(|t| t.deferred = true);
        return r;
    }
    g.dsl_depth += 1;
    let r = fire_inner(g, event, &kw, keep);
    g.dsl_depth -= 1;
    r
}

/// a "dies" event: remember a dying permanent that listens for deaths, with the wipe it leaves in (none: forget them all)
fn note_batch_death(g: &mut Game, kw: &Fired) {
    let Some(b) = g.cur_batch else {
        // no wipe in progress (a nested wipe restores the outer one, never None)
        g.batch_dead_listeners.clear();
        g.batch_entered.clear();
        return;
    };
    let Some(x) = kw.dying else { return };
    let Some(cd) = g.perm(x).cd else { return };
    let listens = abilities(g, cd).iter().any(|a| {
        matches!(a, Ability::Triggered { event, source, .. } if event == "dies" && source.as_deref() != Some("self"))
    });
    if listens && !g.batch_dead_listeners.contains(&(b, x)) {
        g.batch_dead_listeners.push((b, x));
    }
}

fn fire_inner(g: &mut Game, event: &str, kw: &Fired, keep: &dyn Fn(&Game, PlayerId) -> bool) -> Res {
    if event == "dies" {
        note_batch_death(g, kw);
    }
    for i in 0..g.players.len() {
        let q = PlayerId(i as u8);
        if !g.player(q).alive || !keep(g, q) {
            continue;
        }
        if matches!(event, "etb" | "landfall") && crate::engine::hooks::enter_silenced(g, q, kw.perm) {
            continue; // an opponent's Elesh Norn, Mother of Machines, or Hushbringer for a creature
        }
        let mut srcs = g.player(q).perms.clone();
        srcs.extend(land_sources(g, q)); // Phase 3: lands' compiled triggers, after the other permanents'
        if let Some(x) = kw.dying
            && g.perm(x).owner == q
            && !srcs.contains(&x)
        {
            // "when ~ dies" and "whenever ~ or another creature dies": a dying permanent's own abilities look back in
            // time (CR 603.10a); "another" is `trigger_matches`' `other` check
            srcs.push(x);
        }
        if event == "dies"
            && let Some(b) = g.cur_batch
        {
            // listeners that died earlier in this wipe see the deaths that come with them (CR 603.10a)
            for &(bb, x) in &g.batch_dead_listeners {
                if bb == b && g.perm(x).owner == q && !g.perm(x).on_bf && !g.perm(x).neutered && !srcs.contains(&x) {
                    srcs.push(x);
                }
            }
            // Whatever came into existence inside this wipe (a creature returned by undying, persist or Mikaeus, a token)
            // enters after the creatures die together, so it does not see their deaths: the dead object's look-back above is
            // the one that counts them (else a returned listener is counted twice). A batch number at or above the current
            // one is this wipe or one nested in it (numbers only grow); an older wipe's entrants were on the battlefield
            // before this one began and see it. The dying object itself keeps its own death.
            if !g.batch_entered.is_empty() {
                srcs.retain(|&s| Some(s) == kw.dying || !g.batch_entered.iter().any(|&(e, m)| m == s && e >= b));
            }
        }
        for src in srcs {
            let x = g.perm(src);
            let Some(cd) = x.cd else { continue };
            if x.neutered || !g.db.get(cd).has_dsl() || (x.phased && Some(src) != kw.dying) {
                continue;
            }
            for (idx, a) in abilities(g, cd).iter().enumerate() {
                let Ability::Triggered { event: ev, .. } = a else { continue };
                if ev != event {
                    continue;
                }
                let reps = trigger_copies(g, q, event, kw);
                let ctxs = trigger_matches(g, q, src, a, kw);
                let mut entries = vec![];
                for ctx in ctxs {
                    for k in 0..reps {
                        let act = TrigAct::Dsl { p: q, src, card: cd, idx: idx as u16, ctx: Box::new(ctx.clone()) };
                        entries.push(Trigger {
                            name: Some("trigger"),
                            known: true,
                            repeat: kw.repeat || k > 0, // one ctx per trigger: its first time is the original
                            ..Trigger::new(q, Some(src), act)
                        });
                    }
                }
                crate::engine::stack::queue_triggers(g, entries)?; // on the stack (or once the spell resolving is done)
                if g.over {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

/// a compiled trigger resolves: its effects
pub fn run_trigger(g: &mut Game, p: PlayerId, src: PermId, card: CardId, idx: u16, ctx: &DslCtx) -> Res {
    let ab = abilities(g, card);
    let effects = match &ab[idx as usize] {
        Ability::Triggered { effects, .. } => effects,
        _ => return Ok(()),
    };
    let mut ctx = ctx.clone();
    if ctx.locked && all_targets_gone(g, p, src, effects, &ctx) {
        return Ok(()); // CR 608.2b: with every target gone it does nothing
    }
    execute(g, p, effects, Some(src), &mut ctx, None, 0)
}

/// the target chosen as a locked ability went on the stack is no longer legal
fn all_targets_gone(g: &Game, p: PlayerId, src: PermId, effects: &[Effect], ctx: &DslCtx) -> bool {
    let cols = src_colors(g, Some(src), None);
    if let Some(m) = ctx.target
        && let Some(sel) = single_target(effects)
    {
        return !still_legal(g, p, m, sel.filter.as_ref(), Some(src), cols);
    }
    if let Some(c) = ctx.card_target
        && effects.iter().any(|e| e.kind == "regrow")
    {
        return !g.player(p).gy.contains(&c);
    }
    ctx.face.is_some() && players_from(g, p, Some("target_player"), ctx, cols).is_empty()
}

/// Event copies: Veyran for casts, Teysa for deaths and the enters copiers. Source extras come from the queue.
fn trigger_copies(g: &Game, q: PlayerId, event: &str, kw: &Fired) -> i32 {
    let mut n = 1;
    if event == "cast"
        && kw.caster == Some(q)
        && kw.spell.is_some_and(|c| g.db.get(c).instant || g.db.get(c).sorcery)
        && has(g, q, Tag::Veyran)
    {
        n += 1;
    }
    if event == "dies" {
        n += repl::trigger_copies(g, q, "dies", kw.perm);
    }
    if event == "etb" {
        n += crate::engine::hooks::enter_copies(g, q, kw.perm) as i32;
    }
    n
}

/// one ctx per time the ability triggers
fn trigger_matches(g: &mut Game, q: PlayerId, src: PermId, a: &Ability, kw: &Fired) -> Vec<DslCtx> {
    let Ability::Triggered { event, source, who, spell, nth, other, if_cast, min_pow, subtype, min_atk, color, .. } = a
    else {
        return vec![];
    };
    let (s, w) = (source.as_deref(), who.as_deref());
    let base = DslCtx::base();
    let mut out = vec![];
    match event.as_str() {
        "etb" | "dies" => {
            let Some(m) = kw.perm else { return out };
            let owner = kw.owner.unwrap_or(g.perm(m).owner);
            if s == Some("self") {
                if if_cast == &Some(true) && !kw.was_cast {
                    return out; // "when ~ enters, if you cast it"
                }
                if m == src {
                    out.push(DslCtx { event_perm: Some(m), ..base });
                }
                return out;
            }
            if !g.is_creature(m) || (other == &Some(true) && m == src) || min_pow.is_some_and(|v| epow(g, m) < v) {
                return out;
            }
            if color.as_deref().and_then(|c| c.chars().next()).is_some_and(|c| !colors_of(g, m).has(c)) {
                return out; // --- Tiers 4/5 (urza-yawgmoth): "another black creature" (Ayara)
            }
            // --- Tiers 1/2 (lathril): "an Elf you control dies", "another Elf you control enters"
            if let Some(t) = subtype.as_deref().filter(|t| !t.is_empty())
                && !(has_type(g, m, t) || (t == "warrior" && g.perm(m).warrior))
            {
                return out;
            }
            match s {
                Some("you_creature") if owner == q => out.push(DslCtx { event_perm: Some(m), ..base }),
                Some("opp_creature") if owner != q => {
                    out.push(DslCtx { event_perm: Some(m), event_player: Some(owner), ..base })
                }
                Some("any_creature") => out.push(DslCtx { event_perm: Some(m), ..base }),
                _ => {}
            }
        }
        "attack" => {
            let ctx = DslCtx { event_player: kw.defender, attack: true, atk_count: kw.attackers.len() as i32, ..base };
            if min_atk.is_some_and(|k| (kw.attackers.len() as u32) < k) {
                return out; // Tier 3 (aurelia): battalion, "attacks with three or more creatures"
            }
            match s {
                Some("self") if kw.attackers.contains(&src) => out.push(ctx),
                // --- Tiers 4/5 (krenko): "one or more Goblins you control attack" (General Kreat): one of that type
                Some("you_any")
                    if kw.player == Some(q)
                        && subtype.as_deref().is_some_and(|t| t != "warrior")
                        && !kw.attackers.iter().any(|&m| has_type(g, m, subtype.as_deref().unwrap_or(""))) => {}
                Some("you_any") if kw.player == Some(q) && !kw.attackers.is_empty() => out.push(ctx),
                Some("any_player") if !kw.attackers.is_empty() => out.push(ctx), // Tier 3 (aurelia): "a player attacks"
                Some("you_each") if kw.player == Some(q) => {
                    for &m in &kw.attackers {
                        // "whenever a Dragon you control attacks": each attacker of that type (a warrior token counts too)
                        if let Some(t) = subtype.as_deref().filter(|t| !t.is_empty())
                            && !(has_type(g, m, t) || (t == "warrior" && g.perm(m).warrior))
                        {
                            continue;
                        }
                        out.push(DslCtx { event_perm: Some(m), ..ctx.clone() });
                    }
                }
                Some("equipped") if kw.attackers.iter().any(|&m| g.perm(src).attached == Some(m)) => out.push(ctx),
                _ => {}
            }
        }
        "combat_damage" => {
            let m = kw.attacker;
            let mut ctx = DslCtx { event_player: kw.defender, event_perm: m, ..base };
            if let Some(d) = kw.dmg {
                // --- Tier 3 (korvold): "that many" is the damage dealt
                ctx.x = d;
                ctx.x_default = false;
            }
            match s {
                Some("self") if m == Some(src) => out.push(ctx),
                Some("you_creature") if m.is_some_and(|m| g.perm(m).owner == q) => {
                    let key = intern(&format!("cd{}{:p}{}", src.0, a as *const Ability, g.round));
                    if crate::engine::values::once_per_turn(g, q, key) {
                        out.push(ctx);
                    }
                }
                Some("equipped") if m.is_some() && g.perm(src).attached == m => out.push(ctx),
                _ => {}
            }
        }
        "cast" => {
            let (Some(caster), Some(c)) = (kw.caster, kw.spell) else { return out };
            if (w == Some("you") && caster != q) || (w == Some("opponent") && caster == q) {
                return out;
            }
            let d = g.db.get(c);
            let ok = match spell.as_deref().unwrap_or("any") {
                "instant_or_sorcery" => d.instant || d.sorcery,
                "noncreature" => !d.creature,
                "creature" => d.creature,
                "artifact" => d.types.has(Types::ARTIFACT),
                "enchantment" => d.types.has(Types::ENCHANTMENT),
                "legendary" => d.tag(Tag::Leg),
                _ => true,
            };
            if !ok || nth.is_some_and(|k| g.player(caster).spells_this_turn != k) {
                return out;
            }
            out.push(DslCtx { spell: Some(c), event_player: Some(caster), ..base });
        }
        "draw" | "upkeep" | "end_step" | "proliferate" => {
            let pl = kw.player;
            match w {
                Some("you") if pl == Some(q) => out.push(base),
                Some("opponent") if pl.is_some() && pl != Some(q) => out.push(DslCtx { event_player: pl, ..base }),
                Some("any") if event != "draw" => out.push(DslCtx { event_player: pl, ..base }),
                _ => {}
            }
        }
        "landfall" if kw.player == Some(q) => out.push(base),
        // --- Tiers 4/5 (heliod-zur): "whenever you gain life" (Ajani's Pridemate, Voice of the Blessed, Archangel of
        // Thune): fired by engine/life.rs `gain`, once per life-gain event
        "gain_life" => match w {
            Some("you") | None if kw.player == Some(q) => out.push(base),
            Some("opponent") if kw.player.is_some_and(|x| x != q) => {
                out.push(DslCtx { event_player: kw.player, ..base })
            }
            _ => {}
        },
        _ => {}
    }
    out
}

// ------------------------------------------------------------------ static abilities
/// (controller, source, ability) for every static or replacement ability of this kind on the battlefield
pub(crate) fn statics<'a>(
    g: &'a Game,
    kind: &'a str,
) -> impl Iterator<Item = (PlayerId, PermId, Arc<[Ability]>, usize)> + 'a {
    g.players.iter().filter(|q| q.alive).flat_map(move |q| {
        q.perms
            .iter()
            .copied()
            .chain(land_sources(g, q.id)) // Phase 3: lands' statics, after the other permanents'
            .filter_map(move |src| {
                let x = g.perm(src);
                let cd = x.cd?;
                if x.phased || x.neutered || x.owner != q.id {
                    return None;
                }
                let ab = &g.db.get(cd).abilities;
                if ab.is_empty() {
                    return None;
                }
                let idx: Vec<usize> =
                    ab.iter().enumerate().filter(|(_, a)| a.static_kind() == Some(kind)).map(|(i, _)| i).collect();
                if idx.is_empty() { None } else { Some((q.id, src, ab.clone(), idx)) }
            })
            .flat_map(|(q, src, ab, idx)| idx.into_iter().map(move |i| (q, src, ab.clone(), i)))
    })
}

/// Power and toughness changes beyond printed stats and counters (Python's `dsl.pt`): `chars::pt_changes`
pub fn pt(g: &Game, m: PermId) -> (i32, i32) {
    crate::engine::chars::pt_changes(g, m)
}

/// Does m have keyword kw (lower case)? Python's `dsl.has_kw`: `chars::has_keyword`
#[inline]
pub fn has_kw(g: &Game, m: PermId, kw: &str) -> bool {
    crate::engine::chars::has_keyword(g, m, kw)
}

const ETB_TAGS: [Tag; 19] = [
    Tag::Titan,
    Tag::Archon,
    Tag::Gray,
    Tag::Wurm,
    Tag::Rsd,
    Tag::Witness,
    Tag::Wall,
    Tag::Atraxa,
    Tag::Heir,
    Tag::Suntitan,
    Tag::Tokbig,
    Tag::Bowmasters,
    Tag::Skate,
    Tag::Mycoloth,
    Tag::Recruit,
    Tag::Prepare,
    Tag::Draw,
    Tag::Tok,
    Tag::Tut,
];

/// how much entering again is worth for card cd (blink choices)
pub fn etb_value(g: &Game, cd: CardId) -> i32 {
    let d = g.db.get(cd);
    let mut v = 2 * ETB_TAGS.iter().filter(|&&k| d.tag(k)).count() as i32;
    if d.tags.has(Tag::Rem) && d.tag(Tag::Etb) {
        v += 3;
    }
    for a in d.abilities.iter() {
        if let Ability::Triggered { event, source, .. } = a
            && event == "etb"
            && source.as_deref() == Some("self")
        {
            v += 3;
        }
    }
    v
}

/// colours m has protection from through auto-modeled equipment
pub fn protection(g: &Game, m: PermId) -> Colors {
    if !active(g) {
        return Colors::NONE;
    }
    let mut cols = Colors::NONE;
    for (_, src, ab, i) in statics(g, "equip_protection") {
        if let Ability::Static { colors, .. } = &ab[i]
            && g.perm(src).attached == Some(m)
        {
            cols = cols.union(Colors::from_letters(colors.as_deref().unwrap_or("")));
        }
    }
    cols
}

/// cost changes from static abilities (generic mana, + or -)
pub fn cost_delta(g: &Game, p: PlayerId, c: CardId) -> i32 {
    if !active(g) {
        return 0;
    }
    let d = g.db.get(c);
    let mut delta = 0;
    for (q, _, ab, i) in statics(g, "cost") {
        let Ability::Static { who, spell, amount, .. } = &ab[i] else { continue };
        let mine = who.as_deref() == Some("you") && q == p;
        let theirs = who.as_deref() == Some("opponents") && q != p;
        if !(mine || theirs) {
            continue;
        }
        let ok = match spell.as_deref().unwrap_or("any") {
            "instant_or_sorcery" => d.instant || d.sorcery,
            "noncreature" => !d.creature,
            "creature" => d.creature,
            "artifact" => d.types.has(Types::ARTIFACT),
            "enchantment" => d.types.has(Types::ENCHANTMENT),
            "legendary" => d.tag(Tag::Leg),
            // --- Tiers 1/2 (lightpaws): Transcendent Envoy, Starnheim Courser
            "aura" => d.has_subtype("aura"),
            "artifact_or_enchantment" => d.types.has(Types::ARTIFACT) || d.types.has(Types::ENCHANTMENT),
            "colorless_eldrazi" => crate::impls::colourless::colourless_eldrazi(d), // Eye of Ugin
            // --- Tier 3 (marwyn): the Medallions ("green spells you cast cost {1} less")
            "white" => d.colors.has('W'),
            "blue" => d.colors.has('U'),
            "black" => d.colors.has('B'),
            "red" => d.colors.has('R'),
            "green" => d.colors.has('G'),
            // --- Tiers 4/5 (urdragon): "Dragon spells you cast cost {1} less" (a creature type; changelings too)
            s if s.starts_with("sub_") => d.has_subtype(&s[4..]) || d.has_kw("changeling"),
            // --- Tiers 4/5 (heliod-zur): "white creature spells you cast cost {1} less" (Oketra's Monument)
            s if s.ends_with("_creature") => {
                d.creature && s.split('_').next().and_then(color_letter).is_some_and(|ch| d.colors.has(ch))
            }
            _ => true,
        };
        if ok {
            delta += amount.unwrap_or(0);
        }
    }
    delta
}

/// m's own toxic N (compiled from "toxic N" on its keyword line): poison counters to a player it deals combat
/// damage to, on top of the damage
pub fn toxic_amount(g: &Game, m: PermId) -> i32 {
    let x = g.perm(m);
    let Some(cd) = x.cd.filter(|_| !x.neutered) else { return 0 };
    g.db.get(cd)
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Static { kind, amount, .. } if kind == "toxic" => *amount,
            _ => None,
        })
        .sum()
}

/// "players can't gain life" statics of other players
pub fn no_lifegain(g: &Game, p: PlayerId) -> bool {
    active(g) && statics(g, "no_lifegain").any(|(q, ..)| q != p)
}

// --- Tier 3 (aurelia)
/// a keyword static whose filter names a type wider than creatures ("permanents you control have indestructible")
/// reaches noncreature permanents too
pub(crate) fn noncreature_ok(f: Option<&Filter>) -> bool {
    f.and_then(|f| f.kind.as_deref()).is_some_and(|k| k != "creature")
}

/// do p's lands have keyword kw from a "permanents you control have ..." static (Avacyn, Angel of Hope: lands are
/// not permanents in the engine, so land destruction asks here)
pub fn lands_have_kw(g: &Game, p: PlayerId, kw: &str) -> bool {
    active(g)
        && statics(g, "keyword").any(|(q, _, ab, i)| {
            q == p
                && matches!(&ab[i], Ability::Static { keyword, filter, .. }
                    if keyword.as_deref() == Some(kw)
                        && filter.as_ref().is_some_and(|f| f.kind.as_deref() == Some("permanent")
                            && f.controller.as_deref() == Some("you")))
        })
}

// ------------------------------------------------------------------ the AI's view: values and ability use
fn eff_value(kind: &str) -> f64 {
    match kind {
        "narset_dig" | "draw" => 1.3,
        "treasure" => 0.8,
        "clue" => 0.6,
        "gain_life" => 0.15,
        "amass" => 0.7,
        "proliferate" => 1.0,
        "poison" => 0.6, // per counter on each player it reaches: ten put a player out
        "extra_combat" => 3.0,
        "ring_tempt" => 0.8, // --- Tiers 4/5 (winota)
        "add_mana" => 0.5,
        "mill" => 0.1,
        "exile_library" => 8.0, // a library of one card: that player is out at the next draw but one
        _ => 0.3,
    }
}

/// how much these effects are worth to p now
pub fn value_of(g: &Game, p: PlayerId, effects: &[Effect], spell: Option<CardId>) -> f64 {
    let mut v = 0.0;
    for e in effects {
        let n = match &e.n {
            Some(Num::Int(k)) => *k as f64,
            None => 1.0,
            // --- Tiers 4/5 (krenko): a count of your creatures or of a creature type is read now (Goblin War
            // Strike, Massive Raid, Brightstone Ritual)
            Some(Num::Name(s)) if s.starts_with("type_") || s == "creatures_you_control" => {
                num(g, p, e.n.as_ref(), &DslCtx::default(), None) as f64
            }
            _ => 2.0,
        };
        let d = e.kind.as_str();
        match d {
            "destroy" | "exile" | "bounce" | "tuck" | "damage" => {
                let sel = e.what.clone().or_else(|| match &e.to {
                    Some(To::Sel(s)) => Some((**s).clone()),
                    _ => None,
                });
                let sel = sel.unwrap_or_default();
                match sel.sel.as_deref() {
                    Some("all") => {
                        let mut ms = select(g, p, &sel, true, &DslCtx::default(), None, spell);
                        ms.extend(all_typed_lands(g, p, &sel, None));
                        v +=
                            ms.iter().map(|&m| pval(g, m) * if g.perm(m).owner != p { 1.0 } else { -1.2 }).psum() / 2.0;
                    }
                    Some("player") if d == "damage" && per_player_n(e).is_some() => {
                        // each player's own count, yours against you; an opponent it kills is worth a lot
                        let f = per_player_n(e).unwrap();
                        let k = |q: PlayerId| (f(g, q) * e.mult.unwrap_or(1)) as f64;
                        for q in g.opps(p) {
                            v += 0.6 * k(q)
                                + if crate::engine::life::damage_kills(g, Some(p), None, q, k(q) as i32) {
                                    20.0
                                } else {
                                    0.0
                                };
                        }
                        v -= 0.9 * k(p)
                            + if crate::engine::life::damage_kills(g, Some(p), None, p, k(p) as i32) {
                                100.0
                            } else {
                                0.0
                            };
                    }
                    Some("player") | Some("any_target") if d == "damage" => {
                        v += 0.6
                            * n
                            * if sel.who.as_deref() == Some("each_opponent") { g.opps(p).count() as f64 } else { 1.0 };
                    }
                    _ => match choose_target(g, p, &sel, true, &DslCtx::default(), None, spell) {
                        None => v -= 1.0,
                        Some(t) if g.perm(t).owner == p => v -= pval(g, t) + 0.5, // it would hit your own permanent
                        Some(t) => v += pval(g, t) - 1.5,
                    },
                }
            }
            "token" => {
                let pw = match &e.pow {
                    Some(Num::Int(k)) => *k as f64,
                    _ => 1.0,
                };
                v += 0.7 * n * (pw + 0.5 * e.keywords.len() as f64);
            }
            "counters" => v += 0.4 * n,
            "blight" => v += 0.5 * n * g.opps(p).count() as f64, // --- Tiers 1/2 (lathril)
            "pump" => v += 0.3,
            "lose_life" => {
                v += 0.5
                    * n
                    * match e.who.as_deref() {
                        Some("each_opponent") => g.opps(p).count() as f64,
                        Some("you") => -0.3,
                        _ => 1.0,
                    }
            }
            "search" | "reanimate" | "regrow" => v += 3.0,
            "creature_backlash" => {
                // --- Tiers 4/5 (prosper): a point of life per creature, an opponent out worth a lot
                let n = |q: PlayerId| g.player(q).perms.iter().filter(|&&m| g.is_creature(m)).count() as i32;
                for q in g.opps(p) {
                    v += 0.15 * n(q) as f64
                        + if crate::engine::life::damage_kills(g, Some(q), None, q, n(q)) { 20.0 } else { 0.0 };
                }
                v -= 0.2 * n(p) as f64;
            }
            "sacrifice" => v += if e.who.as_deref() != Some("you") { 2.0 } else { -1.0 },
            "extra_land" => {
                // --- Tiers 1/2 (tatyova-teysa): worth the land cards in hand that the drops left this turn can't play
                let pl = g.player(p);
                let lands = pl.hand.iter().filter(|&&c| g.db.get(c).land).count() as f64;
                let left = (1 + crate::cardcode::extra_lands(g, p) + pl.extra_land_now) as f64 - pl.lands_played as f64;
                v += 0.3 + 1.2 * n.min((lands - left.max(0.0)).max(0.0));
            }
            "discard" => v += if e.who.as_deref() != Some("you") { 0.8 } else { -0.5 },
            "mill" if e.who.as_deref() == Some("target_player") => v += mill_value(g, p, n as i32),
            "modal" => {
                let mut ms: Vec<f64> = e.modes.iter().map(|m| value_of(g, p, m, spell)).collect();
                ms.sort_by(|a, b| b.total_cmp(a));
                v += ms.iter().take(e.choose.unwrap_or(1) as usize).copied().psum();
            }
            _ => v += eff_value(d) * if matches!(d, "draw" | "treasure" | "clue" | "add_mana") { n } else { 1.0 },
        }
    }
    v
}

/// PROVISIONAL (T3, untuned by any sim): what the AI counts for a mode whose effects are all "an opponent sacrifices"
/// (`who` each_opponent / target_opponent / target_player, a non-land filter): each opponent with something the filter
/// matches is worth SAC_MODE_HIT, plus SAC_MODE_LOSS_W x the value of their least valuable match (they choose). A mode
/// no opponent can obey is worth 0. Any other mode: `value_of`, unchanged (card_value and cast priority do not change)
const SAC_MODE_HIT: f64 = 2.0;
const SAC_MODE_LOSS_W: f64 = 0.1;

/// `mode_value` as the AI picks by it while its spell resolves: a mode that takes an opponent out of the game comes
/// first, one nothing can come of (no creature card to return, nobody with a card to discard) after every mode that
/// does something
fn pick_value(g: &Game, p: PlayerId, ms: &[Effect], spell: Option<CardId>, ctx: &DslCtx, cols: Colors) -> f64 {
    if let Some(c) = spell {
        if crate::ai::guards::mode_kill(g, p, c, ms).is_some() {
            return KILL_MODE;
        }
        if crate::ai::guards::comes_to_nothing(g, p, c, ms) {
            return EMPTY_MODE;
        }
    }
    mode_value(g, p, ms, spell, ctx, cols)
}

pub fn mode_value(g: &Game, p: PlayerId, ms: &[Effect], spell: Option<CardId>, ctx: &DslCtx, cols: Colors) -> f64 {
    let harm: i32 = ms.iter().map(|e| crate::ai::guards::harm_of(g, p, e, 0)).sum();
    if harm > 0 && !crate::ai::guards::can_pay_away(g, p, harm) {
        return LETHAL_MODE; // (Rankle's Prank: a mode that kills its caster is the last one picked)
    }
    let sac_only = !ms.is_empty()
        && ms.iter().all(|e| {
            e.kind == "sacrifice"
                && matches!(e.who.as_deref(), Some("each_opponent" | "target_opponent" | "target_player"))
                && e.filter.as_ref().is_none_or(|f| f.kind.as_deref() != Some("land"))
        });
    if !sac_only {
        return value_of(g, p, ms, spell);
    }
    let mut v = 0.0;
    for e in ms {
        let mut f = e.filter.clone().unwrap_or(Filter { kind: Some("creature".into()), ..Filter::default() });
        f.controller = None;
        for q in players_from(g, p, e.who.as_deref(), ctx, cols) {
            if q == p {
                continue;
            }
            let worst = g
                .player(q)
                .perms
                .iter()
                .copied()
                .filter(|&m| matches(g, q, m, Some(&f), None) && !crate::engine::values::no_sac(g, m))
                .map(|m| pval(g, m))
                .min_by(|a, b| a.total_cmp(b));
            if let Some(w) = worst {
                v += SAC_MODE_HIT + SAC_MODE_LOSS_W * w;
            }
        }
    }
    v
}

const LETHAL_MODE: f64 = -100.0;
const KILL_MODE: f64 = 100.0;
/// below any mode that does something, above one that hits its caster's own permanent
const EMPTY_MODE: f64 = -0.25;

/// 0-9 estimate of how good casting c is now (used when no hand-written priority exists)
pub fn card_value(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let d = g.db.get(c);
    let mut v = 0.0;
    if d.creature {
        let kws = [Tag::Fly, Tag::Dt, Tag::Lifelink, Tag::Trample, Tag::Haste].iter().filter(|&&k| d.tag(k)).count();
        v += 1.0 + 0.45 * d.pow as f64 + 0.3 * kws as f64;
    }
    for a in d.abilities.iter() {
        v += match a {
            Ability::Spell { effects } => value_of(g, p, effects, Some(c)),
            Ability::Triggered { event, source, effects, .. } => {
                let per = value_of(g, p, effects, None);
                per * if event == "etb" && source.as_deref() == Some("self") { 1.0 } else { 2.2 }
            }
            Ability::Activated { effects, .. } => 0.8 * value_of(g, p, effects, None),
            Ability::Loyalty { effects, .. } => 0.6 * value_of(g, p, effects, None),
            Ability::Static { kind, .. } if kind != "note" => 2.0,
            Ability::Replacement { .. } => 2.0,
            _ => 0.0,
        };
    }
    v.clamp(0.5, 9.0)
}

/// --- Tiers 1/2 (windgrace): the cards in p's hand of type t ("land", "creature", "artifact", "enchantment"), for a
/// typed discard cost
fn discard_typed(g: &Game, p: PlayerId, t: &str) -> Vec<CardId> {
    let ok = |c: CardId| {
        let d = g.db.get(c);
        match t {
            "land" => d.land,
            "creature" => d.creature,
            "artifact" => d.types.has(Types::ARTIFACT),
            "enchantment" => d.types.has(Types::ENCHANTMENT),
            _ => true,
        }
    };
    crate::engine::values::hand_proper(g, p).into_iter().filter(|&c| ok(c)).collect()
}

/// the mana of an activated ability's cost as p pays it from `src` (the activating permanent, not a card whose ability it
/// borrows): (generic, coloured symbols). An artifact's activated abilities cost less: {1} for each Forensic Gadgeteer p
/// controls and {2} for each Power Artifact on `src`, together never under one mana (`act_cost`). An {X} cost is left
/// alone (the X is chosen first, and paying less must not lower it). Power Artifact reduces only the plain generic part:
/// a cost with a hybrid, Phyrexian or other symbol among its coloured ones gets Gadgeteer's reduction as before and no more.
pub fn ability_mana(g: &Game, p: PlayerId, src: PermId, cost: &model::Cost) -> (u32, String) {
    ability_mana_with(g, p, src, cost, true)
}

/// `ability_mana`, with or without Power Artifact's part (what Forensic Gadgeteer alone charges, for a label's note)
fn ability_mana_with(g: &Game, p: PlayerId, src: PermId, cost: &model::Cost, aura: bool) -> (u32, String) {
    let (mut gn, pips) = cost.mana.as_deref().map(crate::engine::cast::parse_cost).unwrap_or((0, String::new()));
    if gn > 0 && cost.x.is_none() && crate::engine::values::ptypes(g, src).has(Types::ARTIFACT) {
        let colored = (!pips.is_empty()) as u32;
        gn = if aura && pips.chars().all(|c| "WUBRGC".contains(c)) {
            crate::impls::t45_urza_yawgmoth::act_cost(g, p, src, gn, colored)
        } else {
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, gn, colored)
        };
    }
    if crate::impls::t6_legends1::wild_mana(g, p, src) {
        // Agatha's Soul Cauldron: any colour pays a creature's abilities ({C} stays)
        let c = pips.matches('C').count();
        return (gn + (pips.len() - c) as u32, "C".repeat(c));
    }
    (gn, pips)
}

/// A person pays an ability's mana from the pool as the ability of `src`: mana restricted to abilities of its kind (Eldrazi
/// Temple's {C}{C} for a colourless Eldrazi, Secluded Courtyard's for a creature of the chosen type) may pay it. Restored
/// whatever the outcome.
fn pay_ability_cost(g: &mut Game, p: PlayerId, src: PermId, cost: &model::Cost, dry: bool) -> Res<bool> {
    let human = crate::human::is_human(g, p);
    let prev = human.then(|| g.player_mut(p).pool.spending.replace(crate::human::mana::Spending::Perm(src)));
    let paid = crate::engine::mana::for_ability(g, src, |g| pay_ability_cost_in(g, p, src, cost, dry));
    if let Some(prev) = prev {
        g.player_mut(p).pool.spending = prev;
    }
    paid
}

fn pay_ability_cost_in(g: &mut Game, p: PlayerId, src: PermId, cost: &model::Cost, dry: bool) -> Res<bool> {
    let (gn, pips) = ability_mana(g, p, src, cost);
    let x = g.perm(src);
    // CR 302.6: a sick creature without haste (printed, granted, Greaves, Shang-Chi, Elixir) can't pay a {T} cost
    if cost.tap == Some(true) && (x.tapped || crate::engine::combat::tap_sick(g, src)) {
        return Ok(false);
    }
    // (the AI keeps more than 5 life after it; a person may pay all they have)
    let ai = !crate::human::is_human(g, p);
    if cost.life.is_some_and(|l| !crate::engine::mana::can_pay_life(g, p, l) || ai && g.player(p).life <= l + 5) {
        return Ok(false);
    }
    if cost.discard.is_some_and(|k| (crate::engine::values::hand_count(g, p) as u32) < k) {
        return Ok(false);
    }
    // --- Tiers 1/2 (windgrace): "discard a land card": enough cards of that type in hand
    if let (Some(k), Some(t)) = (cost.discard, cost.discard_type.as_deref())
        && (discard_typed(g, p, t).len() as u32) < k
    {
        return Ok(false);
    }
    let mut fod = None;
    let mut human_pick: Option<(Vec<PermId>, String)> = None;
    if let Some(sac) = cost.sac.as_deref().filter(|&s| s != "self") {
        let f = Filter { kind: type_ok(g, src, sac).map(|_| sac.to_string()), ..Filter::default() };
        if crate::human::is_human(g, p) {
            // --- model-gaps-a4: a person chooses what is sacrificed (any permanent that fits; the AI gives up the least valuable)
            let all: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| m != src && matches(g, p, m, Some(&f), None) && !crate::engine::values::no_sac(g, m))
                .collect();
            if all.is_empty() {
                return Ok(false);
            }
            fod = Some(all[0]);
            human_pick = Some((all, format!("{}: sacrifice which {sac}?", g.perm(src).name)));
        }
        let fods: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                fod.is_none()
                    && m != src
                    && matches(g, p, m, Some(&f), None)
                    && (g.perm(m).token || pval(g, m) < 3.0)
                    && (!crate::ai::is_main(hand_key(g, p))
                        || (!g.perm(m).is_cmd
                            && !crate::engine::values::no_sac(g, m)
                            && !crate::impls::common::is_payoff(g, m)))
            })
            .collect();
        if fod.is_none() {
            // one the mana does not need (`reserve::hold_taken`)
            let taps = cost.tap == Some(true);
            g.perm_mut(src).tapped |= taps;
            let mut spare = vec![];
            for &m in &fods {
                if reserve::can_pay_sparing(g, p, gn, &pips, &[m])? {
                    spare.push(m);
                }
            }
            if taps {
                g.perm_mut(src).tapped = false; // it was untapped (checked above)
            }
            let Some(f0) = min_by(&spare, |m| pval(g, m)) else { return Ok(false) };
            fod = Some(f0);
        }
    }
    if cost.other.is_some() || cost.tap_other.is_some() || cost.energy.is_some() {
        return Ok(false);
    }
    // Phase 3: a land whose ability costs {T} can't also tap for the mana that pays it
    let land = g.player(p).lands.contains(&src);
    let land_tap = land && cost.tap == Some(true);
    // and a mana rock or creature whose ability costs {T} (Relic of Sauron's loot) can't tap for the mana that pays it:
    // count it as tapped while the cost is checked and paid (it is untapped here, checked above)
    let self_tap = !land && cost.tap == Some(true);
    let can = |g: &mut Game, n: u32| {
        if land_tap {
            crate::impls::lands::can_pay_without(g, p, src, n, &pips)
        } else if self_tap {
            g.perm_mut(src).tapped = true;
            let ok = can_pay(g, p, n, &pips, false);
            g.perm_mut(src).tapped = false;
            ok
        } else {
            can_pay(g, p, n, &pips, false)
        }
    };
    // what the rest of the cost takes (the permanent sacrificed, the cards discarded) is not used up by paying its
    // mana (`reserve::hold_taken`); a person chooses once the mana is in the pool
    let human = crate::human::is_human(g, p);
    let hold = |g: &mut Game, n: u32| -> Res<Option<Held>> {
        // (a person pays from the pool: what was tapped or sacrificed for it is gone before they choose)
        if human || (fod.is_none() && cost.discard.is_none()) {
            return Ok(Some(Held::default()));
        }
        let takes = Held { perms: fod.into_iter().collect(), ..Held::default() };
        let taps = cost.tap == Some(true);
        g.perm_mut(src).tapped |= taps;
        let held = reserve::hold_taken(g, p, n, &pips, takes, |g| {
            fod.is_none_or(|f| g.perm(f).on_bf)
                && cost.discard.is_none_or(|k| match cost.discard_type.as_deref() {
                    Some(t) => discard_typed(g, p, t).len() >= k as usize,
                    None => crate::engine::values::hand_count(g, p) >= k as usize,
                })
        });
        if taps {
            g.perm_mut(src).tapped = false; // it was untapped (checked above)
        }
        held
    };
    let mut gn = gn;
    if let Some(k) = cost.x.filter(|&k| k > 0) {
        // an {X} cost: the largest X the mana pays (at least 1: X = 0 does nothing worth a card)
        // (never so large that an ability that hurts its controller kills them)
        let top = if crate::human::is_human(g, p) { 30 } else { crate::ai::guards::x_cap(g, p, src, cost) };
        let fits = |g: &mut Game, n: u32| can(g, n) && matches!(hold(g, n), Ok(Some(_)));
        let xv = (1..=top).take_while(|&x| fits(&mut *g, gn + k * x)).last().unwrap_or(0);
        if xv == 0 {
            return Ok(false);
        }
        gn += k * xv;
        LAST_X.with(|c| c.set(xv as i32));
    }
    let payable =
        can(g, gn) && !crate::engine::mana::ability_payments(g, p, gn, &pips, cost.life.unwrap_or(0), false).is_empty();
    if !payable {
        return Ok(false);
    }
    let Some(held) = hold(g, gn)? else { return Ok(false) };
    if dry {
        return Ok(true);
    }
    // --- model-gaps-a4: the person's choice of what to sacrifice, once the cost is known payable
    if let Some((all, what)) = human_pick {
        match crate::human::cards::pick_perm(g, p, "choose", &what, &all, Some("cancel"))? {
            Some(m) => fod = Some(m),
            None => return Ok(false),
        }
    }
    let life = cost.life.unwrap_or(0);
    let paid = reserve::holding(g, p, held, |g| -> Res<bool> {
        if land_tap || self_tap {
            g.perm_mut(src).tapped = true;
            let paid = crate::engine::mana::pay_ability(g, p, gn, &pips, life, false);
            g.perm_mut(src).tapped = false; // the {T} cost below taps it, with its tap triggers
            paid
        } else {
            crate::engine::mana::pay_ability(g, p, gn, &pips, life, false)
        }
    })?;
    if !paid {
        return Ok(false);
    }
    if cost.tap == Some(true) {
        g.perm_mut(src).tapped = true;
        crate::impls::t0_captain::became_tapped(g, src); // Captain America, Living Legend
        crate::impls::t3_marwyn::on_tapped(g, src)?; // --- Tier 3 (marwyn): Dionus, Legolas
    }
    if let Some(l) = cost.life {
        lose_life(g, p, l, Some(p), "other", None)?;
    }
    if let Some(k) = cost.discard {
        match cost.discard_type.as_deref() {
            Some(t) => {
                // all k chosen first (each choice sees the hand without the earlier ones), then one discard event
                let cs = zones::choose_discards(g, p, k as usize, |g, _| {
                    let cs = discard_typed(g, p, t);
                    min_by(&cs, |c| crate::engine::tutors::card_worth(g, p, c, false))
                });
                zones::discard_cards(g, p, &cs)?;
            }
            None => crate::engine::cast::discard_worst(g, p, k)?,
        }
    }
    LAST_SAC_MV.with(|c| c.set(fod.map_or(0, |f| crate::engine::values::mv_of(g, f) as i32)));
    if let Some(f) = fod {
        zones::die(g, f, "sac")?;
    }
    if cost.sac.as_deref() == Some("self") {
        if land {
            crate::impls::lands::sac_land(g, p, src)?; // Phase 3: a land with "sacrifice it" goes as lands do
        } else {
            zones::die(g, src, "sac")?;
        }
    }
    Ok(true)
}

/// an effect with its "X" amounts read as the X paid (for valuing an {X} ability before it is activated)
fn x_paid(mut e: Effect, x: i32) -> Effect {
    let fix = |n: &mut Option<Num>| {
        if matches!(n, Some(Num::Name(s)) if s == "X") {
            *n = Some(Num::Int(x));
        }
    };
    fix(&mut e.n);
    fix(&mut e.pow);
    fix(&mut e.tgh);
    e.modes = e.modes.into_iter().map(|m| m.into_iter().map(|f| x_paid(f, x)).collect()).collect();
    e
}

/// (this turn, player): activated abilities count per turn per player, loyalty once a turn
fn round_stamp(g: &Game, _p: PlayerId) -> crate::state::TurnStamp {
    g.turn_stamp()
}

/// The AI's value of activating a compiled activated ability now, or None when it never would (a land's channel, a
/// sacrifice for mana nobody waits for, the per-round cap, a cost it can't pay). `key` is the ability's slot in
/// `Player::act_uses` for `src` (its index, or Marvin's borrowed slot), `land` whether the card is a land.
#[allow(clippy::too_many_arguments)]
fn activated_utility(
    g: &mut Game,
    p: PlayerId,
    src: PermId,
    key: u16,
    land: bool,
    (cost, effects, sorcery, once, ai_min): (&model::Cost, &[Effect], Option<bool>, Option<bool>, Option<f64>),
    sorcery_ok: bool,
    stamp: crate::state::TurnStamp,
) -> Res<Option<f64>> {
    if land && channel(cost) {
        return Ok(None); // a land's channel ability is used from the hand
    }
    if sorcery == Some(true) && !sorcery_ok {
        return Ok(None);
    }
    if !g.perm(src).tapped
        && effects
            .iter()
            .all(|e| e.kind == "untap" && e.what.as_ref().is_some_and(|s| s.sel.as_deref() == Some("self")))
    {
        return Ok(None); // Basalt Monolith's {3}: untap, on an untapped one, would only spend the mana
    }
    if effects.iter().all(|e| e.kind == "add_mana") && cost.sac.is_some() {
        return Ok(None); // sacrificing for mana nobody is waiting to spend: never proactive
    }
    // The AI's work cap spans opponents' turns; a printed once-per-turn restriction uses the actual turn.
    let stamp = if once == Some(true) { stamp } else { g.stamp_of(p) };
    let uses = g.player(p).act_uses.get(&(src, key)).copied();
    let tap_only = cost.mana.is_none() && cost.sac.is_none() && cost.life.is_none() && cost.discard.is_none();
    let cap = if tap_only { 8 } else { 3 }; // tap-only abilities (untap engines) can recur
    if let Some((st, k)) = uses
        && st == stamp
        && (once == Some(true) || k >= cap)
    {
        return Ok(None);
    }
    if !pay_ability_cost(g, p, src, cost, true)? {
        return Ok(None);
    }
    // an {X} cost: valued at the X the mana pays now; at the end of the turn before yours the mana
    // would go unused, so only the fixed part of the cost counts
    let xv = if cost.x.is_some() { LAST_X.with(|c| c.take()) } else { 0 };
    let with_x: Vec<Effect>;
    let effects: &[Effect] = if xv > 0 {
        with_x = effects.iter().cloned().map(|e| x_paid(e, xv)).collect();
        &with_x
    } else {
        effects
    };
    let x_cost = if sorcery_ok { 0.25 * (cost.x.unwrap_or(0) as i32 * xv) as f64 } else { 0.0 };
    let mut cost_v: f64 =
        0.25 * cost.mana.as_deref().unwrap_or("").chars().map(|ch| ch.to_digit(10).unwrap_or(1) as f64).psum();
    if cost.sac.as_deref() == Some("self") {
        cost_v += 1.5;
    }
    cost_v += x_cost;
    let mut u = value_of(g, p, effects, None) - cost_v;
    if let Some(mn) = ai_min {
        u = u.max(mn); // card data can insist the AI uses it
    }
    Ok(Some(u))
}

/// the activated, loyalty and equip abilities of p's compiled permanents, as choices for the AI
pub fn ability_options(g: &mut Game, p: PlayerId, sorcery_ok: bool) -> Res<Vec<crate::hooks::Opt>> {
    use crate::hooks::{Action, Opt};
    let mut out = vec![];
    if !active(g) {
        return Ok(out);
    }
    if sorcery_ok {
        out.extend(equip_options(g, p));
    }
    let stamp = round_stamp(g, p);
    // Phase 3: p's lands after p's other permanents, but not those whose abilities run through another path: a
    // fetch land (the f tag: turn::crack_fetch) and a land whose card code offers its plays (land_options)
    let lands: Vec<PermId> = land_sources(g, p)
        .filter(|&l| {
            let c = g.perm(l).card();
            !g.db.get(c).tag(Tag::F) && g.registry.get(c).is_none_or(|i| i.land_options.is_none())
        })
        .collect();
    let mut srcs = g.player(p).perms.clone();
    srcs.extend(lands);
    for src in srcs {
        let x = g.perm(src);
        let Some(cd) = x.cd else { continue };
        if x.phased || !g.db.get(cd).has_dsl() || crate::engine::values::stopped(g, &g.db.get(cd).name) {
            continue; // (Disruptor Flute)
        }
        if crate::cardcode::ability_locked(g, src, p) {
            continue;
        }
        let name = g.db.get(cd).name.to_string();
        let land = g.db.get(cd).land;
        for (i, a) in abilities(g, cd).iter().enumerate() {
            match a {
                Ability::Activated { cost, effects, sorcery, once, ai_min } => {
                    if let Some(u) = activated_utility(
                        g,
                        p,
                        src,
                        i as u16,
                        land,
                        (cost, effects, *sorcery, *once, *ai_min),
                        sorcery_ok,
                        stamp,
                    )? {
                        out.push(Opt {
                            utility: u,
                            label: format!("{name} ability"),
                            act: Some(Action::Dsl { src, idx: i as u16 }),
                        });
                    }
                }
                Ability::Loyalty { loyalty, effects } if sorcery_ok => {
                    if g.perm(src).loyalty_used == Some(stamp) {
                        continue;
                    }
                    let loy = match g.perm(src).loyalty {
                        Some(l) => l,
                        None => {
                            let l = g.db.get(cd).start_loyalty.unwrap_or(3);
                            g.perm_mut(src).loyalty = Some(l);
                            l
                        }
                    };
                    if loy + loyalty < 0 || loyalty_gy_pool(g, p, src, effects).is_some_and(|x| x.is_empty()) {
                        continue;
                    }
                    let u = value_of(g, p, effects, None) + 0.3 * *loyalty as f64;
                    out.push(Opt {
                        utility: u,
                        label: format!("{name} {loyalty:+}"),
                        act: Some(Action::Loyalty { src, idx: i as u16 }),
                    });
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

/// The compiled activated abilities of p's permanent src a person can use now (practice mode): (label, index for
/// `activate`). Sorcery-speed ones only on p's own turn; whether the cost can be paid is checked when activated (from
/// the person's pool), so an ability shows even before its mana is in the pool.
pub fn human_abilities(g: &Game, p: PlayerId, src: PermId) -> Vec<(String, u16)> {
    let x = g.perm(src);
    let Some(cd) = x.cd else { return vec![] };
    if !active(g) || x.phased || !g.db.get(cd).has_dsl() || crate::cardcode::ability_locked(g, src, p) {
        return vec![];
    }
    let mut out = vec![];
    for (i, a) in abilities(g, cd).iter().enumerate() {
        let Ability::Activated { cost, effects, sorcery, .. } = a else { continue };
        if *sorcery == Some(true) && g.active != Some(p) {
            continue;
        }
        out.push((
            format!(
                "{}: {}{}",
                cost_text(g, p, src, cost),
                effects_text(effects),
                if aura_reduces(g, p, src, cost) { " (reduced by Power Artifact)" } else { "" }
            ),
            i as u16,
        ));
    }
    out
}

/// the text of card `from`'s activated ability `idx` as permanent `src` would activate it (a borrowed ability)
pub fn ability_label(g: &Game, p: PlayerId, src: PermId, from: CardId, idx: u16) -> String {
    match abilities(g, from).get(idx as usize) {
        Some(Ability::Activated { cost, effects, .. }) => {
            format!("{}: {}", cost_text(g, p, src, cost), effects_text(effects))
        }
        _ => String::new(),
    }
}

/// does a Power Artifact on `src` make this ability's mana cost less (than Forensic Gadgeteer alone does)
fn aura_reduces(g: &Game, p: PlayerId, src: PermId, cost: &model::Cost) -> bool {
    crate::impls::power_artifact::count_on(g, src) > 0
        && ability_mana_with(g, p, src, cost, true) != ability_mana_with(g, p, src, cost, false)
}

/// the mana p pays for src's compiled ability `idx` now, as text ("{1}"): the cost after every reduction (Forensic
/// Gadgeteer, Power Artifact), for a prompt that names it. None: no such activated ability, or it has no mana in its cost.
pub fn ability_mana_text(g: &Game, p: PlayerId, src: PermId, idx: u16) -> Option<String> {
    let cd = g.perm(src).cd?;
    let ab = abilities(g, cd);
    let Ability::Activated { cost, .. } = ab.get(idx as usize)? else { return None };
    cost.mana.as_ref()?;
    let (gn, pips) = ability_mana(g, p, src, cost);
    Some(crate::human::mana::cost_text(gn, &pips))
}

/// "{2}, {T}, sacrifice it" from a compiled cost: the printed mana, or while a Power Artifact is on `src` the mana after it
fn cost_text(g: &Game, p: PlayerId, src: PermId, cost: &model::Cost) -> String {
    let mut parts = vec![];
    if let Some(m) = cost.mana.as_deref() {
        let (gn, pips) = if crate::impls::power_artifact::count_on(g, src) > 0 {
            ability_mana(g, p, src, cost)
        } else {
            crate::engine::cast::parse_cost(m)
        };
        let xs = "{X}".repeat(cost.x.unwrap_or(0) as usize);
        let mut s = if gn > 0 || (pips.is_empty() && xs.is_empty()) { format!("{{{gn}}}") } else { String::new() };
        s.insert_str(0, &xs);
        for ch in pips.chars() {
            s.push_str(&format!("{{{ch}}}"));
        }
        parts.push(s);
    }
    if cost.tap == Some(true) {
        parts.push("{T}".into());
    }
    match cost.sac.as_deref() {
        Some("self") => parts.push("sacrifice it".into()),
        Some(k) => parts.push(format!("sacrifice a {k}")),
        None => {}
    }
    if let Some(l) = cost.life {
        parts.push(format!("pay {l} life"));
    }
    if let Some(k) = cost.discard {
        match cost.discard_type.as_deref() {
            Some(t) => parts.push(format!("discard {k} {t}")), // --- Tiers 1/2 (windgrace)
            None => parts.push(format!("discard {k}")),
        }
    }
    if parts.is_empty() { "{0}".into() } else { parts.join(", ") }
}

/// a short reading of compiled effects ("search", "draw") for an ability's label
fn effects_text(effects: &[model::Effect]) -> String {
    let words: Vec<String> = effects.iter().map(|e| e.kind.replace('_', " ")).collect();
    if words.is_empty() { "its effect".into() } else { words.join(", then ") }
}

/// p activates src's compiled ability idx (an option from ability_options); false if it can't now
pub fn activate(g: &mut Game, p: PlayerId, src: PermId, idx: u16) -> Res<bool> {
    let Some(cd) = g.perm(src).cd else { return Ok(false) };
    activate_ability(g, p, src, cd, idx, idx)
}

/// the activation itself: ability `idx` of card `cd` (src's own, or one Marvin borrows), counted in `act_uses` under `key`
fn activate_ability(g: &mut Game, p: PlayerId, src: PermId, cd: CardId, idx: u16, key: u16) -> Res<bool> {
    let ab = abilities(g, cd);
    let Ability::Activated { cost, effects, once, .. } = &ab[idx as usize] else { return Ok(false) };
    if g.locks_used
        && !effects.iter().all(|e| e.kind == "add_mana")
        && (crate::engine::cast::abilities_locked(g, p) || crate::engine::cast::split_second_up(g))
    {
        return Ok(false); // Abeyance, split second: no non-mana abilities
    }
    if !g.perm(src).on_bf || g.perm(src).owner != p || !pay_ability_cost(g, p, src, cost, false)? {
        return Ok(false);
    }
    let sacrificed_mv = LAST_SAC_MV.with(|c| c.take()); // before the stack window runs other costs
    let paid_x = if cost.x.is_some() { LAST_X.with(|c| c.take()) } else { 0 };
    let stamp = if *once == Some(true) { round_stamp(g, p) } else { g.stamp_of(p) };
    let e = g.player_mut(p).act_uses.entry((src, key)).or_insert((stamp, 0));
    *e = if e.0 == stamp { (stamp, e.1 + 1) } else { (stamp, 1) };
    crate::glog!(g, "  {} activates {}", g.player(p).name, g.perm(src).name);
    let mut dctx = DslCtx { sacrificed_mv, ..DslCtx::base() };
    if cost.x.is_some() {
        (dctx.x, dctx.x_default) = (paid_x, false);
    }
    if !effects.iter().all(|e| e.kind == "add_mana") {
        // --- card-models-2: on the stack as an object: its single target is chosen now (and may be changed), and a
        // copy of it (Peter Parker's Camera) resolves first, choosing its targets anew. Mana abilities skip the stack.
        let slot = ability_slot(g, cd, idx);
        let (target, face) = ability_pick(g, p, slot.as_ref(), dctx.x, src)?;
        dctx.locked = slot.is_some();
        let ctx = Ctx { target, face, announced: slot.is_some(), dsl_ab: Some((cd, idx)), ..Ctx::default() };
        let r = crate::engine::stack::ability_window_ex(g, p, Some(src), "ability", None, ctx)?;
        for _ in 0..r.copies {
            let mut copy = DslCtx { target: None, locked: false, ..dctx.clone() };
            execute(g, p, effects, Some(src), &mut copy, None, 0)?;
        }
        if r.copies > 0 && r.resolves {
            let nm = g.perm(src).name.to_string(); // Rings of Brighthearth: priority before the original resolves
            crate::human::human::copies_priority(g, p, &nm)?;
        }
        if !r.resolves {
            return Ok(true); // countered
        }
        if let Some(s) = &slot {
            if target_illegal(g, p, s, r.target, r.face, src) {
                return Ok(true); // its only target is gone or illegal: it does nothing (CR 608.2b)
            }
            (dctx.target, dctx.face) = (r.target, r.face);
        }
    }
    execute(g, p, effects, Some(src), &mut dctx, None, 0)?;
    flush_held_triggers(g)?;
    Ok(true)
}

/// the end of an ability resolved at top level: what its counters triggered (Wildwood Scourge) goes on the stack now, not
/// at some later window (CR 603.3)
fn flush_held_triggers(g: &mut Game) -> Res {
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// the cards a "reanimate" effect of p's may take, each with its owner
fn reanimate_pool(g: &Game, p: PlayerId, e: &Effect, f: &Filter, own: Option<CardId>) -> Vec<(CardId, PlayerId)> {
    let seats: Vec<PlayerId> =
        if e.from.as_deref() == Some("any") { std::iter::once(p).chain(g.opps(p)).collect() } else { vec![p] };
    seats
        .into_iter()
        .flat_map(|q| g.player(q).gy.iter().copied().map(move |c| (c, q)))
        .filter(|&(c, _)| card_matches_except(g, c, Some(f), own))
        .collect()
}

/// the AI's card among them
fn reanimate_best(g: &Game, pool: &[(CardId, PlayerId)]) -> Option<(CardId, PlayerId)> {
    pool.iter()
        .max_by(|a, b| {
            let (x, y) = (g.db.get(a.0), g.db.get(b.0));
            (x.bomb, x.pow, x.cmc).cmp(&(y.bomb, y.pow, y.cmc))
        })
        .copied()
}

/// the cards a loyalty ability of the ability language may target in graveyards (Nicol Bolas, the Arisen -4); `None`:
/// it targets none
fn loyalty_gy_pool(g: &Game, p: PlayerId, src: PermId, effects: &[Effect]) -> Option<Vec<(CardId, PlayerId)>> {
    let e = effects.iter().find(|e| e.kind == "reanimate" && e.all != Some(true))?;
    let f = e.filter.clone().unwrap_or(Filter { kind: Some("creature".into()), ..Filter::default() });
    Some(reanimate_pool(g, p, e, &f, g.perm(src).cd))
}

/// p uses planeswalker src's loyalty ability idx
pub fn use_loyalty(g: &mut Game, p: PlayerId, src: PermId, idx: u16) -> Res<bool> {
    let Some(cd) = g.perm(src).cd else { return Ok(false) };
    let ab = abilities(g, cd);
    let Ability::Loyalty { loyalty, effects } = &ab[idx as usize] else { return Ok(false) };
    let stamp = round_stamp(g, p);
    if g.perm(src).loyalty_used == Some(stamp) || !g.perm(src).on_bf {
        return Ok(false);
    }
    // a target card in a graveyard is chosen as the ability is activated (CR 602.2b): without one it can't be
    let card = match loyalty_gy_pool(g, p, src, effects) {
        None => None,
        Some(pool) if pool.is_empty() => return Ok(false),
        Some(pool) if crate::human::is_human(g, p) => {
            let labels: Vec<String> = pool
                .iter()
                .map(|&(c, q)| {
                    let l = crate::human::choices::card_label(g, c);
                    if q == p { l } else { format!("{l} ({})", g.player(q).name) }
                })
                .collect();
            let pr = format!("{}: return which card to the battlefield?", g.perm(src).name);
            match crate::human::choices::choose(g, p, "target", &pr, &labels, Some("cancel"), None)? {
                Some(k) => Some(pool[k]),
                None => return Ok(true), // (cancelled: nothing is paid)
            }
        }
        Some(pool) => reanimate_best(g, &pool),
    };
    let loyalty = if *loyalty > 0 {
        repl::counters(g, p, On::Perm(src), Ctr::Loyalty, *loyalty, Path::VORINCLEX)
    } else {
        *loyalty
    };
    let x = g.perm_mut(src);
    x.loyalty_used = Some(stamp);
    x.loyalty = Some(x.loyalty.unwrap_or(0) + loyalty);
    crate::glog!(g, "  {} uses {} ({:+})", g.player(p).name, g.perm(src).name, loyalty);
    // --- card-models-2: a stack object like `activate`'s (single target, copies)
    let slot = ability_slot(g, cd, idx);
    let (target, face) = ability_pick(g, p, slot.as_ref(), 0, src)?;
    let ctx = Ctx {
        target,
        face,
        announced: slot.is_some(),
        dsl_ab: Some((cd, idx)),
        cards: card.iter().map(|x| x.0).collect(),
        rean_src: card.map(|x| x.1),
        ..Ctx::default()
    };
    let r = crate::engine::stack::ability_window_ex(g, p, Some(src), &format!("{loyalty:+}"), None, ctx)?;
    for _ in 0..r.copies {
        execute(g, p, effects, Some(src), &mut DslCtx::base(), None, 0)?;
    }
    if r.copies > 0 && r.resolves {
        let nm = g.perm(src).name.to_string();
        crate::human::human::copies_priority(g, p, &nm)?;
    }
    if !r.resolves {
        return Ok(true);
    }
    let locked = slot.is_some();
    let mut dctx = DslCtx { target: r.target, face: r.face, locked, aimed_card: card, ..DslCtx::base() };
    if slot.as_ref().is_none_or(|s| !target_illegal(g, p, s, r.target, r.face, src)) {
        execute(g, p, effects, Some(src), &mut dctx, None, 0)?;
    }
    flush_held_triggers(g)?;
    if g.perm(src).loyalty.unwrap_or(0) <= 0 && g.perm(src).on_bf {
        // --- urdragon: a transformed walker (Nicol Bolas, the Arisen) goes to the graveyard as its front face
        let back = g.perm(src).phys.unwrap_or(cd);
        zones::leave(g, src)?;
        g.player_mut(p).gy.push(back);
    }
    Ok(true)
}

/// how much better (in `equip_options` score) a creature must be to take an Equipment off its current holder
const MOVE_MARGIN: f64 = 2.0;

/// attach unattached auto-modeled equipment ("Equip {N}") to the creature that will use it best
pub fn equip_options(g: &Game, p: PlayerId) -> Vec<crate::hooks::Opt> {
    use crate::hooks::{Action, Opt};
    let mut out = vec![];
    for &src in &g.player(p).perms {
        let x = g.perm(src);
        let Some(cd) = x.cd else { continue };
        let d = g.db.get(cd);
        // --- plan-files-3: a plan's equip for Equipment whose equip is card code only (Champion's Helm)
        let extra = if d.has_dsl() {
            None
        } else {
            crate::ai::plan_data::equip_extra(g, p, &d.name).or_else(|| manual_equip(g, p, &d.tags))
        };
        // (Boots and Skullclamp are equipped by their own code: ai/pool.rs)
        if (!d.has_dsl() && extra.is_none()) || d.tags.str(Tag::Prot) == Some("boots") || d.tags.has(Tag::Clamp) {
            continue;
        }
        let Some(n) = d
            .abilities
            .iter()
            .find_map(|a| match a {
                Ability::Static { kind, mana, .. } if kind == "equip_cost" => Some(mana.unwrap_or(2)),
                _ => None,
            })
            .or(extra.map(|x| x[0]))
        else {
            continue;
        };
        if x.attached.is_some_and(|t| g.perm(t).on_bf && g.perm(t).owner == p && !g.perm(t).phased)
            && !crate::ai::plan_data::equip_moves(g, p, src)
        {
            continue;
        }
        if crate::engine::values::stopped(g, &d.name) {
            continue; // Disruptor Flute stops equip
        }
        // an Equipment that lends mana (Paradise Mantle) is for a creature that has none; a non-attacker is welcome
        let lends_mana = crate::engine::mana::equip_mana(d);
        if lends_mana && crate::engine::values::has(g, p, Tag::Rite) {
            continue; // every creature has the ability already
        }
        let cands: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                g.is_creature(m)
                    && !g.perm(m).phased
                    && (!g.perm(m).noatk || lends_mana)
                    && !(lends_mana
                        && g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Dork) || g.db.get(c).tag(Tag::Rock)))
                    && !untargetable(g, m)
                    && crate::engine::stack::may_equip(g, p, src, m)
                    && x.attached != Some(m)
                    && !crate::impls::t6_copies::is_image(g, m) // --- card-models-2
            })
            .collect();
        let base = n;
        let cands: Vec<PermId> = cands
            .into_iter()
            .filter(|&m| can_pay(g, p, crate::impls::cloud::equip_cost(g, p, src, m, base), "", false))
            .collect(); // equip cost changes (cloud.rs)
        if cands.is_empty() {
            continue;
        }
        let score = |m: PermId| {
            let y = g.perm(m);
            if lends_mana {
                // the creature that loses least by tapping: it does not attack, or hits least; not summoning sick
                return if y.noatk { 2.0 } else { -0.3 * epow(g, m) as f64 }
                    - if crate::engine::combat::tap_sick(g, m) { 3.0 } else { 0.0 };
            }
            let flies = y.fly || has_kw(g, m, "flying");
            (if y.army { 3.0 } else { 0.0 }) + if flies { 2.0 } else { 0.0 } + 0.3 * epow(g, m) as f64
                - if y.sick { 1.0 } else { 0.0 }
                + crate::ai::plan_data::equip_holder_bonus(g, p, m)
                + crate::impls::tymna_cards::equip_holder_value(g, p, src, m)
        };
        let best = max_by(&cands, score).unwrap();
        // moving a worn piece: only to a clearly better holder (else it ping-pongs between equals)
        if let Some(cur) = x.attached.filter(|&t| g.perm(t).on_bf && g.perm(t).owner == p && !g.perm(t).phased)
            && score(best) < score(cur) + MOVE_MARGIN
        {
            continue;
        }
        let n = crate::impls::cloud::equip_cost(g, p, src, best, base);
        let bonus: i32 = d
            .abilities
            .iter()
            .filter_map(|a| match a {
                Ability::Static { kind, pow, .. } if kind == "equip_bonus" => *pow,
                _ => None,
            })
            .ssum()
            + extra.map_or(0, |x| x[1] as i32);
        let trig = d
            .abilities
            .iter()
            .filter(|a| matches!(a, Ability::Triggered { source: Some(s), .. } if s == "equipped"))
            .count();
        let u = 2.5 + 0.5 * bonus as f64 + 2.0 * trig as f64 - 0.3 * n as f64
            // Forge Anew: the free equip goes to the dearest
            + if crate::impls::cloud::forge_free(g, p) {
                0.3 * crate::impls::cloud::equip_cost_full(g, p, src, best, base) as f64
            } else {
                0.0
            }
            + crate::ai::plan_data::equip_utility(g, p, best)
            + crate::impls::tymna_cards::equip_utility_value(g, p, src, best);
        out.push(Opt {
            utility: u,
            label: format!("equip {}", d.name),
            act: Some(Action::Equip { src, target: best, n }),
        });
    }
    out
}

/// --- generic-paths (2026-11-01): the equip of an Equipment whose card has no compiled equip ability, only its tag:
/// [cost, the +N power the equip's utility counts], as printed (practice mode's table, `human::legal::equip_cost`):
/// the Swords {2} (Sword of Feast and Famine +2/+2), Conqueror's Flail {2} (+1/+1 a colour, counted as one), Sword
/// of the Animist {2} (+1/+1), Nim Deathmantle {4} (+2/+2). Their equip was a deck's hand AI only (Sauron's Army
/// equips, the kraum seat's Flail, Cloud's), so no other deck ever equipped them. Not for a seat whose own hand AI
/// equips them (the kraum test seat); Whispersilk Cloak and the Boots are the pool's
/// (`pool::special_options`), Champion's Helm a plan's `[equip] extra`.
fn manual_equip(g: &Game, p: PlayerId, t: &crate::cards::Tags) -> Option<[u32; 2]> {
    if crate::ai::hand_key(g, p) == "kraum" {
        return None;
    }
    [(Tag::Sword, 2, 2), (Tag::Flail, 2, 1), (Tag::Animist, 2, 1), (Tag::Nim, 4, 2)]
        .into_iter()
        .find(|&(tag, _, _)| t.has(tag))
        .map(|(_, cost, pow)| [cost, pow])
}

/// equip src to target for {n}
pub fn equip(g: &mut Game, p: PlayerId, src: PermId, target: PermId, n: u32) -> Res<bool> {
    if !can_pay(g, p, n, "", false) || !g.perm(target).on_bf || g.perm(target).owner != p {
        return Ok(false);
    }
    if !crate::engine::stack::may_equip(g, p, src, target) || !pay(g, p, n, "", false)?.ok() {
        return Ok(false);
    }
    crate::impls::cloud::note_equip(g, p); // Forge Anew: the first equip of the turn is spent
    crate::glog!(g, "  {} equips {} to {}", g.player(p).name, g.perm(src).name, g.perm(target).name);
    if crate::impls::t6_copies::image_targeted(g, target)? && !g.perm(target).on_bf {
        return Ok(true); // --- card-models-2: a Phantasmal Image targeted by the equip
    }
    crate::engine::stack::equip_ability(g, p, src, target)?;
    crate::impls::tymna_cards::note_equip_holder(g, p, src, target); // the yoshimaru seat's holder stat
    Ok(true)
}

// ------------------------------------------------------------------ borrowed abilities (Marvin, Murderous Mimic)
/// Marvin: "has all activated abilities of creatures you control that don't have the same name as this creature."
/// The compiled activated abilities (cost and effects as printed) of the creature cards `p` controls under another
/// name than `src`'s, as (card, ability index); a card once however many creatures show it. Token copies count.
pub fn borrowed_abilities(g: &Game, p: PlayerId, src: PermId) -> Vec<(CardId, u16)> {
    let mut out: Vec<(CardId, u16)> = vec![];
    if !active(g) {
        return out;
    }
    let me = g.perm(src).name;
    // Marvin borrows from the other creatures; Agatha's Soul Cauldron gives its exiled cards' abilities to a creature
    // with a +1/+1 counter
    let marvin = g.perm(src).cd.is_some_and(|c| &*g.db.get(c).name == crate::impls::newcards_b::MARVIN);
    for cd in crate::impls::t6_legends1::donors(g, p, src) {
        for (i, a) in abilities(g, cd).iter().enumerate() {
            if matches!(a, Ability::Activated { .. }) && !out.contains(&(cd, i as u16)) {
                out.push((cd, i as u16));
            }
        }
    }
    for &m in g.player(p).perms.iter().filter(|_| marvin) {
        let x = g.perm(m);
        let Some(cd) = x.cd else { continue };
        if m == src
            || x.name == me
            || !x.on_bf
            || x.phased
            || x.neutered
            || !g.is_creature(m)
            || !g.db.get(cd).has_dsl()
        {
            continue;
        }
        if crate::engine::values::stopped(g, &g.db.get(cd).name) {
            continue; // (Disruptor Flute)
        }
        for (i, a) in abilities(g, cd).iter().enumerate() {
            if matches!(a, Ability::Activated { .. }) && !out.contains(&(cd, i as u16)) {
                out.push((cd, i as u16));
            }
        }
    }
    out
}

/// the `act_uses` slot of a borrowed ability (the per-turn cap): far from any printed index
fn borrow_key(from: CardId, idx: u16) -> u16 {
    0x8000 | (from.0.wrapping_mul(16).wrapping_add(idx) & 0x7fff)
}

/// Marvin's borrowed abilities `src` could use now, as (card, ability index, AI value): those whose cost `src` can pay
/// (it taps itself, so it must be untapped and not summoning sick), timing as for the printed ones
pub fn borrowed_options(g: &mut Game, p: PlayerId, src: PermId, sorcery_ok: bool) -> Res<Vec<(CardId, u16, f64)>> {
    let mut out = vec![];
    if crate::cardcode::ability_locked(g, src, p) {
        return Ok(out);
    }
    let stamp = round_stamp(g, p);
    for (from, i) in borrowed_abilities(g, p, src) {
        let ab = abilities(g, from);
        let Ability::Activated { cost, effects, sorcery, once, ai_min } = &ab[i as usize] else { continue };
        let args = (cost, effects.as_slice(), *sorcery, *once, *ai_min);
        if let Some(u) = activated_utility(g, p, src, borrow_key(from, i), false, args, sorcery_ok, stamp)? {
            out.push((from, i, u - if cost.discard.is_some() { 0.5 } else { 0.0 }));
        }
    }
    Ok(out)
}

/// p activates ability `idx` of card `from` with permanent `src` (which doesn't have it printed): pays the cost from
/// `src`, puts it on the stack and resolves it with `src` as the source. False if it can't be paid now.
pub fn activate_borrowed(g: &mut Game, p: PlayerId, src: PermId, from: CardId, idx: u16) -> Res<bool> {
    if !borrowed_abilities(g, p, src).contains(&(from, idx)) {
        return Ok(false);
    }
    activate_ability(g, p, src, from, idx, borrow_key(from, idx))
}

// --- Tiers 4/5 (heliod-zur)
/// a colour word's letter ("white" -> 'W')
fn color_letter(w: &str) -> Option<char> {
    match w {
        "white" => Some('W'),
        "blue" => Some('U'),
        "black" => Some('B'),
        "red" => Some('R'),
        "green" => Some('G'),
        _ => None,
    }
}

/// "creatures your opponents control enter tapped" (Authority of the Consuls): does m, entering under p's control,
/// enter tapped? (None: a Treasure / Food / Clue, never a creature)
pub fn opp_enters_tapped(g: &Game, p: PlayerId, m: Option<PermId>) -> bool {
    let Some(m) = m else { return false };
    active(g)
        && g.is_creature(m)
        && statics(g, "enters_tapped").any(|(q, src, ab, i)| {
            matches!(&ab[i], Ability::Static { who, .. } if who.as_deref() == Some("opponents")) && q != p && src != m
        })
}

// ------------------------------------------------------------------ --- card-models-2: abilities on the stack
/// is `m`, a target chosen earlier, still a legal target of the ability (CR 608.2b)
fn still_legal(g: &Game, p: PlayerId, m: PermId, f: Option<&Filter>, src: Option<PermId>, cols: Colors) -> bool {
    let x = g.perm(m);
    x.on_bf
        && !x.phased
        && matches(g, p, m, f, src)
        && (x.owner == p
            || !(untargetable(g, m)
                || protected_from(g, m, cols)
                || crate::impls::tymna_cards::hexproof_from(g, m, cols)))
}

/// The choices of compiled ability `idx` of card `cd` that are made as its trigger goes on the stack (CR 603.3c,
/// 603.3d): the single permanent it removes, the player who loses life or mills, the card it returns from the graveyard,
/// its modes. The person chooses; the AI picks as it would have as the ability resolved. None: it has no such choice.
pub fn choose_on_push(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    idx: u16,
    src: Option<PermId>,
    ctx: &DslCtx,
) -> Res<Option<DslCtx>> {
    let Some(effects) = ability_effects(g, cd, idx) else { return Ok(None) };
    let mut c = ctx.clone();
    let cols = src_colors(g, src, None);
    let person = crate::human::is_human(g, p);
    let name = g.db.get(cd).name.to_string();
    let targets_player =
        |e: &&Effect| matches!(e.kind.as_str(), "lose_life" | "mill") && e.who.as_deref() == Some("target_player");
    if let Some(sel) = single_target(&effects) {
        if c.target.is_some() {
            return Ok(None);
        }
        c.target = choose_spread(g, p, &effects, sel, true, &c, src);
    } else if let Some(e) = effects.iter().find(targets_player)
        && c.face.is_none()
    {
        c.face = if person {
            crate::human::gaps_t2::pick_player(g, p, &name, cols)?
        } else if e.kind == "mill" {
            mill_target(g, p, num(g, p, e.n.as_ref(), &c, src), cols)
        } else {
            players_from(g, p, Some("target_player"), &c, cols).first().copied()
        };
    } else if let Some(e) = effects.iter().find(|e| e.kind == "regrow")
        && c.card_target.is_none()
    {
        let own = src.and_then(|m| g.perm(m).cd);
        let cs: Vec<CardId> =
            g.player(p).gy.iter().copied().filter(|&x| card_matches_except(g, x, e.filter.as_ref(), own)).collect();
        c.card_target = if person && !cs.is_empty() {
            let labels: Vec<String> = cs.iter().map(|&x| crate::human::choices::card_label(g, x)).collect();
            let pr = format!("{name}: return which card from your graveyard to your hand?");
            Some(cs[crate::human::choices::choose_one(g, p, "target", &pr, &labels)?])
        } else {
            regrow_pick(g, &cs)
        };
    } else if let Some(e) = effects.iter().find(|e| e.kind == "modal") {
        let k = (e.choose.unwrap_or(1) as usize).min(e.modes.len());
        let picked = if person {
            crate::human::choices::pick_modes(g, p, &e.modes, k, &name)?
        } else {
            best_modes(g, p, e, k, src, None, &c, cols)
        };
        // the chosen mode's target goes with the mode (CR 603.3c, 603.3d). Modes with two different targets, or a
        // player or "any target", are left to be chosen as the ability resolves
        let sels: Vec<(&str, &Sel)> = picked
            .iter()
            .filter_map(|&i| e.modes.get(i))
            .flatten()
            .filter_map(|x| effect_target(x).map(|s| (x.kind.as_str(), s)))
            .collect();
        c.modes = Some(picked);
        if let Some(&(kind, sel)) = sels.first() {
            if c.target.is_some() || sel.sel.as_deref() != Some("target") || sels.iter().any(|x| x.1 != sel) {
                c.locked = false;
                return Ok(Some(c));
            }
            let harmful = matches!(kind, "destroy" | "exile" | "bounce" | "tuck" | "damage" | "tap");
            let mode: Vec<Effect> =
                c.modes.iter().flatten().filter_map(|&i| e.modes.get(i)).flatten().cloned().collect();
            c.target = choose_spread(g, p, &mode, sel, harmful, &c, src);
        }
    } else {
        return Ok(None);
    }
    c.locked = true;
    Ok(Some(c))
}

/// the effect these targeted effects claim their target for (`engine::choice::claim_of`); None: they add up
fn claim_key(effects: &[Effect]) -> Option<&str> {
    let kind = effects.iter().find(|e| effect_target(e).is_some())?.kind.as_str();
    match kind {
        "destroy" | "exile" | "bounce" | "tuck" | "damage" => Some(crate::engine::choice::REMOVAL),
        "tap" | "untap" => Some(kind),
        _ => None,
    }
}

/// does the compiled ability waiting as `it` take `t` for effect `key`? Damage does only if it alone is lethal
pub(crate) fn takes(g: &Game, it: &crate::state::StackItem, cd: CardId, idx: u16, t: PermId, key: &str) -> bool {
    let Some(mut effects) = ability_effects(g, cd, idx) else { return false };
    if let Some(e) = effects.iter().find(|e| e.kind == "modal")
        && let Some(crate::hooks::TrigAct::Dsl { ctx, .. }) = it.ctx.trigger.as_deref().map(|t| &t.act)
    {
        effects = ctx.modes.iter().flatten().filter_map(|&i| e.modes.get(i)).flatten().cloned().collect();
    }
    if claim_key(&effects) != Some(key) {
        return false;
    }
    let ctx = DslCtx::base();
    let lethal = |e: &Effect| num(g, it.controller, e.n.as_ref(), &ctx, it.ctx.source) >= etgh(g, t);
    effects.iter().filter(|e| e.kind == "damage").all(lethal)
}

/// the AI's target for a compiled ability as it goes on the stack, kept off what its waiting items already take
fn choose_spread(
    g: &Game,
    p: PlayerId,
    effects: &[Effect],
    sel: &Sel,
    harmful: bool,
    ctx: &DslCtx,
    src: Option<PermId>,
) -> Option<PermId> {
    let pick = |g: &Game| choose_target(g, p, sel, harmful, ctx, src, None);
    match claim_key(effects) {
        Some(k) if !crate::human::is_human(g, p) => crate::engine::choice::spread(g, p, k, &pick, |&m| vec![m]),
        _ => pick(g),
    }
}

/// the AI's card for "return a card from your graveyard to your hand"
/// the cards p's instant or sorcery `c` may return from their graveyard, when that is what it targets ("return target
/// card from your graveyard to your hand"). None: not such a spell
pub fn regrow_cands(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<CardId>> {
    let d = g.db.get(c);
    if d.perm || !d.has_dsl() || g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return None;
    }
    let abilities = abilities(g, c);
    let effects = abilities.iter().filter_map(|a| match a {
        Ability::Spell { effects } => Some(effects),
        _ => None,
    });
    let mut found = effects.flatten().filter(|e| e.kind == "regrow");
    let (e, None) = (found.next()?, found.next()) else { return None };
    let gy = g.player(p).gy.iter().copied();
    Some(gy.filter(|&x| card_matches_except(g, x, e.filter.as_ref(), Some(c))).collect())
}

/// which of them p returns, chosen as the spell is cast (CR 601.2c): a person's pick, else the best card
pub(crate) fn regrow_choice(g: &Game, p: PlayerId, c: CardId, cs: &[CardId]) -> Res<CardId> {
    if crate::human::is_human(g, p) {
        let labels: Vec<String> = cs.iter().map(|&x| crate::human::choices::card_label(g, x)).collect();
        let pr = format!("{}: return which card from your graveyard to your hand?", g.db.get(c).name);
        return Ok(cs[crate::human::choices::choose_one(g, p, "target", &pr, &labels)?]);
    }
    Ok(regrow_pick(g, cs).unwrap_or(cs[0]))
}

fn regrow_pick(g: &Game, cs: &[CardId]) -> Option<CardId> {
    cs.iter().max_by_key(|&&c| (g.db.get(c).bomb, g.db.get(c).cmc)).copied()
}

/// the AI's `k` modes of a modal effect, best first
fn best_modes(
    g: &Game,
    p: PlayerId,
    e: &Effect,
    k: usize,
    src: Option<PermId>,
    spell: Option<CardId>,
    ctx: &DslCtx,
    cols: Colors,
) -> Vec<usize> {
    // (a removal spell already aimed: a mode that takes the target first, one that targets something else last; a
    // mode that takes an opponent out of the game comes before both)
    let reach = |ms: &[Effect]| match (spell, ctx.target.filter(|&m| g.perm(m).on_bf)) {
        (Some(c), Some(m)) => match crate::engine::removal::mode_reach(g, p, c, ms, m) {
            Some(true) => 2,
            None => 1,
            Some(false) => 0,
        },
        _ => 1,
    };
    let eligible = eligible_modes(g, p, e, k, src, ctx);
    let mut order: Vec<(usize, bool, u8, f64)> = e
        .modes
        .iter()
        .enumerate()
        .filter(|(i, _)| spell.is_some() || eligible.contains(i))
        .map(|(i, ms)| {
            let v = pick_value(g, p, ms, spell, ctx, cols);
            (i, v == KILL_MODE, reach(ms), v)
        })
        .collect();
    order.sort_by(|a, b| (b.1, b.2).cmp(&(a.1, a.2)).then(b.3.total_cmp(&a.3))); // stable, best first
    order.into_iter().take(k).map(|x| x.0).collect()
}

/// the modes of `e` that may be chosen: with one mode to choose and a target already taken, those that take it
fn eligible_modes(g: &Game, p: PlayerId, e: &Effect, k: usize, src: Option<PermId>, ctx: &DslCtx) -> Vec<usize> {
    let matches_target = |ms: &[Effect]| {
        ctx.target.is_some_and(|m| {
            g.perm(m).on_bf && ms.iter().filter_map(effect_target).any(|s| matches(g, p, m, s.filter.as_ref(), src))
        })
    };
    let fixed_mode = k == 1 && e.modes.iter().any(|ms| matches_target(ms));
    (0..e.modes.len()).filter(|&i| !fixed_mode || matches_target(&e.modes[i])).collect()
}

/// the selection of the one effect of `effects` that targets a permanent, when it is removal (destroy, exile, bounce,
/// tuck, damage to "target ...") and no other effect at the top level targets anything: an ability "with a single
/// target", whose target is chosen as it goes on the stack (and can be changed there: Redirect Lightning)
fn single_target(effects: &[Effect]) -> Option<&Sel> {
    single_target_of(effects)
}

/// the selection an effect targets with, if any ("target ...", "any target", a player)
fn effect_target(e: &Effect) -> Option<&Sel> {
    let what = e.what.as_ref().filter(|s| matches!(s.sel.as_deref(), Some("target" | "any_target")));
    let to = match &e.to {
        Some(To::Sel(s)) if matches!(s.sel.as_deref(), Some("target" | "any_target" | "player")) => Some(&**s),
        _ => None,
    };
    what.or(to)
}

fn single_target_of(effects: &[Effect]) -> Option<&Sel> {
    let mut found = None;
    for e in effects {
        let Some(s) = effect_target(e) else { continue };
        if found.is_some() {
            return None; // two targets
        }
        let removal = matches!(e.kind.as_str(), "destroy" | "exile" | "bounce" | "tuck" | "damage");
        if !removal || s.sel.as_deref() != Some("target") {
            return None; // not removal, or "any target" / a player (chosen as it resolves)
        }
        found = Some(s);
    }
    found
}

/// the effects of compiled ability `idx` of card `cd` (an activated, loyalty or triggered ability)
fn ability_effects(g: &Game, cd: CardId, idx: u16) -> Option<Vec<Effect>> {
    match abilities(g, cd).get(idx as usize)? {
        Ability::Activated { effects, .. } | Ability::Triggered { effects, .. } | Ability::Loyalty { effects, .. } => {
            Some(effects.clone())
        }
        _ => None,
    }
}

// ------------------------------------------------------------------ the one target (CR 601.2c, 608.2b)
/// could the single target of the ability on the stack `it` (`ctx.dsl_ab`) be changed to permanent `new`: a legal
/// target for it (its filter, from its controller's side; hexproof and protection stop an opponent's ability)
pub fn retarget_ok(g: &Game, it: &crate::state::StackItem, new: PermId) -> bool {
    let Some((cd, idx)) = it.ctx.dsl_ab else { return false };
    let Some(s) = ability_slot(g, cd, idx) else { return false };
    it.ctx.target != Some(new) && slot_takes(g, it.controller, &s, new, it.ctx.source, None)
}

/// the permanent the AI targets with ability `idx` of card `cd` (from `src`), if it has one target
pub fn aim(g: &Game, p: PlayerId, cd: CardId, idx: u16, src: Option<PermId>) -> Option<PermId> {
    ai_slot_pick(g, p, &ability_slot(g, cd, idx)?, 3, src, None).0
}

/// the one target of compiled activated or loyalty ability `idx` of card `cd` (not a mana ability)
pub fn ability_slot(g: &Game, cd: CardId, idx: u16) -> Option<Slot> {
    let ab = abilities(g, cd);
    let (Ability::Activated { effects, .. } | Ability::Loyalty { effects, .. }) = ab.get(idx as usize)? else {
        return None;
    };
    let mut out = vec![];
    slots(effects, None, &mut out)?;
    if out.len() == 1 { out.pop() } else { None }
}

/// the target p takes as it activates an ability with slot `s` of `src` (CR 602.2b): a person's choice, the AI's pick
fn ability_pick(
    g: &mut Game,
    p: PlayerId,
    s: Option<&Slot>,
    x: i32,
    src: PermId,
) -> Res<(Option<PermId>, Option<PlayerId>)> {
    let Some(s) = s else { return Ok((None, None)) };
    if crate::human::is_human(g, p) {
        let name = g.perm(src).name.to_string();
        let t = crate::human::choices::slot_target(g, p, s, Some(src), None, &name, None)?;
        return Ok(t.unwrap_or_default());
    }
    Ok(ai_slot_pick(g, p, s, x, Some(src), None))
}

/// the target taken as the ability was activated (or changed on the stack) is gone or no longer legal
fn target_illegal(g: &Game, p: PlayerId, s: &Slot, m: Option<PermId>, q: Option<PlayerId>, src: PermId) -> bool {
    m.is_some_and(|m| !slot_takes(g, p, s, m, Some(src), None))
        || q.is_some_and(|q| !slot_takes_player(g, p, s, q, Some(src), None))
}
/// the one target of a spell or ability of the ability language: the permanents it may be (`perms`'s filter), a player
/// (`players`: "target_player" or "target_opponent"), or either ("any target")
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub perms: Option<Sel>,
    pub players: Option<&'static str>,
    /// "up to one target"
    pub upto: bool,
    /// the first effect that uses it
    effect: Effect,
}

/// what effect e targets: the permanents, the players, "up to"
fn target_of(e: &Effect) -> Option<(Option<Sel>, Option<&'static str>, bool)> {
    let who = |w: Option<&str>| match w {
        Some("target_player") => Some("target_player"),
        Some("target_opponent") => Some("target_opponent"),
        _ => None,
    };
    if let Some(s) = effect_target(e) {
        let upto = s.upto == Some(true);
        match s.sel.as_deref() {
            Some("target") => {
                return Some((Some(Sel { upto: None, who: None, ..s.clone() }), None, upto));
            }
            Some("any_target") => {
                let filter = s.filter.clone().unwrap_or(Filter { kind: Some("cp".into()), ..Filter::default() });
                let sel = Sel { sel: Some("target".into()), filter: Some(filter), upto: None, who: None };
                return Some((Some(sel), Some("target_player"), upto));
            }
            _ => {
                if let Some(w) = who(s.who.as_deref().or(e.who.as_deref())) {
                    return Some((None, Some(w), upto));
                }
            }
        }
    }
    who(e.who.as_deref()).map(|w| (None, Some(w), false))
}

/// every distinct target of these effects (modes: those chosen; None: a modal effect's targets are not known yet)
fn slots(effects: &[Effect], modes: Option<&[usize]>, out: &mut Vec<Slot>) -> Option<()> {
    for e in effects {
        if e.kind == "modal" {
            for &i in modes? {
                slots(e.modes.get(i)?, None, out)?;
            }
            continue;
        }
        if e.kind == "untap" && e.n.is_some() {
            continue; // "untap two target lands": more than one target
        }
        if let Some((perms, players, upto)) = target_of(e)
            && !out.iter().any(|s| same_slot(s, perms.as_ref(), players))
        {
            out.push(Slot { perms, players, upto, effect: e.clone() });
        }
        slots(&e.if_you_do, modes, out)?;
    }
    Some(())
}

/// the modal effect of the instant or sorcery `c`, when the ability language carries it out
fn modal_effect(g: &Game, c: CardId) -> Option<Effect> {
    if g.db.get(c).perm || g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return None;
    }
    abilities(g, c).iter().find_map(|a| match a {
        Ability::Spell { effects } => effects.iter().find(|e| e.kind == "modal").cloned(),
        _ => None,
    })
}

/// the modes of the modal spell `c` that p may choose now: those whose every target there is something for (CR 601.2c).
/// None: not a modal spell of the ability language
pub fn open_modes(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<usize>> {
    let e = modal_effect(g, c)?;
    let open = |i: &usize| {
        let mut s = vec![];
        // (a counter mode needs a spell, which only the response window has)
        !e.modes[*i].iter().any(|e| e.kind == "counter_spell")
            && (slots(&e.modes[*i], None, &mut s).is_none()
                || s.iter().all(|s| s.upto || !slot_targets(g, p, s, None, Some(c)).is_empty()))
    };
    Some((0..e.modes.len()).filter(open).collect())
}

/// the modes of the modal instant or sorcery `c`, chosen as it is cast (CR 601.2b): a person's, else the AI's best, the
/// mode that takes the permanent it was already aimed at first. None: no modes, or card code carries them out
pub fn cast_modes(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Option<Vec<usize>>> {
    let (Some(e), Some(open)) = (modal_effect(g, c), open_modes(g, p, c)) else { return Ok(None) };
    let e = &e;
    let d = g.db.get(c);
    let k = (e.choose.unwrap_or(1) as usize).min(open.len());
    if crate::human::is_human(g, p) {
        let offered: Vec<Vec<Effect>> = open.iter().map(|&i| e.modes[i].clone()).collect();
        let picked = crate::human::choices::pick_modes(g, p, &offered, k, &d.name)?;
        return Ok(Some(picked.into_iter().map(|j| open[j]).collect()));
    }
    let dctx = DslCtx { x: ctx.x, target: ctx.target, face: ctx.face, ..DslCtx::default() };
    let mut order = best_modes(g, p, e, e.modes.len(), None, Some(c), &dctx, d.colors);
    if let Some(m) = ctx.target {
        let takes = |i: usize| {
            let mut s = vec![];
            slots(&e.modes[i], None, &mut s).is_some() && s.iter().any(|s| slot_takes(g, p, s, m, None, Some(c)))
        };
        order.sort_by_key(|&i| !takes(i)); // stable
    }
    order.retain(|i| open.contains(i));
    order.truncate(k);
    Ok(Some(order))
}

/// the targets of the instant or sorcery `c`, when the ability language carries it out (with these modes)
pub fn spell_slots(g: &Game, c: CardId, modes: Option<&[usize]>) -> Vec<Slot> {
    let d = g.db.get(c);
    if d.perm || !d.has_dsl() || g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return vec![];
    }
    let mut out = vec![];
    for a in abilities(g, c).iter() {
        if let Ability::Spell { effects } = a
            && slots(effects, modes, &mut out).is_none()
        {
            return vec![];
        }
    }
    out
}

/// its one target, when it has just one
pub fn spell_slot(g: &Game, c: CardId, modes: Option<&[usize]>) -> Option<Slot> {
    let mut out = spell_slots(g, c, modes);
    if out.len() == 1 { out.pop() } else { None }
}

/// do two effects share a target slot: the same selection of the same players
fn same_slot(s: &Slot, perms: Option<&Sel>, players: Option<&'static str>) -> bool {
    s.players == players && s.perms.as_ref().map(|x| &x.filter) == perms.map(|x| &x.filter)
}

/// may p's spell `spell` (or ability of `src`) with target slot s target permanent m
pub fn slot_takes(g: &Game, p: PlayerId, s: &Slot, m: PermId, src: Option<PermId>, spell: Option<CardId>) -> bool {
    s.perms.as_ref().is_some_and(|sel| {
        matches(g, p, m, sel.filter.as_ref(), src)
            && crate::engine::values::may_target(g, p, src_colors(g, src, spell), m)
    })
}

/// ... and player q
pub fn slot_takes_player(
    g: &Game,
    p: PlayerId,
    s: &Slot,
    q: PlayerId,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> bool {
    let cols = src_colors(g, src, spell);
    s.players.is_some()
        && g.player(q).alive
        && !g.player(q).ring_prot
        && (s.players != Some("target_opponent") || q != p)
        && (q == p || !crate::engine::values::player_hexproof_from(g, q, cols))
}

/// every legal target of the slot, by the rules (your own included)
pub fn slot_targets(
    g: &Game,
    p: PlayerId,
    s: &Slot,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> Vec<crate::human::Target> {
    use crate::human::Target;
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        let lands = q.lands.iter().filter(|&l| !q.perms.contains(l));
        out.extend(
            q.perms.iter().chain(lands).copied().filter(|&m| slot_takes(g, p, s, m, src, spell)).map(Target::Perm),
        );
    }
    let qs = g.players.iter().map(|q| q.id).filter(|&q| slot_takes_player(g, p, s, q, src, spell));
    out.extend(qs.map(Target::Player));
    out
}

/// the target the AI takes for the slot as it casts or activates (x: the X chosen), as it would have picked as the
/// effect resolved
pub fn ai_slot_pick(
    g: &Game,
    p: PlayerId,
    s: &Slot,
    x: i32,
    src: Option<PermId>,
    spell: Option<CardId>,
) -> (Option<PermId>, Option<PlayerId>) {
    let cols = src_colors(g, src, spell);
    let e = &s.effect;
    let dctx = DslCtx { x, ..DslCtx::default() };
    let n = |v: Option<&Num>| num(g, p, v, &dctx, src);
    let opp_face = || {
        let ok: Vec<PlayerId> = g.opps(p).filter(|&q| slot_takes_player(g, p, s, q, src, spell)).collect::<Vec<_>>();
        // one the effect does something to: a card to discard or a graveyard to exile, or the life it takes is their last
        let useful: Vec<PlayerId> = ok
            .iter()
            .copied()
            .filter(|&q| match e.kind.as_str() {
                "discard" => !g.player(q).hand.is_empty(),
                "exile_graveyard" => !g.player(q).gy.is_empty(),
                "lose_life" | "damage" => g.player(q).life <= n(e.n.as_ref()),
                _ => false,
            })
            .collect();
        max_by(if useful.is_empty() { &ok } else { &useful }, |q| threat(g, p, q))
    };
    let Some(sel) = &s.perms else {
        let q = match e.kind.as_str() {
            "mill" => mill_target(g, p, n(e.n.as_ref()), cols),
            "draw" | "gain_life" => Some(p),
            _ => opp_face(),
        };
        return (None, q.filter(|&q| slot_takes_player(g, p, s, q, src, spell)));
    };
    if s.players.is_some() {
        // "any target": a player it kills, else the best creature it kills, else the opponent with the least life
        let dmg = (n(e.n.as_ref()) + has(g, p, Tag::Thor) as i32) * crate::impls::kuja::flare_star(g, src);
        let faces: Vec<PlayerId> = g.opps(p).filter(|&q| slot_takes_player(g, p, s, q, src, spell)).collect();
        if let Some(&q) = faces.iter().find(|&&q| g.player(q).life <= dmg) {
            return (None, Some(q));
        }
        let tg: Vec<PermId> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.iter().copied())
            .filter(|&m| g.is_creature(m) && etgh(g, m) <= dmg && slot_takes(g, p, s, m, src, spell))
            .collect();
        if let Some(b) = max_by(&tg, |m| pval(g, m)).filter(|&b| pval(g, b) >= 3.0) {
            return (Some(b), None);
        }
        return (None, min_by(&faces, |q| g.player(q).life as f64));
    }
    if e.kind == "blink" {
        return (blink_pick(g, p, sel, src), None);
    }
    let harmful = match e.kind.as_str() {
        "destroy" | "exile" | "bounce" | "tuck" | "damage" | "tap" => true,
        "pump" => n(e.pow.as_ref()) < 0 || n(e.tgh.as_ref()) < 0,
        _ => false,
    };
    let base = DslCtx { x, ..DslCtx::base() };
    let t = choose_target(g, p, sel, harmful, &base, src, spell);
    // ({X} removal cast without a chosen X, as a free cast, reaches what X = 0 does, CR 107.3b)
    let reached = |m: PermId| spell.is_none_or(|c| crate::engine::removal::x_allows(g, c, x, m));
    (t.filter(|&m| slot_takes(g, p, s, m, src, spell) && reached(m)), None)
}

/// what the AI thinks compiled ability `idx` of card `cd` is worth to p (`value_of` its effects): the Camera's test
pub fn ability_worth(g: &Game, p: PlayerId, cd: CardId, idx: u16) -> f64 {
    ability_effects(g, cd, idx).map_or(0.0, |e| value_of(g, p, &e, None))
}
