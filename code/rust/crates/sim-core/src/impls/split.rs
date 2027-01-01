//! Split cards (CR 709): a player casts either half, or both where the card prints fuse, and the spell has the cost,
//! targets, mana value and colours of what was cast. The engine's `CardDef` holds the first half's cost; this is the
//! rest. Which half a spell is goes with it in `Ctx::mode` (the half's name, or `FUSE`); None is the first half.
//!
//! Modeled here: Wear // Tear (both halves and fused, `t3_aurelia` resolves it). A person's Spite // Malice is
//! `human::modes`, the AI's Malice `alela`; Expansion // Explosion and Polluted Cistern // Dim Oubliette have no effect
//! modeled for either half.

use crate::cards::Types;
use crate::engine::cost::Cost;
use crate::engine::mana::cost_of_alt;
use crate::engine::values::indestructible;
use crate::engine::values::ptypes;
use crate::flow::Res;
use crate::human::choices;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::intern;

pub const WEAR_TEAR: &str = "Wear // Tear";
pub const WEAR: &str = "wear";
pub const TEAR: &str = "tear";
pub const FUSE: &str = "fuse";

/// one way to cast a split card from the hand: its name in `Ctx::mode`, its mana cost and its mana value
pub struct Way {
    pub mode: &'static str,
    pub label: &'static str,
    generic: u32,
    pips: &'static str,
    pub mv: u32,
}

const WEAR_TEAR_WAYS: [Way; 3] = [
    Way { mode: WEAR, label: "Wear (destroy target artifact)", generic: 1, pips: "R", mv: 2 },
    Way { mode: TEAR, label: "Tear (destroy target enchantment)", generic: 0, pips: "W", mv: 1 },
    Way { mode: FUSE, label: "Wear // Tear fused (both)", generic: 1, pips: "RW", mv: 3 },
];

/// the ways to cast c; empty for a card that is not split here
pub fn ways(g: &Game, c: CardId) -> &'static [Way] {
    match &*g.db.get(c).name {
        WEAR_TEAR => &WEAR_TEAR_WAYS,
        _ => &[],
    }
}

/// what casting it this way costs p now, cost increases and reductions included
pub fn cost(g: &Game, p: PlayerId, c: CardId, w: &Way) -> Cost {
    // priced as the spell it will be (CR 601.2f, 709.3): a half has its own colour, so that a reducer or tax for the
    // other colour does not apply; fused, it is the card. (A card playable with any colour or type is priced as the card,
    // which the permission names)
    let pl = g.player(p);
    let lent = pl.agent_ids.contains(&c) || pl.any_type_ids.contains(&c);
    let spell = match w.mode {
        WEAR if !lent => crate::impls::faces::face(g, "Wear"),
        TEAR if !lent => crate::impls::faces::face(g, "Tear"),
        _ => c,
    };
    cost_of_alt(g, p, spell, w.generic, w.pips)
}

/// may p's spell c of this half target m: the type, and hexproof, shroud and protection from that half's colour
pub fn legal(g: &Game, p: PlayerId, mode: &str, m: PermId) -> bool {
    let x = g.perm(m);
    if x.phased || !x.on_bf {
        return false;
    }
    let (colour, types) = match mode {
        WEAR => ("R", Types::ARTIFACT),
        TEAR => ("W", Types::ENCHANTMENT),
        _ => return false,
    };
    let right = ptypes(g, m).has(types);
    let col = crate::cards::Colors::from_letters(colour);
    right && crate::engine::values::may_target(g, p, col, m)
}

/// every permanent this half may target (p's own included)
fn targets(g: &Game, p: PlayerId, mode: &str) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().chain(&q.lands).copied())
        .filter(|&m| legal(g, p, mode, m))
        .collect()
}

/// is there a target for every half this way casts (CR 709.4d: a fused spell chooses targets for both)
fn has_targets(g: &Game, p: PlayerId, mode: &str) -> bool {
    match mode {
        FUSE => !targets(g, p, WEAR).is_empty() && !targets(g, p, TEAR).is_empty(),
        _ => !targets(g, p, mode).is_empty(),
    }
}

/// Wear // Tear cast from the hand without paying its mana cost, no half named (card code's free cast): both halves may
/// be cast, and nothing is paid to fuse them (CR 702.102d). `ctx.target` is the half already chosen
pub(crate) fn free_fuse(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    let free = g.mana_spent == 0 || crate::engine::mana::x_free(g, p, c);
    let Some(t) = ctx.target.filter(|_| free && ctx.mode.is_none() && ctx.perms.is_empty()) else { return Ok(()) };
    let (first, other) = match legal(g, p, WEAR, t) {
        true => (WEAR, TEAR),
        false if legal(g, p, TEAR, t) => (TEAR, WEAR),
        false => return Ok(()),
    };
    let cands: Vec<PermId> = targets(g, p, other).into_iter().filter(|&m| m != t).collect();
    if cands.is_empty() {
        return Ok(());
    }
    let second = if crate::human::is_human(g, p) {
        let prompt = "Wear // Tear: fuse it (free)? Destroy which with the other half?";
        crate::human::cards::pick_perm(g, p, "target", prompt, &cands, Some("don't fuse"))?
    } else {
        cands
            .into_iter()
            .filter(|&m| g.perm(m).owner != p && !indestructible(g, m))
            .max_by(|&a, &b| crate::engine::values::pval(g, a).total_cmp(&crate::engine::values::pval(g, b)))
            .filter(|&m| crate::engine::values::pval(g, m) >= 2.0)
    };
    let Some(second) = second else { return Ok(()) };
    // fused, `target` is Wear's (the artifact) and the other is Tear's
    let (wear, tear) = if first == WEAR { (t, second) } else { (second, t) };
    ctx.target = Some(wear);
    ctx.perms = vec![tear];
    ctx.mode = Some(intern(FUSE));
    ctx.mv = Some(WEAR_TEAR_WAYS[2].mv);
    Ok(())
}

/// may p fuse c: only a card really in the hand (CR 702.102a), not one held there as an exiled card with a permission
fn fusable(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).hand.contains(&c) && crate::engine::values::exiled_copies(g, p, c) == 0
}

/// the ways p can cast c now: a target for each half, and `pays` says the cost is payable
pub fn open<'a>(g: &Game, p: PlayerId, c: CardId, pays: &dyn Fn(&Game, &Cost) -> bool) -> Vec<&'a Way> {
    ways(g, c)
        .iter()
        .filter(|w| w.mode != FUSE || fusable(g, p, c))
        .filter(|w| has_targets(g, p, w.mode))
        .filter(|w| pays(g, &cost(g, p, c, w)))
        .collect()
}

/// a person picks the way (when more than one is open) and its targets, into `ctx`. None: backed out, or nothing open
pub fn choose(g: &Game, p: PlayerId, c: CardId, ways: &[&Way], ctx: &mut Ctx) -> Res<Option<Cost>> {
    let name = g.db.get(c).name.to_string();
    let k = if ways.len() > 1 {
        let labels: Vec<String> = ways
            .iter()
            .map(|w| {
                let price = cost(g, p, c, w);
                format!("{}: {}", w.label, crate::human::mana::cost_text(price.generic(), price.pips()))
            })
            .collect();
        let prompt = format!("{name}: cast which half?");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
        k
    } else {
        0
    };
    let Some(w) = ways.get(k) else { return Ok(None) };
    let halves: &[&str] = match w.mode {
        FUSE => &[WEAR, TEAR],
        _ => std::slice::from_ref(&w.mode),
    };
    ctx.perms.clear();
    for (i, half) in halves.iter().enumerate() {
        let t = targets(g, p, half);
        let labels: Vec<String> =
            t.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
        let prompt = format!("{name}: choose a target ({half})");
        let Some(j) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
        if i == 0 {
            ctx.target = Some(t[j]);
        } else {
            ctx.perms.push(t[j]);
        }
    }
    ctx.mode = Some(intern(w.mode));
    ctx.mv = Some(w.mv);
    Ok(Some(cost(g, p, c, w)))
}

/// the AI's Wear // Tear at its chosen target: which way, with the second target when it fuses (the other half has a
/// target worth two points or more and the mana for both is there). None: it can't pay for a way that hits this target
pub fn ai_way(
    g: &Game,
    p: PlayerId,
    c: CardId,
    target: PermId,
    pays: &dyn Fn(&Game, &Cost) -> bool,
) -> Option<(&'static Way, Option<PermId>)> {
    let [wear, tear, fuse] = &WEAR_TEAR_WAYS;
    let affords = |w: &Way| pays(g, &cost(g, p, c, w));
    for (first, other) in [(wear, tear), (tear, wear)] {
        if !legal(g, p, first.mode, target) {
            continue;
        }
        let second = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.clone())
            .filter(|&m| m != target && legal(g, p, other.mode, m) && !indestructible(g, m))
            .max_by(|&a, &b| crate::engine::values::pval(g, a).total_cmp(&crate::engine::values::pval(g, b)))
            .filter(|&b| crate::engine::values::pval(g, b) >= 2.0);
        if let Some(b) = second
            && fusable(g, p, c)
            && affords(fuse)
        {
            return Some((fuse, Some(b)));
        }
        if affords(first) {
            return Some((first, None));
        }
    }
    None
}

/// Wear // Tear's way at this target, written into the AI's `ctx`: what it costs. None: not one it can pay for
pub fn ai_prepare(
    g: &Game,
    p: PlayerId,
    c: CardId,
    target: PermId,
    ctx: &mut Ctx,
    pays: &dyn Fn(&Game, &Cost) -> bool,
) -> Option<Cost> {
    let (w, second) = ai_way(g, p, c, target, pays)?;
    // fused, `target` is Wear's (the artifact) and the other is Tear's
    match second {
        Some(b) if !legal(g, p, WEAR, target) => {
            ctx.target = Some(b);
            ctx.perms = vec![target];
        }
        second => {
            ctx.target = Some(target);
            ctx.perms = second.into_iter().collect();
        }
    }
    ctx.mode = Some(intern(w.mode));
    ctx.mv = Some(w.mv);
    Some(cost(g, p, c, w))
}
