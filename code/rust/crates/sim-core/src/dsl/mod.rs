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
use crate::engine::values::{colors_of, epow, etgh, has, has_type, protected_from, pval, threat, untargetable};
use crate::engine::zones::{self, Enter, Tokens, max_by, min_by};
use crate::flow::Res;
use crate::hooks::{TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{Ctx, Game, StackItem, StackKind};
use crate::sym::{Sym, intern};
use crate::tag::Tag;
use model::{Ability, Effect, Filter, Num, Sel, To};
use std::sync::Arc;

pub const MAX_DEPTH: u32 = 6;

/// What an effect knows about why it's happening (Python's ctx dict for the interpreter).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DslCtx {
    pub modes: Vec<usize>,
    /// X (Python's default: 3)
    pub x: i32,
    /// a target chosen as the spell was cast
    pub target: Option<PermId>,
    /// practice mode: the target a person picked for an earlier effect of this ability, with its selection. A later
    /// effect with the same selection ("Target creature you control gets +2/+2 and gains hexproof", which compiles to
    /// two effects) reuses it instead of asking again; the AI already picks the same creature both times
    pub picked: std::cell::RefCell<Option<(Sel, PermId)>>,
    /// a player target a person chose as the spell was cast (practice mode: Glimpse the Unthinkable)
    pub face: Option<PlayerId>,
    /// a card target chosen as the spell was cast (practice mode: Raise Dead), from `Ctx::cards`
    pub card_target: Option<CardId>,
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
    /// the controller of each creature a mass effect of this ability removed ("its controller draws a card")
    pub removed: Vec<PlayerId>,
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
    /// the effect choosing a target now destroys it: the AI does not pick what can't be destroyed
    pub destroying: std::cell::Cell<bool>,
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

/// does m's card exile something "until this leaves the battlefield"?
pub fn exiles_until_it_leaves(g: &Game, m: PermId) -> bool {
    g.own_cd(m).is_some_and(|c| {
        g.db.get(c).abilities.iter().any(|a| {
            let effects = match a {
                Ability::Spell { effects }
                | Ability::Triggered { effects, .. }
                | Ability::Activated { effects, .. }
                | Ability::Loyalty { effects, .. } => effects,
                _ => return false,
            };
            effects.iter().any(|e| e.until.is_some())
        })
    })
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
        "colors_among_permanents" => g
            .creature_field(pl.id)
            .filter(|&&m| g.perm(m).on_bf && !g.perm(m).phased)
            .fold(Colors::NONE, |acc, &m| acc.union(colors_of(g, m)))
            .count() as i32,
        "creatures_you_control" => {
            g.creature_field(pl.id).filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() as i32
        }
        "cards_in_hand" => crate::engine::values::hand_count(g, p) as i32,
        "lands_you_control" => pl.lands.len() as i32, // --- Tiers 1/2 (windgrace)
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
        "event_spell_mv" => ctx.spell.map_or(2, |c| g.db.get(c).cmc as i32),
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
            let bf = g.creature_field(pl.id).filter(|&&m| !g.perm(m).phased && has_type(g, m, t)).count();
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
            qs.iter().flat_map(|&q| g.creature_field(q)).filter(|&&m| !g.perm(m).phased && has_type(g, m, t)).count()
                as i32
        }
        // --- Tiers 4/5 (krenko): "the number of Goblins that entered the battlefield under your control this turn"
        s if s.starts_with("type_entered_you:") => crate::impls::t45_krenko::entered_this_turn(g, p, &s[17..]),
        s if s.starts_with("target_") => 2,
        _ => 2,
    }
}

fn type_ok(g: &Game, m: PermId, t: &str) -> Option<bool> {
    let cre = g.is_creature(m);
    if t == "creature" {
        return Some(cre);
    }
    let ty = crate::engine::values::ptypes(g, m);
    let has_t = |x: Types| ty.has(x);
    Some(match t {
        "artifact" => has_t(Types::ARTIFACT),
        "enchantment" => has_t(Types::ENCHANTMENT),
        "planeswalker" => has_t(Types::PLANESWALKER),
        "land" => has_t(Types::LAND),
        "nonland" => !has_t(Types::LAND),
        "artifact_creature" => cre && has_t(Types::ARTIFACT),
        "enchantment_creature" => cre && has_t(Types::ENCHANTMENT),
        "permanent" => true,
        "cp" => cre || has_t(Types::PLANESWALKER),
        "ac" => cre || has_t(Types::ARTIFACT),
        "acp" => cre || has_t(Types::ARTIFACT) || has_t(Types::PLANESWALKER),
        "ce" => cre || has_t(Types::ENCHANTMENT),
        "cep" => cre || has_t(Types::ENCHANTMENT) || has_t(Types::PLANESWALKER),
        "ae" => has_t(Types::ARTIFACT) || has_t(Types::ENCHANTMENT),
        "ace" => cre || has_t(Types::ARTIFACT) || has_t(Types::ENCHANTMENT),
        "ael" => has_t(Types::ARTIFACT) || has_t(Types::ENCHANTMENT) || has_t(Types::LAND),
        "al" => has_t(Types::ARTIFACT) || has_t(Types::LAND),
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
    if f.min_pow_creature.is_some() || f.basic == Some(false) {
        let ty = crate::engine::values::ptypes(g, m);
        let otherwise = ty.has(Types::ARTIFACT) || ty.has(Types::ENCHANTMENT);
        if f.min_pow_creature.is_some_and(|n| g.is_creature(m) && !otherwise && crate::engine::values::epow(g, m) < n) {
            return false;
        }
        let in_a_list = f.kind.as_deref() == Some("ael") && otherwise;
        if f.basic == Some(false) && !in_a_list && x.cd.is_some_and(|c| g.db.get(c).basic) {
            return false;
        }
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
    if let (Some(mx), Some(_)) = (f.max_mv, cd)
        && crate::engine::values::mana_value(g, m) > mx
    {
        return false;
    }
    if let Some(mn) = f.min_mv
        && (cd.is_none() || crate::engine::values::mana_value(g, m) < mn)
    {
        return false;
    }
    if f.max_pow.is_some_and(|v| epow(g, m) > v) || f.min_pow.is_some_and(|v| epow(g, m) < v) {
        return false;
    }
    if f.tapped.is_some_and(|t| t != x.tapped) {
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
    if let Some(kw) = &f.keyword
        && !((kw == "flying" && x.fly) || has_kw(g, m, kw))
    {
        return false; // "creatures you control with flying" (Alela)
    }
    // one of these colours, as the effects left them
    if f.color
        .as_deref()
        .is_some_and(|c| !c.is_empty() && !c.chars().any(|ch| crate::engine::chars::colors(g, m).has(ch)))
    {
        return false;
    }
    if f.enchanted.is_some_and(|e| e != crate::impls::common::is_enchanted(g, m))
        || f.counters.is_some_and(|c| c != crate::impls::card_models3::has_counters(g, m))
        || f.min_tgh.is_some_and(|v| etgh(g, m) < v)
        || f.max_tgh.is_some_and(|v| etgh(g, m) > v)
        || f.max_pt.is_some_and(|v| epow(g, m) + etgh(g, m) > v)
        || f.not_type.as_deref().is_some_and(|t| type_ok(g, m, t) == Some(true))
    {
        return false;
    }
    if (f.nonlegendary == Some(true) && crate::cardcode::is_legendary(g, m))
        || (f.legendary == Some(true) && !crate::cardcode::is_legendary(g, m))
    {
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
        Some("land") => d.land && f.basic.is_none_or(|b| b == zones::BASIC_LANDS.contains(&&*d.name)),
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
        Some("cep") => d.creature || ty(Types::ENCHANTMENT) || ty(Types::PLANESWALKER),
        Some("ae") => ty(Types::ARTIFACT) || ty(Types::ENCHANTMENT),
        Some("nonartifact_creature") => d.creature && !ty(Types::ARTIFACT),
        Some("artifact_creature") => d.creature && ty(Types::ARTIFACT),
        Some("enchantment_creature") => d.creature && ty(Types::ENCHANTMENT),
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
    if f.tapped == Some(true) || f.attacking == Some(true) || f.token == Some(true) {
        return false; // (a card is no token)
    }
    // (no card is enchanted or has counters; its toughness and types are the printed ones)
    if f.enchanted == Some(true)
        || f.counters == Some(true)
        || f.min_tgh.is_some_and(|v| d.tgh < v)
        || f.max_tgh.is_some_and(|v| d.tgh > v)
        || f.max_pt.is_some_and(|v| d.pow + d.tgh > v)
        || f.not_type.as_deref().is_some_and(|t| match t {
            "artifact" => d.types.has(Types::ARTIFACT),
            "creature" => d.creature,
            "enchantment" => d.types.has(Types::ENCHANTMENT),
            "planeswalker" => d.types.has(Types::PLANESWALKER),
            _ => false,
        })
    {
        return false;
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
            let ok: Vec<PlayerId> =
                opps.into_iter().filter(|&q| !crate::engine::values::player_hexproof_from(g, q, cols)).collect();
            max_by(&ok, |q| threat(g, p, q)).into_iter().collect() // Shalai, Voice of Plenty
        }
        "target_controller" => ctx.target_owner.filter(|&t| g.player(t).alive).into_iter().collect(),
        "event_player" | "defending_player" => ctx.event_player.filter(|&t| g.player(t).alive).into_iter().collect(),
        _ => vec![p],
    }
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

/// the permanents an effect of p's with this filter reads as one of its kind, in the order of the table: what it may
/// target, those of an opponent's that are `hidden_from` it aside
fn filtered<'a>(
    g: &'a Game,
    p: PlayerId,
    f: Option<&'a Filter>,
    src: Option<PermId>,
) -> impl Iterator<Item = PermId> + 'a {
    // a filter that names more than creatures chooses among every permanent and land, else among the creatures
    let wide = f.and_then(|f| f.kind.as_deref()).is_some_and(|k| {
        !matches!(k, "creature" | "artifact_creature" | "enchantment_creature" | "nonartifact_creature")
    });
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(move |q| {
            let all = wide.then(|| q.perms.iter().chain(q.lands.iter()).copied());
            let creatures = (!wide).then(|| g.creature_field(q.id).copied());
            all.into_iter().flatten().chain(creatures.into_iter().flatten())
        })
        .filter(move |&m| matches(g, p, m, f, src))
}

/// is m an opponent's permanent that p's effect of these colours can't target? (it reads every static on the
/// battlefield: asked after everything else)
fn hidden_from(g: &Game, p: PlayerId, m: PermId, cols: Colors) -> bool {
    g.perm(m).owner != p
        && (untargetable(g, m) || protected_from(g, m, cols) || crate::impls::tymna_cards::hexproof_from(g, m, cols))
}

/// would `choose_target` find one for a harmful effect of spell card c? (it stops at the first and asks nobody)
fn has_harmful_target(g: &Game, p: PlayerId, sel: &Sel, c: CardId) -> bool {
    let f = sel.filter.as_ref();
    let own = f.and_then(|f| f.controller.as_deref()) == Some("you"); // a cost may be one's own
    let cols = src_colors(g, None, Some(c));
    filtered(g, p, f, None).any(|m| (own || g.perm(m).owner != p) && !hidden_from(g, p, m, cols))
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
    let f = sel.filter.as_ref();
    if let Some(pre) = ctx.target
        && g.perm(pre).on_bf
        && matches(g, p, pre, f, src)
    {
        return Some(pre);
    }
    let cols = src_colors(g, src, spell);
    let person = crate::human::is_human(g, p);
    if harmful && !person {
        // the most valuable of the opponents' (the first of equals); whether it can be targeted is asked only of one
        // that would be the new best, not of every permanent on the table
        let spared = |m: PermId| ctx.destroying.get() && crate::engine::values::indestructible(g, m);
        let mut best: Option<(PermId, f64)> = None;
        for m in filtered(g, p, f, src).filter(|&m| g.perm(m).owner != p) {
            let v = if spared(m) { -1.0 } else { pval(g, m) };
            if best.is_none_or(|b| v > b.1) && !hidden_from(g, p, m, cols) {
                best = Some((m, v));
            }
        }
        if let Some((m, _)) = best {
            return Some(m);
        }
        if f.and_then(|f| f.controller.as_deref()) != Some("you") {
            return None;
        }
        // a cost on your own: the least valuable
        let own: Vec<PermId> = filtered(g, p, f, src).filter(|&m| g.perm(m).owner == p).collect();
        return min_by(&own, |m| pval(g, m));
    }
    let cands: Vec<PermId> = filtered(g, p, f, src).filter(|&m| !hidden_from(g, p, m, cols)).collect();
    if person && !cands.is_empty() {
        // the same selection as an earlier effect of this ability: the same target, not a second question
        if let Some((s, m)) = ctx.picked.borrow().clone()
            && s == *sel
            && cands.contains(&m)
        {
            return Some(m);
        }
        let t = ask_target(g, p, &cands, sel, src, spell); // practice mode: the person picks
        if let Some(m) = t {
            *ctx.picked.borrow_mut() = Some((sel.clone(), m));
        }
        return t;
    }
    if harmful {
        return None; // (a person with candidates has been asked: here there are none)
    }
    let mine: Vec<PermId> = cands.iter().copied().filter(|&m| g.perm(m).owner == p).collect();
    if !mine.is_empty() { max_by(&mine, |m| pval(g, m)) } else { max_by(&cands, |m| pval(g, m)) }
}

/// The filters of the targeted removal card c was compiled to (the spell's or its enters trigger's, every mode's):
/// what a removal target has to satisfy besides the card's tags ("with toughness 4 or greater" is in no tag). Only the
/// effects of the kind the `rem` tag names: the words of a "destroy" mode say nothing about a damage mode (Rip Apart).
/// Empty: nothing compiled says
fn removal_filters<'a>(abilities: &'a [Ability], rem: Option<&str>) -> Vec<&'a Filter> {
    fn walk<'a>(effects: &'a [Effect], rem: Option<&str>, out: &mut Vec<&'a Filter>) {
        for e in effects {
            if matches!(e.kind.as_str(), "destroy" | "exile" | "bounce" | "tuck")
                && rem.is_none_or(|k| k == e.kind)
                && let Some(s) = &e.what
                && matches!(s.sel.as_deref(), Some("target"))
                && let Some(f) = &s.filter
            {
                out.push(f);
            }
            for mode in &e.modes {
                walk(mode, rem, out);
            }
        }
    }
    let mut out = vec![];
    for a in abilities {
        match a {
            Ability::Spell { effects } => walk(effects, rem, &mut out),
            Ability::Triggered { event, source, effects, .. }
                if event == "etb" && source.as_deref() == Some("self") =>
            {
                walk(effects, rem, &mut out)
            }
            _ => {}
        }
    }
    out
}

/// What a removal spell's compiled words let it aim at, read once for all the permanents it is asked about
pub struct Allowed {
    filters: Vec<Filter>,
}

impl Allowed {
    pub fn new(g: &Game, spell: Option<CardId>) -> Allowed {
        let filters = spell.map_or_else(Vec::new, |c| {
            let abs = abilities(g, c);
            removal_filters(&abs, g.db.get(c).tags.str(Tag::Rem)).into_iter().cloned().collect()
        });
        Allowed { filters }
    }

    /// may the spell, cast by p, target m? (true when nothing compiled says)
    pub fn takes(&self, g: &Game, p: PlayerId, m: PermId) -> bool {
        self.filters.is_empty() || self.filters.iter().any(|f| matches(g, p, m, Some(f), None))
    }
}

/// CR 601.2c: card c's spell has to have targets (its Oracle text, `cards.json` `targets`) and too few of its modes have
/// theirs for p to cast it: compiled, hand-tagged or with its own code alike
pub fn lacks_targets(g: &Game, p: PlayerId, c: CardId) -> bool {
    let Some(t) = g.db.get(c).targets.as_deref() else { return false };
    // (it stops at the modes it needs)
    let ready = t.modes.iter().filter(|m| m.iter().all(|r| has_targets(g, p, c, r))).take(t.choose as usize).count();
    ready < t.choose as usize
}

/// are there `r.n` things p's spell c can aim this requirement at?
fn has_targets(g: &Game, p: PlayerId, c: CardId, r: &crate::export::TargetReq) -> bool {
    use crate::engine::values::{mana_value, ptypes, untargetable_by_its_controller};
    let spell = g.db.get(c).colors;
    // "artifact, enchantment, or creature with power 4 or greater" (Exorcise): the power is the creature's alone
    let of_creatures = matches!(r.bound.as_deref(), Some("pow" | "tgh"));
    let named = |types: Types, permanent: bool, sub: &dyn Fn(&str) -> bool, bound: bool| {
        let word = |w: &str| match w {
            "creature" => types.has(Types::CREATURE),
            "artifact" => types.has(Types::ARTIFACT),
            "enchantment" => types.has(Types::ENCHANTMENT),
            "land" => types.has(Types::LAND),
            "planeswalker" => types.has(Types::PLANESWALKER),
            "instant" => types.has(Types::INSTANT),
            "sorcery" => types.has(Types::SORCERY),
            "permanent" => permanent,
            "nonland" => permanent && !types.has(Types::LAND),
            w => w.strip_prefix("sub:").is_none_or(sub),
        };
        if r.of.is_empty() {
            return bound;
        }
        r.of.iter()
            .any(|all| all.iter().all(|w| word(w)) && (bound || of_creatures && all.iter().all(|w| w != "creature")))
    };
    let whose = |q: PlayerId| match r.who.as_str() {
        "you" => q == p,
        "opp" => q != p,
        _ => true,
    };
    let held = |v: i32| r.min.is_none_or(|n| v >= n) && r.max.is_none_or(|n| v <= n);
    if r.stack {
        // (the spell being cast is not on the stack yet)
        let takes = |it: &&StackItem| match it.kind {
            StackKind::Spell => it.card.is_some_and(|x| {
                let d = g.db.get(x);
                named(d.types, d.perm || d.land, &|s| d.has_subtype(s), true)
            }),
            _ => r.abilities,
        };
        return g.stack.iter().filter(takes).count() >= r.n as usize;
    }
    let mut found = 0;
    for q in g.players.iter().filter(|q| q.alive && whose(q.id)) {
        if r.graveyard {
            // a spell cast from the graveyard is on the stack by then: no target of its own
            let mut own = q.id == p && !q.hand.contains(&c);
            for &x in q.gy.iter() {
                if own && x == c {
                    own = false;
                    continue;
                }
                let d = g.db.get(x);
                let bound = r.bound.as_deref().is_none_or(|b| match b {
                    "mv" => held(d.cmc as i32),
                    "pow" => held(d.pow),
                    _ => held(d.tgh),
                });
                if named(d.types, d.perm || d.land, &|s| d.has_subtype(s), bound) {
                    found += 1;
                    if found >= r.n {
                        return true;
                    }
                }
            }
            continue;
        }
        let lands = q.lands.iter().copied().filter(|l| !q.perms.contains(l));
        for m in q.perms.iter().copied().chain(lands) {
            if g.perm(m).phased || r.combat && !g.in_combat.contains(&m) || r.tapped && !g.perm(m).tapped {
                continue;
            }
            let bound = r.bound.as_deref().is_none_or(|b| match b {
                "mv" => held(mana_value(g, m) as i32),
                "pow" => held(epow(g, m)),
                _ => held(etgh(g, m)),
            });
            let sub = |s: &str| crate::engine::chars::subtypes(g, m).iter().any(|x| x.eq_ignore_ascii_case(s));
            if !named(ptypes(g, m), true, &sub, bound) {
                continue;
            }
            // (asked last: it reads every static on the battlefield)
            let hidden = if q.id == p {
                untargetable_by_its_controller(g, m, spell)
            } else {
                untargetable(g, m)
                    || protected_from(g, m, spell)
                    || crate::impls::tymna_cards::hexproof_from(g, m, spell)
            };
            if !hidden {
                found += 1;
                if found >= r.n {
                    return true;
                }
            }
        }
    }
    found >= r.n
}

/// card c's compiled spell has to destroy, exile or bounce a target and p has none it would take: cast, it would do
/// nothing (CR 601.2c: it couldn't be cast at all without a legal target)
pub fn nothing_to_aim_at(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if !(d.instant || d.sorcery) {
        return false;
    }
    if lacks_targets(g, p, c) {
        return true;
    }
    // a removal spell (modal ones and those with their own code too) with no permanent of an opponent's it takes and no
    // face to burn, unless one of its modes asks for no permanent
    if d.tag(Tag::Rem) && !d.tag(Tag::Wipe) && !has_targetless_mode(g, c) {
        let t = &d.tags;
        let kind = t.str(Tag::Rem).unwrap_or("destroy");
        let tgt = t.str(Tag::Tgt).unwrap_or("c");
        let face = d.tag(Tag::Face) && g.opps(p).any(|q| crate::human::legal::player_targetable(g, q));
        if !face && !crate::engine::removal::has_legal_target(g, p, kind, tgt, t.has(Tag::Mv4), Some(c)) {
            return true;
        }
    }
    if g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return false;
    }
    abilities(g, c).iter().any(|a| {
        matches!(a, Ability::Spell { effects } if effects.iter().any(|e| {
            matches!(e.kind.as_str(), "destroy" | "exile" | "bounce" | "tuck")
                && e.what.as_ref().is_some_and(|s| {
                    s.sel.as_deref() == Some("target")
                        && !s.upto.unwrap_or(false)
                        && !has_harmful_target(g, p, s, c)
                })
        }))
    })
}

/// card c's compiled modal spell has a mode that can be chosen with no permanent to aim at (a player loses life, a card
/// returns from a graveyard): the spell may be cast with no permanent target
pub fn has_targetless_mode(g: &Game, c: CardId) -> bool {
    let needs_permanent = |e: &Effect| {
        let aimed = |s: &Sel| {
            s.sel.as_deref() == Some("target")
                && !s.upto.unwrap_or(false)
                && s.filter.as_ref().and_then(|f| f.kind.as_deref()) != Some("spell")
        };
        e.what.as_ref().is_some_and(aimed) || matches!(&e.to, Some(To::Sel(s)) if aimed(s))
    };
    abilities(g, c).iter().any(|a| {
        matches!(a, Ability::Spell { effects }
            if effects.iter().flat_map(|e| e.modes.iter()).any(|mode| !mode.iter().any(needs_permanent)))
    })
}

/// may person p aim card c's spell at m? A card with its own resolving code answers for its targets (Heartless Act
/// also removes counters). A modal spell's mode is chosen afterwards, so one mode that takes m, or that aims at no
/// permanent, is enough
pub fn spell_allows(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    if g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return true;
    }
    let abs = abilities(g, c);
    let mut modes = abs.iter().filter_map(|a| match a {
        Ability::Spell { effects } => Some(effects),
        _ => None,
    });
    let modes: Vec<&Vec<Effect>> = modes.by_ref().flatten().flat_map(|e| e.modes.iter()).collect();
    if modes.is_empty() {
        return Allowed::new(g, Some(c)).takes(g, p, m);
    }
    // a mode's permanent targets: what it destroys, exiles, returns or damages. A mode with none makes no permanent a
    // target (choosing it, the spell asks for none)
    modes.iter().any(|mode| {
        mode.iter().any(|e| {
            let takes = |f: Option<&Filter>| f.is_none_or(|f| matches(g, p, m, Some(f), None));
            if let Some(s) = e.what.as_ref().filter(|s| s.sel.as_deref() == Some("target")) {
                return takes(s.filter.as_ref());
            }
            match &e.to {
                Some(To::Sel(s)) if s.sel.as_deref() == Some("target") => takes(s.filter.as_ref()),
                Some(To::Sel(s)) if s.sel.as_deref() == Some("any_target") => {
                    let t = crate::engine::values::ptypes(g, m);
                    t.has(Types::CREATURE) || t.has(Types::PLANESWALKER)
                }
                _ => false,
            }
        })
    })
}

/// A compiled modal spell's cast-time choice. A spell with hand-written resolution owns its choices itself.
pub fn choose_spell_modes(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    if !ctx.modes.is_empty() || ctx.mode.is_some() || g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return Ok(());
    }
    let abs = abilities(g, c);
    let Some(e) = abs.iter().find_map(|a| match a {
        Ability::Spell { effects } => effects.iter().find(|e| e.kind == "modal"),
        _ => None,
    }) else {
        return Ok(());
    };
    let viable: Vec<usize> = (0..e.modes.len())
        .filter(|&i| {
            g.db.get(c)
                .targets
                .as_ref()
                .and_then(|t| t.modes.get(i))
                .is_none_or(|rs| rs.iter().all(|r| has_targets(g, p, c, r)))
        })
        .collect();
    let k = (e.choose.unwrap_or(1) as usize).min(viable.len());
    ctx.modes = if crate::human::is_human(g, p) {
        let offered: Vec<_> = viable.iter().map(|&i| e.modes[i].clone()).collect();
        crate::human::choices::pick_modes(g, p, &offered, k, &g.db.get(c).name)?
            .into_iter()
            .map(|i| viable[i])
            .collect()
    } else {
        let cols = g.db.get(c).colors;
        let dctx = DslCtx { target: ctx.target, x: ctx.x, ..Default::default() };
        let mut order: Vec<_> = e
            .modes
            .iter()
            .enumerate()
            .filter(|(i, _)| viable.contains(i))
            .map(|(i, ms)| {
                (
                    i,
                    ctx.target.map_or(0, |t| takes_named(g, p, ms, t, None)),
                    mode_value(g, p, ms, Some(c), &dctx, cols),
                )
            })
            .collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
        order.into_iter().take(k).map(|x| x.0).collect()
    };
    Ok(())
}

/// Whether one of the chosen modes needs a permanent target from the generic cast picker.
pub fn chosen_modes_need_permanent(g: &Game, c: CardId, ctx: &Ctx) -> bool {
    if ctx.modes.is_empty() {
        return true;
    }
    let aimed = |s: &Sel| {
        s.sel.as_deref() == Some("target")
            && !s.upto.unwrap_or(false)
            && s.filter.as_ref().and_then(|f| f.kind.as_deref()) != Some("spell")
    };
    abilities(g,c).iter().any(|a|matches!(a,Ability::Spell{effects} if effects.iter().any(|e|e.kind=="modal" && ctx.modes.iter().any(|&i|e.modes.get(i).is_some_and(|ms|ms.iter().any(|e|e.what.as_ref().is_some_and(aimed)||matches!(&e.to,Some(To::Sel(s)) if aimed(s))))))))
}

/// Permanent targets of the modes already chosen, rather than the union of every mode.
pub fn chosen_mode_allows(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx, m: PermId) -> bool {
    if ctx.modes.is_empty() {
        return true;
    }
    abilities(g, c).iter().any(|a| {
        matches!(a, Ability::Spell { effects } if effects.iter().any(|e| {
            e.kind == "modal" && ctx.modes.iter().any(|&i| e.modes.get(i).is_some_and(|mode| {
                mode.iter().any(|e| {
                    let sel = e.what.as_ref().or(match &e.to { Some(To::Sel(s)) => Some(&**s), _ => None });
                    sel.is_some_and(|s| matches!(s.sel.as_deref(), Some("target" | "any_target"))
                        && matches(g, p, m, s.filter.as_ref(), None))
                })
            }))
        }))
    })
}

/// the filter of the mass destroy or exile card c's spell was compiled to
pub fn mass_filter(g: &Game, c: CardId) -> Option<Filter> {
    abilities(g, c).iter().find_map(|a| match a {
        Ability::Spell { effects } => effects.iter().find_map(|e| {
            let s = e.what.as_ref().filter(|_| matches!(e.kind.as_str(), "destroy" | "exile"))?;
            (s.sel.as_deref() == Some("all")).then(|| s.filter.clone()).flatten()
        }),
        _ => None,
    })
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
            .flat_map(|q| g.creature_field(q.id).copied())
            .filter(|&m| matches(g, p, m, sel.filter.as_ref(), src))
            .collect(),
        Some("event") => ctx.event_perm.into_iter().collect(),
        _ => choose_target(g, p, sel, harmful, ctx, src, spell).into_iter().collect(),
    }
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

/// does a "destroy / exile / return all" with this filter take an artifact token of mana value 0 (a counted token)?
fn takes_counted_tokens(f: Option<&Filter>) -> bool {
    let Some(f) = f else { return true };
    let kind = f.kind.as_deref();
    matches!(kind, None | Some("artifact" | "permanent" | "nonland" | "noncreature" | "ac" | "acp" | "ae"))
        && f.min_mv.is_none_or(|v| v == 0)
        && f.subtype.as_deref().is_none_or(str::is_empty)
        && f.keyword.is_none()
        && f.min_pow.is_none()
        && f.max_pow.is_none()
        && [f.nontoken, f.legendary, f.tapped, f.attacking, f.enchanted, f.counters].iter().all(|&x| x != Some(true))
        && f.color.as_deref().is_none_or(str::is_empty)
        && f.min_tgh.is_none()
        && f.max_tgh.is_none()
        && f.max_pt.is_none()
}

fn snapshot(g: &Game, m: PermId, ctx: &mut DslCtx) {
    let x = g.perm(m);
    ctx.snapshot = Some((epow(g, m), x.tgh + x.plus, crate::engine::values::mana_value(g, m)));
    ctx.target_owner = Some(x.owner);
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
        "return_exiled" => "return the cards exiled with it to their owner's hand".to_string(),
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
    g.player(q).lands.iter().filter(|&&m| g.perm(m).cd.is_some_and(|c| !g.db.get(c).basic)).count() as i32
}

/// p has a use for its own graveyard now: a reanimation spell or Yawgmoth's Will in hand, or a graveyard engine out
fn gy_payoff(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    pl.hand.iter().any(|&c| g.db.get(c).tag(Tag::Rean) || g.db.get(c).tag(Tag::Yawg))
        || pl.perms.iter().any(|&m| g.perm(m).ability_cd().is_some_and(|c| g.db.get(c).tag(Tag::Rean)))
}

/// "Target player mills N cards" (Glimpse the Unthinkable): the AI mills itself when its graveyard pays off now,
/// else the opponent closest to milling out (a library of N or fewer: that player loses at the next draw), else the
/// one it fears most
fn mill_target(g: &Game, p: PlayerId, k: i32, cols: Colors) -> Option<PlayerId> {
    if gy_payoff(g, p) && g.player(p).library.len() as i32 > k + 5 {
        return Some(p);
    }
    let opps: Vec<PlayerId> = g.opps(p).filter(|&q| !crate::engine::values::player_hexproof_from(g, q, cols)).collect();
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
    depth: u32,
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
        "draw_per_removed" => {
            for q in ctx.removed.clone() {
                if g.player(q).alive {
                    zones::draw(g, q, 1, false)?;
                }
            }
        }
        "draw" => {
            // practice mode: Braingeyser says "target player draws X cards" (written "you draw" for the AI, which
            // targets itself); a person names the player as it is cast (`ctx.face`)
            let chosen = (spell.is_some_and(|c| &*g.db.get(c).name == "Braingeyser") && crate::human::is_human(g, p))
                .then_some(ctx.face)
                .flatten()
                .filter(|&q| g.player(q).alive);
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
                let k = n(g, ctx);
                zones::draw(g, q, k.max(0) as u32, false)?;
            }
        }
        "damage" => {
            let dmg = (n(g, ctx) + has(g, p, Tag::Thor) as i32) * crate::impls::kuja::flare_star(g, src); // Trance Kuja: a Wizard's damage is doubled
            let eff = dmg;
            let to = match &e.to {
                Some(To::Sel(s)) => (**s).clone(),
                _ => Sel::default(),
            };
            // a permanent's damage (not a spell's): a source with lifelink gains what it deals (CR 702.15b), read now
            let by = crate::human::choices::by(g, src.filter(|_| spell.is_none()));
            let mut dealt = 0; // what the effect dealt, to gain when the source has lifelink
            match to.sel.as_deref() {
                Some("any_target") if crate::human::is_human(g, p) => {
                    let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                        Some(c) => g.db.get(c).name.to_string(),
                        None => "Damage".to_string(),
                    };
                    crate::human::choices::deal_damage_from(
                        g,
                        p,
                        dmg,
                        &what,
                        "triggers",
                        src.filter(|_| spell.is_none()),
                    )?;
                }
                Some("any_target") => {
                    let cols = src_colors(g, src, spell);
                    let tg: Vec<PermId> = opps
                        .iter()
                        .flat_map(|&q| g.creature_field(q).copied())
                        .filter(|&m| {
                            g.is_creature(m)
                                && !untargetable(g, m)
                                && etgh(g, m) <= eff
                                && !protected_from(g, m, cols)
                                && !crate::impls::tymna_cards::hexproof_from(g, m, cols)
                        })
                        .collect();
                    let best = max_by(&tg, |m| pval(g, m));
                    let lethal: Vec<PlayerId> = opps.iter().copied().filter(|&q| g.player(q).life <= eff).collect();
                    if let Some(&q) = lethal.first() {
                        dealt = crate::engine::life::lose_life_dealt(g, q, dmg, Some(p), kind, None)?;
                    } else if let Some(b) = best.filter(|&b| pval(g, b) >= 3.0) {
                        snapshot(g, b, ctx);
                        dealt = crate::engine::life::removal_damage(g, p, by.map(|x| x.0), b, dmg, spell)?;
                    } else if let Some(q) = min_by(&opps, |q| g.player(q).life as f64) {
                        dealt = crate::engine::life::lose_life_dealt(g, q, dmg, Some(p), kind, None)?;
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
                        if q != p {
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
                _ => {
                    for m in select(g, p, &to, true, ctx, src, spell) {
                        if to.sel.as_deref() == Some("target") {
                            snapshot(g, m, ctx);
                        }
                        let amt = if g.perm(m).owner != p { eff } else { dmg };
                        if to.sel.as_deref() != Some("target") || etgh(g, m) > amt {
                            let actual = crate::engine::life::creature_damage(g, p, by.map(|x| x.0), m, amt);
                            crate::impls::shelob::damaged(g, by.map(|x| x.0), m, actual);
                        }

                        if etgh(g, m) <= amt {
                            if to.sel.as_deref() == Some("target") {
                                let d = crate::engine::life::removal_damage(g, p, by.map(|x| x.0), m, dmg, spell)?;
                                dealt = dealt.saturating_add(d);
                            } else {
                                if by.is_some_and(|x| x.1) {
                                    let d = crate::engine::life::creature_damage(g, p, by.map(|x| x.0), m, amt);
                                    dealt = dealt.saturating_add(d);
                                }
                                zones::die(g, m, "destroy")?;
                            }
                        } else if by.is_some_and(|x| x.1) && g.is_creature(m) {
                            // damage that does not kill is dealt all the same (the AI does not record it on the creature)
                            let d = crate::engine::life::creature_damage(g, p, by.map(|x| x.0), m, amt);
                            dealt = dealt.saturating_add(d);
                        }
                    }
                }
            }
            if let Some((s, ll)) = by {
                crate::engine::life::lifelink(g, s, ll, dealt)?;
            }
        }
        "destroy" | "exile" | "bounce" | "tuck" => {
            let sel = sel_or_empty(&e.what);
            ctx.destroying.set(e.kind == "destroy");
            let mut ms = select(g, p, &sel, true, ctx, src, spell);
            ctx.destroying.set(false);
            if e.kind == "bounce"
                && let Some(t) = src.and_then(|s| crate::impls::garland::ropemaster_target(g, p, s))
            {
                ms = vec![t]; // Peerless Ropemaster re-crowns: our tapped Garland is the target
            }
            if sel.sel.as_deref() == Some("all") {
                // an Eldrazi Monument in the wipe goes last (they are destroyed together, and its controller's
                // creatures are indestructible while it stands): only when some library held one (`monument_deck`)
                if g.monument_deck && e.kind == "destroy" {
                    ms.sort_by_key(|&m| g.perm(m).ability_name(&g.db) == crate::impls::marchesa::MONUMENT); // stable: false first
                }
                let wipe_kind: Sym = match e.kind.as_str() {
                    "exile" => "exile",
                    "bounce" => "evac",
                    _ => "destroy",
                };
                let mut hit = wipe_owners(g, &ms);
                // the counted tokens are not in `perms`: their owners answer the wipe with the rest
                let tokens: Vec<PlayerId> = if takes_counted_tokens(sel.filter.as_ref()) {
                    let whose = sel.filter.as_ref().and_then(|f| f.controller.as_deref());
                    g.players
                        .iter()
                        .filter(|q| q.alive && q.tokens_there().total() > 0)
                        .map(|q| q.id)
                        .filter(|&q| !(whose == Some("you") && q != p || whose == Some("opp") && q == p))
                        .collect()
                } else {
                    vec![]
                };
                let unheard: Vec<PlayerId> = tokens.iter().copied().filter(|q| !hit.contains(q)).collect();
                hit.extend(unheard);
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
                    for q in tokens {
                        let how = match e.kind.as_str() {
                            "destroy" => zones::Swept::Destroyed,
                            "exile" => zones::Swept::Exiled,
                            _ => zones::Swept::Returned,
                        };
                        let pr = prot.iter().find(|y| y.0 == q).and_then(|y| y.1);
                        if pr == Some("all")
                            || (how == zones::Swept::Destroyed && !crate::engine::removal::reaches_tokens(pr))
                        {
                            continue;
                        }
                        let n = zones::sweep_counter_tokens(g, q, how)?;
                        if how == zones::Swept::Destroyed {
                            ctx.destroyed += n as i32;
                        }
                    }
                    for m in ms {
                        let x = g.perm(m);
                        if !x.on_bf || x.phased {
                            continue;
                        }
                        let owner = x.owner;
                        let pr = prot.iter().find(|y| y.0 == x.owner).and_then(|y| y.1);
                        if e.kind == "destroy" && crate::engine::removal::shields(g, pr, m) {
                            continue;
                        }
                        match e.kind.as_str() {
                            "destroy" => {
                                zones::die(g, m, "destroy")?;
                                ctx.destroyed += i32::from(!g.perm(m).on_bf);
                            }
                            "exile" => zones::exile_perm(g, m)?,
                            "bounce" => {
                                if zones::ceases(g, m) {
                                    zones::leave(g, m)?
                                } else {
                                    zones::bounce(g, m)?
                                }
                            }
                            _ => zones::tuck(g, m)?,
                        }
                        if !g.perm(m).on_bf {
                            ctx.removed.push(owner);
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
                // "it", "that creature", itself: not a target
                let aimed = !matches!(sel.sel.as_deref(), Some("self" | "event"));
                for m in ms {
                    snapshot(g, m, ctx);
                    // "until this leaves the battlefield": nothing is exiled if it has left already (610.3b)
                    let holder = e.until.as_ref().and(src);
                    if holder.is_some_and(|s| !g.perm(s).on_bf) {
                        continue;
                    }
                    let (was_on, token, card, owner) = {
                        let x = g.perm(m);
                        (x.on_bf, x.token, x.phys.or(x.cd), x.orig)
                    };
                    if aimed {
                        apply_removal(g, Some(p), m, &e.kind, spell)?;
                    } else {
                        crate::engine::removal::apply_removal_each(g, Some(p), m, &e.kind, spell)?;
                    }
                    if let (Some(s), Some(cd)) = (holder, card)
                        && was_on
                        && !token
                        && !g.perm(m).on_bf
                        && g.player(owner).exile.contains(&cd)
                    {
                        crate::impls::common::hold_until_leaves(g, s, owner, cd, true);
                    }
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
            let spec = Tokens {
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
                        crate::human::gaps_t2::pick_player(g, p, &what)?.into_iter().collect()
                    }
                }
            } else {
                players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols)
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
                for i in 0..g.players.len() {
                    for m in g.creature_field(PlayerId(i as u8)).copied().collect::<Vec<_>>() {
                        if g.is_creature(m) && etgh(g, m) <= 0 {
                            zones::die(g, m, "destroy")?;
                        }
                    }
                }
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
                crate::engine::remade::keyword(g, m, kw);
            }
        }
        "search" => {
            let by = spell.or_else(|| src.and_then(|m| g.perm(m).cd)).map(|c| g.db.get(c).name.to_string());
            search(g, p, e, by.as_deref().unwrap_or(""))?
        }
        "reanimate" => {
            if crate::impls::t45_winota::jailed(g) {
                return Ok(()); // --- Tiers 4/5 (winota): Soulless Jailer: permanent cards in graveyards can't enter
            }
            let f = e.filter.clone().unwrap_or(Filter { kind: Some("creature".into()), ..Filter::default() });
            let own = spell.or_else(|| src.and_then(|m| g.perm(m).phys.or(g.perm(m).cd))); // "another" card: not the source itself
            if e.all == Some(true) {
                // --- Tiers 1/2 (kaalia-sythis): "return all ... cards from your graveyard to the battlefield"
                let cs: Vec<CardId> =
                    g.player(p).gy.iter().copied().filter(|&c| card_matches_except(g, c, Some(&f), own)).collect();
                let tapped = e.tapped == Some(true);
                let mut lands = 0;
                for c in cs {
                    let gy = &mut g.player_mut(p).gy;
                    let Some(i) = gy.iter().position(|&x| x == c) else { continue };
                    gy.remove(i);
                    if g.db.get(c).land {
                        g.add_land_entering(p, c, tapped);
                        lands += 1;
                    } else {
                        let m = zones::enter(g, p, c, Enter::default())?;
                        if tapped {
                            g.perm_mut(m).tapped = true;
                        }
                    }
                    crate::glog!(g, "    {} returns to the battlefield", g.db.get(c).name);
                }
                for _ in 0..lands {
                    zones::landfall(g, p)?;
                }
                return Ok(());
            }
            let mut pool: Vec<(CardId, PlayerId)> = g
                .player(p)
                .gy
                .iter()
                .copied()
                .filter(|&c| card_matches_except(g, c, Some(&f), own))
                .map(|c| (c, p))
                .collect();
            if e.from.as_deref() == Some("any") {
                for q in g.opps(p).collect::<Vec<_>>() {
                    pool.extend(
                        g.player(q)
                            .gy
                            .iter()
                            .copied()
                            .filter(|&c| card_matches_except(g, c, Some(&f), own))
                            .map(|c| (c, q)),
                    );
                }
            }
            // practice mode: the person picks the card (a target of the ability: no way out)
            let best = if crate::human::is_human(g, p) && !pool.is_empty() {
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
                pool.iter()
                    .max_by(|a, b| {
                        let (x, y) = (g.db.get(a.0), g.db.get(b.0));
                        (x.bomb, x.pow, x.cmc).cmp(&(y.bomb, y.pow, y.cmc))
                    })
                    .copied()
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
            let own = spell.or_else(|| src.and_then(|m| g.perm(m).phys.or(g.perm(m).cd))); // "another" card: not the source itself
            let cs: Vec<CardId> =
                g.player(p).gy.iter().copied().filter(|&c| card_matches_except(g, c, e.filter.as_ref(), own)).collect();
            // practice mode: the person picks the card (a target of the spell: no way out)
            let pick = if let (Some(_), Some(t)) = (spell, ctx.card_target) {
                // chosen as the spell was cast: that card if it is still there and still a match, otherwise nothing
                // happens (CR 608.2b); no prompt and no new pick
                cs.contains(&t).then_some(t)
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
                cs.iter().max_by_key(|&&c| (g.db.get(c).bomb, g.db.get(c).cmc)).copied()
            };
            if let Some(c) = pick {
                let pl = g.player_mut(p);
                let i = pl.gy.iter().position(|&x| x == c).unwrap();
                pl.gy.remove(i);
                pl.hand.push(c);
            }
        }
        "discard" => {
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols) {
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
                && crate::human::is_human(g, p)
                && ctx.face.is_some_and(|q| g.player(q).alive)
            {
                ctx.face.into_iter().collect() // a person chose the player as they cast it
            } else if e.who.as_deref() == Some("target_player") {
                mill_target(g, p, n(g, ctx), cols).into_iter().collect()
            } else {
                players_from(g, p, Some(e.who.as_deref().unwrap_or("you")), ctx, cols)
            };
            for q in qs {
                let k = n(g, ctx);
                zones::mill(g, q, k.max(0) as usize)?;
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
                        .creature_field(q)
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
            for m in g.creature_field(p).copied().collect::<Vec<_>>() {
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
                        + crate::engine::mana::land_colors_now(g, p, l).count() as i32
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
            let mut ms = vec![];
            for m in select(g, p, &sel, false, ctx, src, spell) {
                if !target_ok(g, p, &sel, m)? {
                    continue;
                }
                ms.push(m);
            }
            crate::engine::zones::phase_out(g, &ms);
        }
        "blink" => {
            let sel = sel_or_empty(&e.what);
            let ms: Vec<PermId> = if sel.upto == Some(true) || sel.sel.as_deref() == Some("target") {
                // only blink a nontoken creature that gets something from entering again
                let pl_c = g.player(p);
                let (cmd, cmd2) = (pl_c.cmd, pl_c.cmd2);
                let cands: Vec<PermId> = g
                    .creature_field(p)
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
                        .creature_field(p)
                        .copied()
                        .filter(|&m| {
                            g.is_creature(m) && !g.perm(m).phased && matches(g, p, m, sel.filter.as_ref(), src)
                        })
                        .collect();
                    let up = Sel { upto: Some(true), ..sel.clone() };
                    let t = if mine.is_empty() { None } else { ask_target(g, p, &mine, &up, src, spell) };
                    ms = t.into_iter().collect();
                }
                ms
            } else {
                select(g, p, &sel, false, ctx, src, spell)
            };
            for m in ms {
                let x = g.perm(m);
                if let Some(cd) = x.phys.or(x.cd) // (a copy comes back as its own card)
                    && x.owner == p
                    && !x.token
                {
                    let (is_cmd, orig) = (x.is_cmd, x.orig); // a commander stays the commander through the blink
                    zones::leave(g, m)?;
                    let n = zones::enter(g, p, cd, Enter { orig: Some(orig), ..Enter::default() })?;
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
        "return_exiled" => {
            if let Some(src) = src {
                crate::impls::common::return_exiled_to_hand(g, src);
            }
        }
        "exile_graveyard" => {
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("each_player")), ctx, cols) {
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
        "modal" => {
            if !ctx.modes.is_empty() {
                let mut picked = ctx.modes.clone();
                picked.sort_unstable(); // modes resolve in printed order (CR 700.2d)
                for i in picked {
                    if let Some(mode) = e.modes.get(i) {
                        execute(g, p, mode, src, ctx, spell, depth + 1)?;
                    }
                }
                return Ok(());
            }
            let k = (e.choose.unwrap_or(1) as usize).min(e.modes.len());
            if crate::human::is_human(g, p) {
                let what = match spell.or(src.and_then(|m| g.perm(m).cd)) {
                    Some(c) => g.db.get(c).name.to_string(),
                    None => "Choose".to_string(),
                };
                let picked = crate::human::choices::pick_modes(g, p, &e.modes, k, &what)?;
                for i in picked {
                    execute(g, p, &e.modes[i], src, ctx, spell, depth + 1)?;
                }
            } else {
                let mut order: Vec<(usize, f64)> =
                    e.modes.iter().enumerate().map(|(i, ms)| (i, mode_value(g, p, ms, spell, ctx, cols))).collect();
                // stable, best first; a mode that takes the target named as the spell was cast goes before one that does not
                let named = |i: usize| ctx.target.map_or(0, |t| takes_named(g, p, &e.modes[i], t, src));
                order.sort_by(|a, b| named(b.0).cmp(&named(a.0)).then(b.1.total_cmp(&a.1)));
                for &(i, _) in order.iter().take(k) {
                    execute(g, p, &e.modes[i], src, ctx, spell, depth + 1)?;
                }
            }
        }
        "blight" => {
            // --- Tiers 1/2 (lathril): "each opponent blights 1" (High Perfect Morcant)
            let k = n(g, ctx);
            for q in players_from(g, p, Some(e.who.as_deref().unwrap_or("each_opponent")), ctx, cols) {
                crate::impls::t12_lathril::blight(g, q, k)?;
            }
        }
        "creature_backlash" => {
            // --- Tiers 4/5 (prosper): each creature deals 1 damage to its controller (Rakdos Charm)
            for q in g.players.iter().filter(|x| x.alive).map(|x| x.id).collect::<Vec<_>>() {
                let k = g.creature_field(q).filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() as i32;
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
                let tapped = crate::engine::turn::land_enters_tapped(g, p, c);
                let l = g.add_land(p, c, tapped);
                zones::landfall(g, p)?;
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

/// search effects: a land to the battlefield or hand, or a card matching the filter, with the card `by`
fn search(g: &mut Game, p: PlayerId, e: &Effect, by: &str) -> Res {
    let f = e.filter.clone().unwrap_or_default();
    let to = match &e.to {
        Some(To::Zone(z)) => z.as_str(),
        _ => "hand",
    };
    let k = match &e.n {
        Some(Num::Int(k)) => *k,
        _ => 1,
    };
    let tapped = e.tapped == Some(true);
    for _ in 0..k {
        if f.kind.as_deref() == Some("land") && to == "battlefield" {
            zones::land_ramp(g, p, 1, tapped)?;
            continue;
        }
        // a basic land to hand; "a land card" (Sylvan Scrying) takes any land through the pick below (it took a basic
        // only, so a land tutor never found Gaea's Cradle)
        if f.kind.as_deref() == Some("land") && to == "hand" && f.basic == Some(true) {
            zones::land_to_hand(g, p)?;
            continue;
        }
        let cands: Vec<CardId> =
            zones::searchable(g, p).into_iter().filter(|&c| card_matches(g, c, Some(&f))).collect();
        if cands.is_empty() {
            return Ok(());
        }
        let c = if crate::human::is_human(g, p) {
            // practice mode: the person searches
            let fc = f.clone();
            let mut prompt = "Search your library".to_string();
            if let Some(t) = f.kind.as_deref().filter(|t| *t != "any") {
                prompt.push_str(&format!(" for {t} card"));
            }
            let got = crate::human::choices::search(
                g,
                p,
                &|g: &Game, x: CardId| card_matches(g, x, Some(&fc)),
                1,
                &prompt,
                true,
            )?;
            let Some(&c) = got.first() else { return Ok(()) };
            g.player_mut(p).library.push(c); // put back: removed below like the AI's pick
            c
        } else {
            let pick = crate::ai::dsl_search_pick(g, p, &f, &cands);
            pick.unwrap_or_else(|| max_by(&cands, |c| card_value(g, p, c) * 1000.0 + g.db.get(c).cmc as f64).unwrap())
        };
        let lib = &mut g.player_mut(p).library;
        if let Some(i) = lib.iter().position(|&x| x == c) {
            lib.remove(i);
        }
        if let Some(a) = zones::agent_for(g, p) {
            zones::agent_take(g, a, p, c); // Opposition Agent
            continue;
        }
        match to {
            "battlefield" => {
                if g.db.get(c).land {
                    g.add_land(p, c, tapped);
                } else {
                    zones::enter(g, p, c, Enter::default())?;
                }
            }
            "graveyard" => g.player_mut(p).gy.push(c),
            "top" => {
                crate::engine::tutors::shuffle_library(g, p);
                crate::engine::tutors::put_known_top(g, p, c); // --- ai-fix: B: p knows the card it put there
            }
            _ => {
                g.player_mut(p).hand.push(c);
                g.player_mut(p).seen.insert(c);
            }
        }
        g.player_mut(p).stat("tutored", 1);
        if !matches!(to, "battlefield" | "graveyard") {
            crate::ai::rules::mark_tutored(g, p, c); // --- phase4-rules
        }
        if matches!(to, "battlefield" | "graveyard") {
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
        modes: if ctx.modes.is_empty() && ctx.mode == Some("damage") { vec![0] } else { ctx.modes.clone() },
        x: ctx.x,
        target: ctx.target,
        face: ctx.face,
        card_target: ctx.cards.first().copied(),
        x_paid: g.db.get(c).xcount > 0,
        ..DslCtx::default()
    };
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
    if !active(g) || g.over || g.dsl_depth > MAX_DEPTH {
        return Ok(());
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
            // (a permanent without abilities has no compiled trigger; one that died with its own still has them)
            let Some(cd) = x.cd.filter(|_| !x.neutered) else { continue };
            if !g.db.get(cd).has_dsl() || (x.phased && Some(src) != kw.dying) {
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
    execute(g, p, effects, Some(src), &mut ctx, None, 0)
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
            let ty = crate::engine::cast::current_characteristics(g, c).0;
            let ok = match spell.as_deref().unwrap_or("any") {
                "instant_or_sorcery" => ty.has(Types::INSTANT.union(Types::SORCERY)),
                "noncreature" => !ty.has(Types::CREATURE),
                "creature" => ty.has(Types::CREATURE),
                "artifact" => ty.has(Types::ARTIFACT),
                "enchantment" => ty.has(Types::ENCHANTMENT),
                "legendary" => ty == d.types && d.tag(Tag::Leg),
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
    x.ability_cd().map_or(0, |cd| printed_toxic(g.db.get(cd)))
}

/// the toxic N a card's compiled abilities give
pub fn printed_toxic(d: &crate::cards::CardDef) -> i32 {
    d.abilities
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

/// does this mode take the target `t`: 2, and it removes it; 1, its damage would not; 0, it names another kind of thing
fn takes_named(g: &Game, p: PlayerId, ms: &[Effect], t: PermId, src: Option<PermId>) -> u8 {
    if !g.perm(t).on_bf {
        return 0;
    }
    let of = |e: &Effect| {
        let sel = e.what.as_ref().or(match &e.to {
            Some(To::Sel(s)) => Some(&**s),
            _ => None,
        })?;
        (sel.sel.as_deref() == Some("target") && matches(g, p, t, sel.filter.as_ref(), src)).then_some(())?;
        Some(match e.kind.as_str() {
            "destroy" | "exile" | "bounce" | "tuck" => 2,
            "damage" => {
                let n = e.n.as_ref().and_then(|n| match n {
                    Num::Int(n) => Some(*n),
                    _ => None,
                });
                let left =
                    if g.is_creature(t) { crate::engine::values::etgh(g, t) } else { g.perm(t).loyalty.unwrap_or(0) };
                if n.is_some_and(|n| n >= left) { 2 } else { 1 }
            }
            _ => 0,
        })
    };
    ms.iter().filter_map(of).max().unwrap_or(0)
}

/// a context for choosing a target outside a resolving effect, `destroying` it or not
fn destroying(destroying: bool) -> DslCtx {
    DslCtx { destroying: std::cell::Cell::new(destroying), ..DslCtx::default() }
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
                        let ms = select(g, p, &sel, true, &DslCtx::default(), None, spell);
                        v +=
                            ms.iter().map(|&m| pval(g, m) * if g.perm(m).owner != p { 1.0 } else { -1.2 }).psum() / 2.0;
                    }
                    Some("player") if d == "damage" && per_player_n(e).is_some() => {
                        // each player's own count, yours against you; an opponent it kills is worth a lot
                        let f = per_player_n(e).unwrap();
                        let k = |q: PlayerId| (f(g, q) * e.mult.unwrap_or(1)) as f64;
                        for q in g.opps(p) {
                            v += 0.6 * k(q) + if k(q) >= g.player(q).life as f64 { 20.0 } else { 0.0 };
                        }
                        v -= 0.9 * k(p) + if k(p) >= g.player(p).life as f64 { 100.0 } else { 0.0 };
                    }
                    Some("player") | Some("any_target") if d == "damage" => {
                        v += 0.6
                            * n
                            * if sel.who.as_deref() == Some("each_opponent") { g.opps(p).count() as f64 } else { 1.0 };
                    }
                    _ => match choose_target(g, p, &sel, true, &destroying(d == "destroy"), None, spell) {
                        None => v -= 1.0,
                        Some(t) if d == "destroy" && crate::engine::values::indestructible(g, t) => v -= 1.0,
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
                let n = |q: PlayerId| g.creature_field(q).filter(|&&m| g.is_creature(m)).count() as i32;
                for q in g.opps(p) {
                    v += 0.15 * n(q) as f64 + if n(q) >= g.player(q).life { 20.0 } else { 0.0 };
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

pub fn mode_value(g: &Game, p: PlayerId, ms: &[Effect], spell: Option<CardId>, ctx: &DslCtx, cols: Colors) -> f64 {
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
                .creature_field(q)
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
    (gn, pips)
}

/// A person pays an ability's mana from the pool as the ability of `src`: mana restricted to abilities of its kind (Eldrazi
/// Temple's {C}{C} for a colourless Eldrazi, Secluded Courtyard's for a creature of the chosen type) may pay it. Restored
/// whatever the outcome.
fn pay_ability_cost(g: &mut Game, p: PlayerId, src: PermId, cost: &model::Cost, dry: bool) -> Res<bool> {
    let human = crate::human::is_human(g, p);
    let prev = human.then(|| g.player_mut(p).pool.spending.replace(crate::human::mana::Spending::Perm(src)));
    let paid = pay_ability_cost_in(g, p, src, cost, dry);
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
    if cost.life.is_some_and(|l| g.player(p).life <= l + 5) {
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
                .creature_field(p)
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
            .creature_field(p)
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
            let Some(f0) = min_by(&fods, |m| pval(g, m)) else { return Ok(false) };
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
    let mut gn = gn;
    if let Some(k) = cost.x.filter(|&k| k > 0) {
        // an {X} cost: the largest X the mana pays (at least 1: X = 0 does nothing worth a card)
        let xv = (1..=30u32).take_while(|&x| can(&mut *g, gn + k * x)).last().unwrap_or(0);
        if xv == 0 {
            return Ok(false);
        }
        gn += k * xv;
        LAST_X.with(|c| c.set(xv as i32));
    }
    let payable = can(g, gn);
    if !payable {
        return Ok(false);
    }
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
    if land_tap {
        crate::impls::lands::pay_without(g, p, src, gn, &pips)?;
    } else if self_tap {
        g.perm_mut(src).tapped = true;
        let paid = pay(g, p, gn, &pips, false);
        g.perm_mut(src).tapped = false; // the {T} cost below taps it, with its tap triggers
        paid?;
    } else {
        pay(g, p, gn, &pips, false)?;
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
    LAST_SAC_MV.with(|c| c.set(fod.map_or(0, |f| crate::engine::values::mana_value(g, f) as i32)));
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

/// (round, player): activated abilities count per round per player, loyalty once per round (Python's (g.round, p.key))
fn round_stamp(g: &Game, p: PlayerId) -> crate::state::TurnStamp {
    crate::state::TurnStamp { round: g.round, active: Some(p) }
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
    if effects.iter().all(|e| e.kind == "add_mana") && cost.sac.is_some() {
        return Ok(None); // sacrificing for mana nobody is waiting to spend: never proactive
    }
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
    if effects.iter().any(|e| e.kind == "return_exiled") {
        // worth the cards under it: each one a card drawn; none, nothing to do
        let n = crate::impls::common::exiled_with(g, src).len();
        if n == 0 {
            return Ok(None);
        }
        u += eff_value("draw") * n as f64;
    }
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
        let Some(cd) = x.ability_cd() else { continue };
        if x.phased || !g.db.get(cd).has_dsl() || crate::engine::values::stopped(g, x.name) {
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
                    if loy + loyalty < 0 {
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
    let Some(cd) = x.ability_cd() else { return vec![] };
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
    let Some(cd) = g.perm(src).ability_cd() else { return Ok(false) };
    activate_ability(g, p, src, cd, idx, idx)
}

/// the activation itself: ability `idx` of card `cd` (src's own, or one Marvin borrows), counted in `act_uses` under `key`
fn activate_ability(g: &mut Game, p: PlayerId, src: PermId, cd: CardId, idx: u16, key: u16) -> Res<bool> {
    let ab = abilities(g, cd);
    let Ability::Activated { cost, effects, .. } = &ab[idx as usize] else { return Ok(false) };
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
    let stamp = round_stamp(g, p);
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
        let aimed = aim(g, p, cd, idx, Some(src));
        let ctx = Ctx { target: aimed, dsl_ab: Some((cd, idx)), ..Ctx::default() };
        let r = crate::engine::stack::ability_window_ex(g, p, Some(src), "ability", None, ctx)?;
        for _ in 0..r.copies {
            let mut copy = DslCtx { target: None, ..dctx.clone() };
            g.as_new_object(|g| execute(g, p, effects, Some(src), &mut copy, None, 0))?; // an ability of its own
        }
        if r.copies > 0 && r.resolves {
            let nm = g.perm(src).name.to_string(); // Rings of Brighthearth: priority before the original resolves
            crate::human::human::copies_priority(g, p, &nm)?;
        }
        if !r.resolves {
            return Ok(true); // countered
        }
        if aimed.is_some() {
            if r.target.is_none_or(|t| !g.perm(t).on_bf) {
                return Ok(true); // its only target is gone: it does nothing
            }
            dctx.target = r.target;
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

/// p uses planeswalker src's loyalty ability idx
pub fn use_loyalty(g: &mut Game, p: PlayerId, src: PermId, idx: u16) -> Res<bool> {
    let Some(cd) = g.perm(src).ability_cd() else { return Ok(false) };
    let ab = abilities(g, cd);
    let Ability::Loyalty { loyalty, effects } = &ab[idx as usize] else { return Ok(false) };
    let stamp = round_stamp(g, p);
    if g.perm(src).loyalty_used == Some(stamp) || !g.perm(src).on_bf {
        return Ok(false);
    }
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
    let aimed = aim(g, p, cd, idx, Some(src));
    let ctx = Ctx { target: aimed, dsl_ab: Some((cd, idx)), ..Ctx::default() };
    let r = crate::engine::stack::ability_window_ex(g, p, Some(src), &format!("{loyalty:+}"), None, ctx)?;
    for _ in 0..r.copies {
        g.as_new_object(|g| execute(g, p, effects, Some(src), &mut DslCtx::base(), None, 0))?; // an ability of its own
    }
    if r.copies > 0 && r.resolves {
        let nm = g.perm(src).name.to_string();
        crate::human::human::copies_priority(g, p, &nm)?;
    }
    if !r.resolves {
        return Ok(true);
    }
    let mut dctx = DslCtx { target: r.target.filter(|_| aimed.is_some()), ..DslCtx::base() };
    if aimed.is_none() || r.target.is_some_and(|t| g.perm(t).on_bf) {
        execute(g, p, effects, Some(src), &mut dctx, None, 0)?;
    }
    flush_held_triggers(g)?;
    if g.perm(src).loyalty.unwrap_or(0) <= 0 && g.perm(src).on_bf {
        // the physical card goes to its owner's graveyard (a transformed Nicol Bolas as its front face, a copy as
        // itself, a token nowhere, a commander on to the command zone)
        zones::leave(g, src)?;
        zones::to_zone_card(g, src, zones::Zone::Gy);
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
        let Some(cd) = x.ability_cd() else { continue };
        let d = g.db.get(cd);
        // --- plan-files-3: a plan's equip for Equipment whose equip is card code only (Champion's Helm)
        let extra = if d.has_dsl() {
            None
        } else {
            crate::ai::plan_data::equip_extra(g, p, &d.name).or_else(|| manual_equip(g, p, &d.tags))
        };
        if (!d.has_dsl() && extra.is_none()) || d.tags.str(Tag::Prot) == Some("boots") {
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
        let cands: Vec<PermId> = g
            .creature_field(p)
            .copied()
            .filter(|&m| {
                g.is_creature(m)
                    && !g.perm(m).phased
                    && !g.perm(m).noatk
                    && !untargetable(g, m)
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
    pay(g, p, n, "", false)?;
    crate::impls::cloud::note_equip(g, p); // Forge Anew: the first equip of the turn is spent
    crate::glog!(g, "  {} equips {} to {}", g.player(p).name, g.perm(src).name, g.perm(target).name);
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
    if !active(g) || g.perm(src).neutered {
        return out;
    }
    let me = g.perm(src).name;
    for &m in g.creature_field(p) {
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

/// the permanent the AI's ability `idx` of card `cd` targets as it goes on the stack (from `src`), if it is removal
/// with a single target (None for a person, who chooses as it resolves, and for anything else)
pub fn aim(g: &Game, p: PlayerId, cd: CardId, idx: u16, src: Option<PermId>) -> Option<PermId> {
    if crate::human::is_human(g, p) {
        return None;
    }
    let effects = ability_effects(g, cd, idx)?;
    let sel = single_target(&effects)?;
    let ctx = DslCtx::base();
    ctx.destroying.set(effects.iter().any(|e| e.kind == "destroy" && effect_target(e) == Some(sel)));
    choose_target(g, p, sel, true, &ctx, src, None)
}

/// could the single target of the ability on the stack `it` (`ctx.dsl_ab`) be changed to permanent `new`: a legal
/// target for it (its filter, from its controller's side; hexproof and protection stop an opponent's ability)
pub fn retarget_ok(g: &Game, it: &crate::state::StackItem, new: PermId) -> bool {
    let Some((cd, idx)) = it.ctx.dsl_ab else { return false };
    let Some(effects) = ability_effects(g, cd, idx) else { return false };
    let Some(sel) = single_target(&effects) else { return false };
    let (p, src) = (it.controller, it.ctx.source);
    let x = g.perm(new);
    if it.ctx.target == Some(new) || !x.on_bf || x.phased || !matches(g, p, new, sel.filter.as_ref(), src) {
        return false;
    }
    let cols = src_colors(g, src, None);
    x.owner == p
        || !(untargetable(g, new)
            || protected_from(g, new, cols)
            || crate::impls::tymna_cards::hexproof_from(g, new, cols))
}

/// does the single target of the compiled ability (`ctx.dsl_ab`) or compiled spell `c` accept permanent `m` by its
/// filter? (hexproof and protection are not asked: `m` is a target already)
pub fn filter_takes(g: &Game, p: PlayerId, c: Option<CardId>, ctx: &crate::state::Ctx, m: PermId) -> bool {
    let effects = match (ctx.dsl_ab, c) {
        (Some((cd, idx)), _) => ability_effects(g, cd, idx),
        (None, Some(c)) => abilities(g, c).iter().find_map(|a| match a {
            Ability::Spell { effects } => Some(effects.clone()),
            _ => None,
        }),
        (None, None) => None,
    };
    effects.as_deref().and_then(single_target).is_some_and(|s| matches(g, p, m, s.filter.as_ref(), ctx.source))
}

/// what the AI thinks compiled ability `idx` of card `cd` is worth to p (`value_of` its effects): the Camera's test
pub fn ability_worth(g: &Game, p: PlayerId, cd: CardId, idx: u16) -> f64 {
    ability_effects(g, cd, idx).map_or(0.0, |e| value_of(g, p, &e, None))
}
