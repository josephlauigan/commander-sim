//! What the person chooses as they cast a spell that resolves by its own code (a `resolve` hook) and has no `Rem` tag.
//!
//! The AI's plan for such a card fills a `Ctx` (`target`, `face`, `x`, `mode` ...) and casts with it; the card's
//! resolve hook reads it. For a person the cast flow (`human::cast_inner`) used to hand the hook an empty `Ctx`, so
//! the card did nothing or the code picked for the person. A card lists here, in the order the person is asked, what
//! it needs: a target, a mode, cards from the graveyard, an additional cost, X. The cast flow runs `choose_pre`
//! and then `choose_mana` before paying, and `pay_costs` once the mana is paid.
//! The result lands in the same `Ctx` fields the AI's plan fills, so the hook reads both alike.
//!
//! Never reached for an AI seat.

use super::{Target, choices, legal, mana};
use crate::cards::{Colors, Types};
use crate::engine::values::{protected_from, untargetable};
use crate::engine::zones;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::intern;

/// What a `Target` ask may aim at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tk {
    /// any creature
    Creature,
    /// any creature or planeswalker
    CreatureOrPw,
    /// a creature you control
    OwnCreature,
    /// a player (you too)
    Player,
    /// a creature you don't control
    OppCreature,
}

/// One thing the person is asked as the spell is cast.
#[derive(Debug, Clone, Copy)]
pub enum Ask {
    /// a target: `ctx.target` for a permanent, `ctx.face` for a player
    Target(Tk),
    /// card(s) in your graveyard -> `ctx.cards` (creature cards, or planeswalkers too; at most `max_cmc` if set).
    /// `n` are chosen; fewer than `min` available means the spell can't be cast.
    Gy { n: usize, min: usize, max_cmc: Option<u32>, pw: bool },
    /// one target creature card in your own graveyard -> `ctx.cards[0]`, asked as a target (kind "target"); none means the
    /// spell can't be cast (Raise Dead)
    GyTarget,
    /// a mode, chosen at cast time: (label, `ctx.mode`)
    Mode(&'static [(&'static str, &'static str)]),
    /// additional cost: sacrifice a creature (not the target); `ctx.x` = 1 if it was modified
    SacModified,
    /// additional cost: sacrifice a creature (not the target)
    Sac,
    /// additional cost: discard a card; `ctx.x` = 1 if it wasn't a land
    DiscardNonland,
    /// X, from what is left in the pool
    X,
    /// Scout the City: mill-and-gain, or destroy a creature with flying
    Scout,
    /// Comet Storm: kicks, X, and one distinct target for each
    Comet,
    /// a kicker of this generic and these pips, from what is left in the pool; `ctx.kicks` = 1 if paid (Orim's Chant,
    /// Sowing Mycospawn)
    Kick(u32, &'static str),
    /// additional cost: sacrifice a land (Crop Rotation)
    SacLand,
    /// a storm spell (Brain Freeze, Grapeshot): the target of the spell and of each copy, asked as it is cast
    Storm,
    /// a creature you control that does the work of a sweeper (Chandra's Ignition, Nibelheim Aflame) -> `ctx.host`
    /// (not `ctx.target`: a spell with a target is resolved as targeted removal, not as the wipe)
    Host,
    /// Decimate: a target artifact, creature, enchantment and land (in that order) -> `ctx.perms`
    Decimate,
    /// Akroma's Will: choose one (both, with a commander); `ctx.mode` = flying / protect / both
    Will,
    /// Winds of Abandon: its overload {4}{W}{W} (every creature you don't control) or a target creature you don't
    /// control; `ctx.mode` = overload when overloaded
    Overload,
    /// Savage Beating: entwine {1}{R} (double strike too); `ctx.mode` = entwine
    Entwine,
    /// Galadriel's Dismissal: a target creature, or kicked {2}{W}: a target player; `ctx.mode` = kicked when kicked
    Dismissal,
}

const SPLATTER: &[(&str, &str)] =
    &[("draw four cards", "draw"), ("4 damage to each creature and each planeswalker", "wipe")];
const BLOOD: &[(&str, &str)] = &[("destroy all creatures", "creatures"), ("destroy all planeswalkers", "walkers")];

/// The asks for a card, if the person's cast flow needs any.
pub fn spec(name: &str) -> Option<&'static [Ask]> {
    Some(match name {
        "Lethal Throwdown" => &[Ask::Target(Tk::CreatureOrPw), Ask::SacModified],
        "Presumed Dead" | "Dark Endurance" => &[Ask::Target(Tk::Creature)],
        "Stargaze" => &[Ask::X],
        "Grab the Prize" => &[Ask::DiscardNonland],
        "Splatter Technique" => &[Ask::Mode(SPLATTER)],
        "Blood on the Snow" => &[Ask::Mode(BLOOD)],
        "Comet Storm" => &[Ask::Comet],
        "Sign in Blood" => &[Ask::Target(Tk::Player)],
        "Cost of Brilliance" | "Painful Lesson" | "Peer into the Abyss" | "Decorum Dissertation" => {
            &[Ask::Target(Tk::Player)]
        }
        "Damnable Pact" => &[Ask::Target(Tk::Player), Ask::X],
        "Rewrite Regrets" => &[Ask::Gy { n: 1, min: 0, max_cmc: Some(6), pw: true }],
        "Raise Dead" => &[Ask::GyTarget],
        "Helping Hand" => &[Ask::Gy { n: 1, min: 0, max_cmc: Some(3), pw: false }],
        "Victimize" => &[Ask::Gy { n: 2, min: 2, max_cmc: None, pw: false }, Ask::Sac],
        "Daydream" => &[Ask::Target(Tk::OwnCreature)],
        "Scout the City" => &[Ask::Scout],
        "Orim's Chant" => &[Ask::Target(Tk::Player), Ask::Kick(0, "W")],
        "Sowing Mycospawn" => &[Ask::Kick(1, "C")],
        "Crop Rotation" => &[Ask::SacLand],
        "Grow from the Ashes" => &[Ask::Kick(2, "")],
        "Dizzy Spell" => &[Ask::Target(Tk::Creature)],
        "Brain Freeze" | "Grapeshot" => &[Ask::Storm],
        "Glimpse the Unthinkable" | "Hymn to Tourach" => &[Ask::Target(Tk::Player)],
        "Chandra's Ignition" | "Nibelheim Aflame" => &[Ask::Host],
        "Slip Out the Back" => &[Ask::Target(Tk::Creature)],
        "Decimate" => &[Ask::Decimate],
        "Akroma's Will" => &[Ask::Will],
        "Winds of Abandon" => &[Ask::Overload],
        "Savage Beating" => &[Ask::Entwine],
        "Galadriel's Dismissal" => &[Ask::Dismissal],
        _ => return None,
    })
}

/// The cost choices made before paying, carried to `pay_costs`.
#[derive(Debug, Default)]
pub struct Costs {
    pub sac: Option<PermId>,
    pub sac_land: Option<PermId>,
    pub discard: Option<CardId>,
}

/// The outcome of the questions before payment.
pub enum Pre {
    /// the person cancelled
    Cancel,
    /// the spell can't be cast (and why)
    Problem(String),
    Ok(Costs),
}

fn perm_cands(g: &Game, p: PlayerId, c: CardId, kind: Tk) -> Vec<PermId> {
    let pips = g.db.get(c).colors;
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in &q.perms {
            let x = g.perm(m);
            let pw = x.cd.is_some_and(|cd| g.db.get(cd).types.has(Types::PLANESWALKER));
            let cr = g.is_creature(m);
            let ok = match kind {
                Tk::Creature => cr,
                Tk::CreatureOrPw => cr || pw,
                Tk::OwnCreature => cr && x.owner == p,
                Tk::OppCreature => cr && x.owner != p,
                Tk::Player => false,
            };
            if !ok || x.phased || (x.owner != p && (untargetable(g, m) || protected_from(g, m, pips))) {
                continue;
            }
            out.push(m);
        }
    }
    out
}

/// Decimate's legal targets: artifacts, creatures, enchantments and lands (anyone's)
fn decimate_cands(g: &Game, p: PlayerId, c: CardId) -> [Vec<PermId>; 4] {
    let pips = g.db.get(c).colors;
    let mut out: [Vec<PermId>; 4] = Default::default();
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in q.perms.iter().chain(q.lands.iter()) {
            let x = g.perm(m);
            if x.phased || (x.owner != p && (untargetable(g, m) || protected_from(g, m, pips))) {
                continue;
            }
            let has = |t: Types| crate::engine::values::ptypes(g, m).has(t);
            if has(Types::ARTIFACT) {
                out[0].push(m);
            }
            if g.is_creature(m) {
                out[1].push(m);
            }
            if has(Types::ENCHANTMENT) {
                out[2].push(m);
            }
            if q.lands.contains(&m) {
                out[3].push(m);
            }
        }
    }
    out
}

fn gy_cands(g: &Game, p: PlayerId, max_cmc: Option<u32>, pw: bool) -> Vec<CardId> {
    g.player(p)
        .gy
        .iter()
        .copied()
        .filter(|&x| {
            let d = g.db.get(x);
            (d.creature || (pw && d.types.has(Types::PLANESWALKER))) && max_cmc.is_none_or(|m| d.cmc <= m)
        })
        .collect()
}

fn my_creatures(g: &Game, p: PlayerId, not: Option<PermId>) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased && Some(m) != not).collect()
}

fn players(g: &Game) -> Vec<PlayerId> {
    g.players.iter().filter(|q| legal::player_targetable(g, q.id) && q.alive).map(|q| q.id).collect()
}

/// A creature with a counter, or Equipment/an Aura of yours attached (Lethal Throwdown's "modified").
fn modified(g: &Game, p: PlayerId, m: PermId) -> bool {
    crate::impls::sheoldred::modified(g, p, m)
}

/// Why card c (with a spec) can't be cast right now, if so; checked before the person is asked anything.
pub fn problem(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let d = g.db.get(c);
    let Some(asks) = spec(&d.name) else { return generic_problem(g, p, c) };
    for a in asks {
        match *a {
            Ask::Target(Tk::Player) if players(g).is_empty() => {
                return Some(format!("{} has no legal target.", d.name));
            }
            Ask::Target(k) if k != Tk::Player && perm_cands(g, p, c, k).is_empty() => {
                return Some(format!("{} has no legal target right now.", d.name));
            }
            Ask::Gy { min, max_cmc, pw, .. } if gy_cands(g, p, max_cmc, pw).len() < min => {
                return Some(format!("{} needs {min} creature cards in your graveyard.", d.name));
            }
            Ask::GyTarget if gy_cands(g, p, None, false).is_empty() => {
                return Some(format!("{} has no legal target right now.", d.name));
            }
            Ask::Sac | Ask::SacModified if my_creatures(g, p, None).is_empty() => {
                return Some(format!("{} needs a creature to sacrifice as you cast it, and you control none.", d.name));
            }
            Ask::SacLand if g.player(p).lands.is_empty() => {
                return Some(format!("{} needs a land to sacrifice as you cast it, and you control none.", d.name));
            }
            Ask::Host if perm_cands(g, p, c, Tk::OwnCreature).is_empty() => {
                return Some(format!("{} needs a creature you control.", d.name));
            }
            Ask::Decimate if decimate_cands(g, p, c).iter().any(|v| v.is_empty()) => {
                return Some(format!(
                    "{} needs a legal target for each of: an artifact, a creature, an enchantment and a land.",
                    d.name
                ));
            }
            Ask::DiscardNonland if !g.player(p).hand.iter().any(|&x| x != c) => {
                return Some(format!("{} needs a card to discard as you cast it.", d.name));
            }
            _ => {}
        }
    }
    None
}

fn labels_of(g: &Game, p: PlayerId, t: &[Target]) -> Vec<String> {
    t.iter().map(|&x| legal::describe_target(g, p, x)).collect()
}

/// T3 (2026-12-11): "target player" / "target opponent" in a compiled spell's own (top-level, not inside a mode) effects:
/// the person names the player as the spell is cast (CR 601.2c). A card with a `spec` row or a modal spell is not here.
pub fn target_player_effect(g: &Game, c: CardId) -> Option<&'static str> {
    use crate::dsl::model::Ability;
    g.db.get(c).abilities.iter().find_map(|a| match a {
        Ability::Spell { effects } => effects.iter().find_map(|e| match e.who.as_deref() {
            Some("target_player") if e.kind != "modal" => Some("target_player"),
            Some("target_opponent") if e.kind != "modal" => Some("target_opponent"),
            _ => None,
        }),
        _ => None,
    })
}

/// the players a person may name for `who` (seat order): alive, not protected from everything (Ring, life lock) and not
/// hexproof from the spell's colours; you too for "target player", never for "target opponent"
fn target_player_cands(g: &Game, p: PlayerId, c: CardId, who: &str) -> Vec<PlayerId> {
    let cols = g.db.get(c).colors;
    g.players
        .iter()
        .filter(|q| q.alive)
        .map(|q| q.id)
        .filter(|&q| {
            (q == p && who == "target_player")
                || (q != p
                    && legal::player_targetable(g, q)
                    && !crate::engine::values::player_hexproof_from(g, q, cols))
        })
        .collect()
}

/// `problem` for a card with no `spec` row: a compiled target-player spell with nobody to name
fn generic_problem(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let who = target_player_effect(g, c)?;
    target_player_cands(g, p, c, who).is_empty().then(|| format!("{} has no legal target right now.", g.db.get(c).name))
}

/// `choose_pre` for a card with no `spec` row: a compiled target-player spell asks for the player (kind "target", with
/// cancel) unless one is already named (`ctx.face`)
fn generic_pre(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res<Pre> {
    let Some(who) = target_player_effect(g, c) else { return Ok(Pre::Ok(Costs::default())) };
    if ctx.face.is_some() {
        return Ok(Pre::Ok(Costs::default()));
    }
    let name = g.db.get(c).name.to_string();
    let ps = target_player_cands(g, p, c, who);
    if ps.is_empty() {
        return Ok(Pre::Problem(format!("{name} has no legal target right now.")));
    }
    let t: Vec<Target> = ps.iter().map(|&q| Target::Player(q)).collect();
    let what = if who == "target_opponent" { "opponent" } else { "player" };
    let pr = format!("{name}: choose a target ({what})");
    let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)? else {
        return Ok(Pre::Cancel);
    };
    ctx.face = Some(ps[k]);
    Ok(Pre::Ok(Costs::default()))
}

/// Ask what must be chosen before paying. Fills `ctx`; returns the costs to pay once the mana is paid.
pub fn choose_pre(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res<Pre> {
    let d = g.db.get(c);
    let name = d.name.to_string();
    let Some(asks) = spec(&name) else { return generic_pre(g, p, c, ctx) };
    if let Some(why) = problem(g, p, c) {
        return Ok(Pre::Problem(why));
    }
    let mut costs = Costs::default();
    for a in asks {
        match *a {
            Ask::Target(Tk::Player) => {
                let ps = players(g);
                let t: Vec<Target> = ps.iter().map(|&q| Target::Player(q)).collect();
                let pr = format!("{name}: choose a target (player)");
                let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                ctx.face = Some(ps[k]);
            }
            Ask::Target(kind) => {
                let ms = perm_cands(g, p, c, kind);
                let t: Vec<Target> = ms.iter().map(|&m| Target::Perm(m)).collect();
                let what = match kind {
                    Tk::CreatureOrPw => "creature or planeswalker",
                    Tk::OwnCreature => "creature you control",
                    _ => "creature",
                };
                let pr = format!("{name}: choose a target ({what})");
                let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                ctx.target = Some(ms[k]);
            }
            Ask::Gy { n, max_cmc, pw, .. } => {
                let mut left = gy_cands(g, p, max_cmc, pw);
                let what = if pw { "creature or planeswalker card" } else { "creature card" };
                for i in 0..n.min(left.len()) {
                    let labels: Vec<String> = left.iter().map(|&x| choices::card_label(g, x)).collect();
                    let pr = format!("{name}: choose a {what} in your graveyard ({} of {n})", i + 1);
                    let Some(k) = choices::choose(g, p, "choose", &pr, &labels, Some("cancel"), None)? else {
                        return Ok(Pre::Cancel);
                    };
                    ctx.cards.push(left.remove(k));
                }
            }
            Ask::GyTarget => {
                // a target of the spell: chosen as it is cast, before anyone can respond (CR 601.2c); the prompt keeps
                // Raise Dead's "return which card" wording
                let cs = gy_cands(g, p, None, false);
                let labels: Vec<String> = cs.iter().map(|&x| choices::card_label(g, x)).collect();
                let pr = format!("{name}: return which card from your graveyard to your hand? (target creature card)");
                let Some(k) = choices::choose(g, p, "target", &pr, &labels, Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                ctx.cards.push(cs[k]);
            }
            Ask::Mode(modes) => {
                let labels: Vec<String> = modes.iter().map(|m| m.0.to_string()).collect();
                let Some(k) =
                    choices::choose(g, p, "choose", &format!("{name}: choose a mode"), &labels, Some("cancel"), None)?
                else {
                    return Ok(Pre::Cancel);
                };
                ctx.mode = Some(intern(modes[k].1));
            }
            Ask::Scout => {
                let fliers: Vec<PermId> = perm_cands(g, p, c, Tk::Creature)
                    .into_iter()
                    .filter(|&m| crate::dsl::has_kw(g, m, "flying") && g.perm(m).owner != p)
                    .collect();
                let mut labels =
                    vec!["mill three cards, put a permanent card from them into your hand, gain 3 life".to_string()];
                if !fliers.is_empty() {
                    labels.push("destroy target creature with flying".into());
                }
                let Some(k) =
                    choices::choose(g, p, "choose", &format!("{name}: choose a mode"), &labels, Some("cancel"), None)?
                else {
                    return Ok(Pre::Cancel);
                };
                if k == 1 {
                    let t: Vec<Target> = fliers.iter().map(|&m| Target::Perm(m)).collect();
                    let pr = format!("{name}: choose a target (creature with flying)");
                    let Some(j) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    ctx.target = Some(fliers[j]);
                    ctx.mode = Some(intern("flier"));
                } else {
                    ctx.mode = Some(intern("mill"));
                }
            }
            Ask::Sac | Ask::SacModified => {
                let cre = my_creatures(g, p, ctx.target);
                if cre.is_empty() {
                    return Ok(Pre::Problem(format!("{name} needs another creature to sacrifice as you cast it.")));
                }
                let t: Vec<Target> = cre.iter().map(|&m| Target::Perm(m)).collect();
                let pr = format!("{name}: sacrifice which creature?");
                let Some(k) = choices::choose(g, p, "choose", &pr, &labels_of(g, p, &t), Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                costs.sac = Some(cre[k]);
                if matches!(a, Ask::SacModified) {
                    ctx.x = modified(g, p, cre[k]) as i32;
                }
            }
            Ask::DiscardNonland => {
                let hand: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&x| x != c).collect();
                let labels: Vec<String> = hand.iter().map(|&x| choices::card_label(g, x)).collect();
                let pr = format!("{name}: discard which card?");
                let Some(k) = choices::choose(g, p, "choose", &pr, &labels, Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                costs.discard = Some(hand[k]);
                ctx.x = !g.db.get(hand[k]).land as i32;
            }
            Ask::Storm => {
                if !super::thanos::storm_asks(g, p, c, ctx)? {
                    return Ok(Pre::Cancel);
                }
            }
            Ask::Host => {
                let ms = perm_cands(g, p, c, Tk::OwnCreature);
                let t: Vec<Target> = ms.iter().map(|&m| Target::Perm(m)).collect();
                let pr = format!("{name}: choose a target (creature you control)");
                let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                ctx.host = Some(ms[k]);
            }
            Ask::Decimate => {
                let kinds = ["artifact", "creature", "enchantment", "land"];
                for (cands, kind) in decimate_cands(g, p, c).into_iter().zip(kinds) {
                    let t: Vec<Target> = cands.iter().map(|&m| Target::Perm(m)).collect();
                    let pr = format!("Decimate: choose a target ({kind})");
                    let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    ctx.perms.push(cands[k]);
                }
            }
            Ask::Will => {
                // "If you control a commander as you cast this spell, you may choose both instead"
                let both = g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && !g.perm(m).phased && g.perm(m).is_cmd);
                let mut labels = vec![
                    "creatures you control gain flying, vigilance and double strike until end of turn".to_string(),
                    "creatures you control gain lifelink, indestructible and protection from each color until end of turn"
                        .to_string(),
                ];
                if both {
                    labels.push("both".into());
                }
                let Some(k) =
                    choices::choose(g, p, "choose", &format!("{name}: choose a mode"), &labels, Some("cancel"), None)?
                else {
                    return Ok(Pre::Cancel);
                };
                ctx.mode = Some(intern(["flying", "protect", "both"][k]));
            }
            Ask::Overload => {
                // overload {4}{W}{W} (instead of {1}{W}): offered when the pool can pay it; it has no target
                let whole = crate::engine::mana::named_cost(g, p, c, 4, "WW");
                let can = mana::card_cost_problem(g, p, c, &whole).is_none();
                let mut over = false;
                if can {
                    let labels = vec![
                        "cast it for {1}{W}: exile target creature you don't control".to_string(),
                        "overload {4}{W}{W}: exile each creature you don't control".to_string(),
                    ];
                    let Some(k) =
                        choices::choose(g, p, "choose", &format!("{name}: how?"), &labels, Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    over = k == 1;
                }
                if over {
                    ctx.mode = Some(intern("overload"));
                } else {
                    let ms = perm_cands(g, p, c, Tk::OppCreature);
                    if ms.is_empty() {
                        return Ok(Pre::Problem(format!("{name} has no legal target right now.")));
                    }
                    let t: Vec<Target> = ms.iter().map(|&m| Target::Perm(m)).collect();
                    let pr = format!("{name}: choose a target (creature you don't control)");
                    let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    ctx.target = Some(ms[k]);
                }
            }
            Ask::Entwine => {
                // offered when the pool can pay both costs together
                let whole = crate::engine::mana::cost_of(g, p, c).plus(1, "R");
                if mana::card_cost_problem(g, p, c, &whole).is_none()
                    && choices::yes_no(g, p, &format!("{name}: entwine it for {{1}}{{R}} (double strike as well)?"))?
                {
                    ctx.mode = Some(intern("entwine"));
                }
            }
            Ask::Dismissal => {
                // kicker {2}{W}: each creature target player controls phases out instead of one target creature
                let kicked_cost = crate::engine::mana::cost_of(g, p, c).plus(2, "W");
                let can = mana::card_cost_problem(g, p, c, &kicked_cost).is_none();
                let mut kicked = false;
                if can {
                    let labels = vec![
                        "cast it for {W}: target creature phases out".to_string(),
                        "kicker {2}{W}: each creature target player controls phases out".to_string(),
                    ];
                    let Some(k) =
                        choices::choose(g, p, "choose", &format!("{name}: kicker?"), &labels, Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    kicked = k == 1;
                }
                if kicked {
                    let ps = players(g);
                    let t: Vec<Target> = ps.iter().map(|&q| Target::Player(q)).collect();
                    let pr = format!("{name}: choose a target (player)");
                    let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    ctx.face = Some(ps[k]);
                    ctx.mode = Some(intern("kicked"));
                } else {
                    let ms = perm_cands(g, p, c, Tk::Creature);
                    if ms.is_empty() {
                        return Ok(Pre::Problem(format!("{name} has no legal target right now.")));
                    }
                    let t: Vec<Target> = ms.iter().map(|&m| Target::Perm(m)).collect();
                    let pr = format!("{name}: choose a target (creature)");
                    let Some(k) = choices::choose(g, p, "target", &pr, &labels_of(g, p, &t), Some("cancel"), None)?
                    else {
                        return Ok(Pre::Cancel);
                    };
                    ctx.target = Some(ms[k]);
                }
            }
            Ask::SacLand => {
                let ls = g.player(p).lands.clone();
                let t: Vec<Target> = ls.iter().map(|&m| Target::Perm(m)).collect();
                let pr = format!("{name}: sacrifice which land?");
                let Some(k) = choices::choose(g, p, "choose", &pr, &labels_of(g, p, &t), Some("cancel"), None)? else {
                    return Ok(Pre::Cancel);
                };
                costs.sac_land = Some(ls[k]);
            }
            Ask::X | Ask::Comet | Ask::Kick(..) => {} // chosen next, before the mana is paid (choose_mana)
        }
    }
    Ok(Pre::Ok(costs))
}

/// Pay the additional costs chosen in `choose_pre`, once the mana is paid.
pub fn pay_costs(g: &mut Game, p: PlayerId, c: CardId, costs: &Costs) -> Res {
    let name = g.db.get(c).name.to_string();
    if let Some(f) = costs.sac {
        crate::glog!(g, "  {} sacrifices {} for {name}", g.player(p).name, g.perm(f).name);
        zones::die(g, f, "sac")?;
    }
    if let Some(l) = costs.sac_land {
        crate::impls::fixes::sacrifice_land_cost(g, p, l, &name)?;
    }
    if let Some(x) = costs.discard {
        zones::discard_cards(g, p, &[x])?;
    }
    Ok(())
}

/// The choices that add mana to the cost (X, kicks) and the targets that depend on them, made before anything is paid:
/// the (generic, coloured symbols) chosen, part of the one total (601.2b, 601.2f). `pays` says whether the pool pays the
/// cost with that much more.
pub fn choose_mana(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    ctx: &mut Ctx,
    no_x: bool,
    pays: &dyn Fn(&Game, u32, &str) -> bool,
) -> Res<Option<(u32, String)>> {
    let name = g.db.get(c).name.to_string();
    let (mut more, mut more_pips) = (0u32, String::new());
    let Some(asks) = spec(&name) else { return Ok(Some((more, more_pips))) };
    for a in asks {
        match *a {
            Ask::X if no_x => ctx.x = 0,
            Ask::X => {
                let mut top = 0;
                while pays(g, more + top + 1, &more_pips) {
                    top += 1;
                }
                let x = if top > 0 {
                    let labels: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
                    let pr = format!("{name}: choose X (paid from your pool)");
                    // (backing out here undoes the cast: it does not mean X = 0)
                    match choices::choose(g, p, "choose", &pr, &labels, Some("cancel"), None)? {
                        Some(x) => x as u32,
                        None => return Ok(None),
                    }
                } else {
                    0
                };
                more += x;
                ctx.x = x as i32;
            }
            Ask::Kick(generic, pips) => {
                let ok = pays(g, more + generic, &format!("{more_pips}{pips}"));
                let mut cost = if generic > 0 { format!("{{{generic}}}") } else { String::new() };
                cost.extend(pips.chars().map(|x| format!("{{{x}}}")));
                let pr = format!("{name}: pay the kicker {cost}?");
                let labels = vec![format!("kick it ({cost})"), "no kicker".to_string()];
                if ok && choices::choose(g, p, "choose", &pr, &labels, None, None)? == Some(0) {
                    more += generic;
                    more_pips.push_str(pips);
                    ctx.kicks = 1;
                }
            }
            Ask::Comet => {
                // {X}{R}{R}, multikicker {1}: X damage to each of 1 + kicks distinct targets
                let tg = choices::damage_targets(g, p, Colors::from_letters("R"));
                let mut max_k = 0;
                while max_k + 1 < tg.len() && pays(g, more + max_k as u32 + 1, &more_pips) {
                    max_k += 1;
                }
                let labels: Vec<String> = (0..=max_k)
                    .map(|k| match k {
                        0 => "no kicker: 1 target".to_string(),
                        1 => "kick once ({1}): 2 targets".to_string(),
                        _ => format!("kick {k} times ({{{k}}}): {} targets", k + 1),
                    })
                    .collect();
                let pr = format!("{name}: multikicker {{1}}: how many times?");
                let k = choices::choose(g, p, "choose", &pr, &labels, None, None)?.unwrap_or(0);
                let x = if no_x {
                    0
                } else {
                    let mut top = 0;
                    while pays(g, more + k as u32 + top + 1, &more_pips) {
                        top += 1;
                    }
                    let xl: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
                    let pr = format!("{name}: choose X (damage to each target)");
                    match choices::choose(g, p, "choose", &pr, &xl, Some("cancel"), None)? {
                        Some(x) => x as u32,
                        None => return Ok(None),
                    }
                };
                more += x + k as u32;
                ctx.x = x as i32;
                ctx.kicks = k as u32;
                let mut left = tg;
                for i in 0..=k {
                    if left.is_empty() {
                        break;
                    }
                    let pr = format!("{name}: choose target {} of {} (it takes {x})", i + 1, k + 1);
                    let j = choices::choose_one(g, p, "target", &pr, &labels_of(g, p, &left))?;
                    match left.remove(j) {
                        Target::Perm(m) => ctx.perms.push(m),
                        Target::Player(q) => ctx.faces.push(q),
                    }
                }
            }
            Ask::Dismissal if ctx.mode.is_some_and(|m| m == "kicked") => ctx.kicks = 1, // paid with the spell
            _ => {}
        }
    }
    Ok(Some((more, more_pips)))
}

/// The person names a player (any alive, targetable one; you too).
pub fn ask_player(g: &Game, p: PlayerId, name: &str) -> Res<PlayerId> {
    let ps = players(g);
    let t: Vec<Target> = ps.iter().map(|&q| Target::Player(q)).collect();
    let k = choices::choose_one(g, p, "target", &format!("{name}: choose a target (player)"), &labels_of(g, p, &t))?;
    Ok(ps[k])
}
