//! Practice mode: every mode and use of the cards tagged as counterspells, for a person. The AI plays these cards
//! through its own code; before this a person could only counter with them (the 2026-12-22 engine audit).
//!
//! - **Pyroblast** / **Red Elemental Blast**: counter a blue spell, or destroy a blue permanent (Pyroblast may be aimed
//!   at any spell or permanent, and then does nothing unless it is blue).
//! - **Sudden Setback**: a spell or a nonland permanent. **Fatehold Charm**: draw and empower Jace 2, return a spell or a
//!   creature, or creatures you control get +1/+2. **Cryptic Command**: choose two. **Amazing Acrobatics**: one or
//!   both. **Phantom Interference**: spree, the Spirit and/or the counter. **Icy Reception**: the counter or -5/-0.
//!   **Warping Wail**: exile, counter a sorcery, or a Scion. **Spite // Malice**: either half.
//! - **Mystic Snake**, **Hope-Ender Coatl**, **Spellstutter Sprite**, **Ertai Resurrected**: creature spells, cast with
//!   no spell to counter (Ertai always: its enters trigger asks for its mode, `t6_legends2`).
//! - **Muddle the Mixture** / **Perplex**: transmute. **Louisoix's Sacrifice**: abilities too, and sacrifice or pay.
//!
//! - **Kozilek's Command** / **Eldrazi Confluence**: X, the modes and each mode's target, chosen as it is cast.
//!
//! (Mystic Confluence is `human::confluence`.)

use super::{Target, choices, legal, mana};
use crate::engine::values::{colors_of, epow, etgh, may_target};
use crate::engine::{self, stack, zones};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::t6_redirects as commands;
use crate::impls::t6_redirects::{CONFLUENCE, KOZILEK};
use crate::state::{Ctx, Game, LockKind, StackKind};
use crate::sym::intern;

type Why = Option<String>;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Counter,
    CounterAbility,
    Creature,
    Destroy,
    Tuck,
    Draw,
    Bounce,
    Buff,
    ChooseTwo,
    Tap,
    CounterTap,
    Spirit,
    CounterSpirit,
    Shrink,
    Exile,
    Scion,
    Malice,
    Transmute,
    Command,
}

const CARDS: [&str; 21] = [
    KOZILEK,
    CONFLUENCE,
    "Pyroblast",
    "Red Elemental Blast",
    "Sudden Setback",
    "Fatehold Charm",
    "Cryptic Command",
    "Amazing Acrobatics",
    "Phantom Interference",
    "Icy Reception",
    "Warping Wail",
    "Spite // Malice",
    "Ertai Resurrected",
    "Mystic Snake",
    "Hope-Ender Coatl",
    "Spellstutter Sprite",
    "Muddle the Mixture",
    "Perplex",
    "Louisoix's Sacrifice",
    "Sink into Stupor // Soporific Springs",
    "Venser, Shaper Savant",
];

const SINK: &str = "Sink into Stupor // Soporific Springs";

fn cname(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

/// has card c a use this module asks the person about
pub fn handles(g: &Game, c: CardId) -> bool {
    CARDS.contains(&&*g.db.get(c).name)
}

fn perms(g: &Game) -> impl Iterator<Item = PermId> + '_ {
    g.players.iter().filter(|q| q.alive).flat_map(|q| q.perms.iter().chain(q.lands.iter()).copied())
}

/// may p's spell c target permanent m (hexproof, shroud, protection)
fn targetable(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    may_target(g, p, g.db.get(c).colors, m)
}

fn targets(g: &Game, p: PlayerId, c: CardId, keep: impl Fn(PermId) -> bool) -> Vec<PermId> {
    perms(g).filter(|&m| targetable(g, p, c, m) && keep(m)).collect()
}

fn creatures(g: &Game, p: PlayerId, c: CardId) -> Vec<PermId> {
    targets(g, p, c, |m| g.is_creature(m))
}

fn nonlands(g: &Game, p: PlayerId, c: CardId) -> Vec<PermId> {
    targets(g, p, c, |m| !g.players.iter().any(|q| q.lands.contains(&m)))
}

fn opposing_nonlands(g: &Game, p: PlayerId, c: CardId) -> Vec<PermId> {
    nonlands(g, p, c).into_iter().filter(|&m| g.perm(m).owner != p).collect()
}

fn small(g: &Game, m: PermId) -> bool {
    g.is_creature(m) && (epow(g, m) <= 1 || etgh(g, m) <= 1)
}

fn blue(g: &Game, m: PermId) -> bool {
    colors_of(g, m).has('U')
}

/// the abilities and triggers on the stack
fn abilities(g: &Game) -> Vec<(u32, String)> {
    g.stack
        .iter()
        .rev()
        .filter(|it| it.kind != StackKind::Spell && !it.countered)
        .map(|it| (it.id, format!("{}'s {}", g.player(it.controller).name, it.name)))
        .collect()
}

/// pick one permanent: None on cancel
fn pick(g: &Game, p: PlayerId, prompt: &str, ms: &[PermId]) -> Res<Option<PermId>> {
    let labels: Vec<String> = ms
        .iter()
        .map(|&m| {
            let owner = &g.player(g.perm(m).owner).name;
            format!("{} - {owner}'s", legal::describe_target(g, p, Target::Perm(m)))
        })
        .collect();
    Ok(choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)?.map(|i| ms[i]))
}

/// "tap one or two target creatures": None on cancel
fn pick_taps(g: &Game, p: PlayerId, c: CardId) -> Res<Option<Vec<PermId>>> {
    let mut left = creatures(g, p, c);
    let Some(first) = pick(g, p, "Tap which creature?", &left)? else { return Ok(None) };
    left.retain(|&m| m != first);
    let mut out = vec![first];
    if !left.is_empty() {
        let labels: Vec<String> = left.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        let prompt = "Tap a second creature?";
        if let Some(i) = choices::choose(g, p, "target", prompt, &labels, Some("done"), None)? {
            out.push(left[i]);
        }
    }
    Ok(Some(out))
}

/// what p may do with c right now: (the way, its label)
fn ways(g: &Game, p: PlayerId, c: CardId) -> Vec<(Way, String)> {
    let name = cname(g, c);
    let counter = super::human::counter_cands(g, p, c).iter().any(|it| it.kind == StackKind::Spell);
    let mut out: Vec<(Way, &str)> = vec![];
    let mut add = |ok: bool, way: Way, label: &'static str| {
        if ok {
            out.push((way, label));
        }
    };
    let any_creature = !creatures(g, p, c).is_empty();
    match name.as_str() {
        "Pyroblast" => {
            add(counter, Way::Counter, "counter target spell if it's blue");
            add(!targets(g, p, c, |_| true).is_empty(), Way::Destroy, "destroy target permanent if it's blue");
        }
        "Red Elemental Blast" => {
            add(counter, Way::Counter, "counter target blue spell");
            add(!targets(g, p, c, |m| blue(g, m)).is_empty(), Way::Destroy, "destroy target blue permanent");
        }
        "Sudden Setback" => {
            add(counter, Way::Counter, "put a spell on top or bottom of its owner's library");
            add(!nonlands(g, p, c).is_empty(), Way::Tuck, "put a nonland permanent on top or bottom of its library");
        }
        "Fatehold Charm" => {
            add(true, Way::Draw, "draw a card, empower Jace 2");
            add(counter, Way::Counter, "return a spell to its owner's hand");
            add(any_creature, Way::Bounce, "return a creature to its owner's hand");
            add(true, Way::Buff, "creatures you control get +1/+2 until end of turn");
        }
        "Cryptic Command" => add(true, Way::ChooseTwo, "choose two"),
        KOZILEK | CONFLUENCE => add(true, Way::Command, "choose its modes and targets"),
        "Amazing Acrobatics" => {
            add(counter, Way::Counter, "counter target spell");
            add(any_creature, Way::Tap, "tap one or two creatures");
            add(counter && any_creature, Way::CounterTap, "both: counter and tap");
        }
        "Phantom Interference" => {
            add(true, Way::Spirit, "+{3}: create a 2/2 flying Spirit");
            add(counter, Way::Counter, "+{1}: counter target spell unless its controller pays {2}");
            add(counter, Way::CounterSpirit, "both: +{4}");
        }
        "Icy Reception" => {
            add(counter, Way::Counter, "counter a creature or legendary spell unless its controller pays {3}");
            add(any_creature, Way::Shrink, "target creature gets -5/-0 until end of turn");
        }
        "Warping Wail" => {
            let has_small = creatures(g, p, c).into_iter().any(|m| small(g, m));
            add(has_small, Way::Exile, "exile a creature with power or toughness 1 or less");
            add(counter, Way::Counter, "counter target sorcery spell");
            add(true, Way::Scion, "create a 1/1 Eldrazi Scion");
        }
        "Spite // Malice" => {
            add(counter, Way::Counter, "Spite: counter target noncreature spell");
            let nonblack = creatures(g, p, c).into_iter().any(|m| !colors_of(g, m).has('B'));
            add(nonblack, Way::Malice, "Malice: destroy target nonblack creature");
        }
        "Ertai Resurrected" => add(true, Way::Creature, "cast Ertai (its enter mode is chosen as it enters)"),
        "Mystic Snake" | "Hope-Ender Coatl" | "Spellstutter Sprite" => {
            add(counter, Way::Counter, "cast it countering a spell");
            add(!counter, Way::Creature, "cast it as a creature");
        }
        "Muddle the Mixture" | "Perplex" => {
            add(counter, Way::Counter, "counter the spell");
            // (transmute is an ability of the card in the hand: not of one cast from exile, `Game::waived`)
            let in_hand = g.waived != Some((p, c));
            add(in_hand && legal::sorcery_timing(g, p).is_none(), Way::Transmute, "transmute");
        }
        SINK => {
            add(counter, Way::Counter, "return a spell an opponent controls to its owner's hand");
            add(!opposing_nonlands(g, p, c).is_empty(), Way::Bounce, "return a nonland permanent an opponent controls");
        }
        "Venser, Shaper Savant" => {
            add(counter, Way::Counter, "flash it in, returning a spell to its owner's hand");
            add(true, Way::Creature, "cast it as a creature (its enter ability returns a permanent)");
        }
        "Louisoix's Sacrifice" => {
            add(counter, Way::Counter, "counter a noncreature spell");
            add(!abilities(g).is_empty(), Way::CounterAbility, "counter an activated or triggered ability");
        }
        _ => {}
    }
    out.into_iter().map(|(w, l)| (w, l.to_string())).collect()
}

/// the permanents p's modal spell c may target (its targeted mode), for a target that is being changed. None: a card
/// whose targets this module doesn't choose
pub(super) fn targets_of(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<PermId>> {
    Some(match &*g.db.get(c).name {
        "Amazing Acrobatics" | "Icy Reception" | "Fatehold Charm" => creatures(g, p, c),
        "Warping Wail" => creatures(g, p, c).into_iter().filter(|&m| small(g, m)).collect(),
        "Spite // Malice" => creatures(g, p, c).into_iter().filter(|&m| !colors_of(g, m).has('B')).collect(),
        "Red Elemental Blast" => targets(g, p, c, |m| blue(g, m)),
        "Pyroblast" | "Cryptic Command" => targets(g, p, c, |_| true),
        "Sudden Setback" => nonlands(g, p, c),
        SINK => opposing_nonlands(g, p, c),
        _ => return None,
    })
}

/// is there something p can do with c right now that isn't aimed at a spell (Pyroblast destroying a permanent)
pub(super) fn has_other_way(g: &Game, p: PlayerId, c: CardId) -> bool {
    handles(g, c)
        && ways(g, p, c)
            .iter()
            .any(|w| !matches!(w.0, Way::Counter | Way::CounterTap | Way::CounterSpirit | Way::Transmute))
}

/// could p do something with c in response right now: a way that works at this speed, at its own price
pub(super) fn usable_in_response(g: &Game, p: PlayerId, c: CardId) -> bool {
    if may_cast(g, p, c).is_some() {
        return false;
    }
    ways(g, p, c).iter().any(|w| match w.0 {
        // a counter way is worth a stop against someone else's spell or ability
        Way::Counter | Way::CounterTap | Way::CounterSpirit => {
            let theirs = super::human::counter_cands(g, p, c).iter().any(|it| {
                it.kind == StackKind::Spell
                    && it.controller != p
                    && it.card.is_some_and(|s| legal::counter_barred(g, p, c, s, Some(it)).is_none())
            });
            theirs && way_paid(g, p, c, w.0)
        }
        Way::CounterAbility => {
            let theirs = g.stack.iter().any(|it| it.kind != StackKind::Spell && !it.countered && it.controller != p);
            theirs && way_paid(g, p, c, w.0)
        }
        Way::Transmute => false,
        _ => way_paid(g, p, c, w.0),
    })
}

/// the mana p would pay to use c this way, with the taxes (the Trinisphere minimum applies to each way's total, once)
fn way_cost(g: &Game, p: PlayerId, c: CardId, way: Way) -> (u32, String) {
    let alt = |gn: u32, pips: &str| engine::mana::cost_of_alt(g, p, c, gn, pips);
    let d = g.db.get(c);
    match (way, &*d.name) {
        // spree: {3} for the Spirit, {1} for the counter
        (Way::Spirit, _) => alt(d.generic + 3, &d.pips).parts(),
        (Way::CounterSpirit, "Phantom Interference") => alt(d.generic + 4, &d.pips).parts(),
        (Way::Counter, "Phantom Interference") => alt(d.generic + 1, &d.pips).parts(),
        // the other half of the card: {3}{B}
        (Way::Malice, _) => alt(3, "B").parts(),
        // the additional cost paid as {2}
        (Way::Counter | Way::CounterAbility, "Louisoix's Sacrifice") => alt(d.generic + 2, &d.pips).parts(),
        _ => engine::mana::cost_of(g, p, c).parts(),
    }
}

/// could p come up with the price of using c this way
fn way_paid(g: &Game, p: PlayerId, c: CardId, way: Way) -> bool {
    let (gn, pips) = way_cost(g, p, c, way);
    if mana::could_pay_card(g, p, c, gn, &pips) {
        return true;
    }
    // or a legendary creature instead of the {2}: the {U} must not come from the creature that goes
    matches!(way, Way::Counter | Way::CounterAbility) && &*g.db.get(c).name == "Louisoix's Sacrifice" && {
        let (gn, pips) = stack::sacrifice_cost(g, p, c);
        let (gn, pips) = mana::owed(g, p, c, gn, &pips);
        g.player(p).perms.iter().any(|&m| {
            g.is_creature(m)
                && !g.perm(m).phased
                && crate::impls::mine::is_legendary(g, m)
                && mana::could_pay_without(g, p, m, gn, &pips)
        })
    }
}

/// timing and locks: why p can't cast c now, or None
pub(super) fn may_cast(g: &Game, p: PlayerId, c: CardId) -> Why {
    let name = cname(g, c);
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if !legal::instant_speed(g, p, c)
        && let Some(why) = legal::sorcery_timing(g, p)
    {
        return Some(why.replace("do that", &format!("cast {name}")));
    }
    if !engine::cast::castable(g, p, c, "hand") {
        return Some(format!("Something on the battlefield stops you casting {name} right now."));
    }
    None
}

/// the person p casts or uses c from their hand: they pick the way when there is more than one. None, or why not
pub fn play(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let name = cname(g, c);
    if !g.player(p).hand.contains(&c) {
        return Ok(Some(format!("{name} isn't in your hand.")));
    }
    let mut ways = ways(g, p, c);
    let k = match ways.len() {
        0 => return Ok(Some(format!("{name} counters a spell: cast it when a spell you can counter is cast."))),
        1 => 0,
        _ => {
            let labels: Vec<String> = ways.iter().map(|w| w.1.clone()).collect();
            let prompt = format!("{name}: which?");
            let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
                return Ok(None);
            };
            k
        }
    };
    let way = ways.swap_remove(k).0;
    if way != Way::Transmute
        && let Some(why) = may_cast(g, p, c)
    {
        return Ok(Some(why));
    }
    run(g, p, c, way)
}

fn run(g: &mut Game, p: PlayerId, c: CardId, way: Way) -> Res<Why> {
    let name = cname(g, c);
    let cancelled = || Ok(Some("Cancelled.".into()));
    let cost = engine::mana::cost_of(g, p, c);
    match way {
        Way::Counter if name == "Louisoix's Sacrifice" => louisoix(g, p, c, false),
        Way::CounterAbility => louisoix(g, p, c, true),
        Way::Counter => super::human::cast_counterspell(g, p, c),
        Way::Creature => super::human::cast(g, p, c, "hand"),
        Way::Transmute => transmute(g, p, c),
        Way::CounterTap => {
            let Some(taps) = pick_taps(g, p, c)? else { return cancelled() };
            counter_with(g, p, c, Ctx { mode: Some(intern("tap")), perms: taps, ..Ctx::default() })
        }
        Way::CounterSpirit => counter_with(g, p, c, Ctx { mode: Some(intern("spirit")), ..Ctx::default() }),
        Way::ChooseTwo => cryptic(g, p, c),
        Way::Command => command(g, p, c),
        Way::Destroy => {
            let any = name == "Pyroblast";
            let mut ms = targets(g, p, c, |m| any || blue(g, m));
            ms.sort_by_key(|&m| (!blue(g, m), g.perm(m).owner == p));
            let prompt = format!("{name}: destroy which permanent (it is destroyed only if it is blue)?");
            let Some(t) = pick(g, p, &prompt, &ms)? else { return cancelled() };
            on_target(g, p, c, cost.parts(), t, |g, p, c, t| {
                if !colors_of(g, t).has('U') {
                    crate::glog!(g, "    {} is not blue: nothing happens", g.perm(t).name);
                    return Ok(());
                }
                if g.players.iter().any(|q| q.lands.contains(&t)) {
                    return crate::impls::fixes::destroy_land(g, g.perm(t).owner, t);
                }
                engine::removal::apply_removal(g, Some(p), t, "destroy", Some(c))
            })
        }
        Way::Tuck => {
            let Some(t) = pick(g, p, "Sudden Setback: which permanent?", &nonlands(g, p, c))? else {
                return cancelled();
            };
            on_target(g, p, c, cost.parts(), t, |g, p, c, t| engine::removal::apply_removal(g, Some(p), t, "topbot", Some(c)))
        }
        Way::Bounce if name == SINK => {
            let ms = opposing_nonlands(g, p, c);
            let Some(t) = pick(g, p, "Return which permanent?", &ms)? else { return cancelled() };
            on_target(g, p, c, cost.parts(), t, |g, _, _, t| zones::bounce(g, t))
        }
        Way::Bounce => {
            let Some(t) = pick(g, p, "Return which creature?", &creatures(g, p, c))? else { return cancelled() };
            on_target(g, p, c, cost.parts(), t, |g, _, _, t| if g.is_creature(t) { zones::bounce(g, t) } else { Ok(()) })
        }
        Way::Exile => {
            let ms: Vec<PermId> = creatures(g, p, c).into_iter().filter(|&m| small(g, m)).collect();
            let Some(t) = pick(g, p, "Exile which creature?", &ms)? else { return cancelled() };
            on_target(g, p, c, cost.parts(), t, |g, p, c, t| {
                if small(g, t) { engine::removal::apply_removal(g, Some(p), t, "exile", Some(c)) } else { Ok(()) }
            })
        }
        Way::Malice => {
            let ms: Vec<PermId> = creatures(g, p, c).into_iter().filter(|&m| !colors_of(g, m).has('B')).collect();
            let Some(t) = pick(g, p, "Malice: destroy which creature?", &ms)? else { return cancelled() };
            let cost = way_cost(g, p, c, Way::Malice);
            on_target(g, p, c, cost, t, |g, p, c, t| {
                if colors_of(g, t).has('B') {
                    return Ok(()); // (a changed target must still be nonblack)
                }
                engine::removal::apply_removal(g, Some(p), t, "destroy", Some(c))
            })
        }
        Way::Shrink => {
            let Some(t) = pick(g, p, "-5/-0 on which creature?", &creatures(g, p, c))? else { return cancelled() };
            on_target(g, p, c, cost.parts(), t, |g, _, _, t| {
                if g.is_creature(t) {
                    crate::impls::common::eot(g, t, -5, 0);
                }
                Ok(())
            })
        }
        Way::Tap => {
            let Some(taps) = pick_taps(g, p, c)? else { return cancelled() };
            let ctx = Ctx { target: taps.first().copied(), perms: taps.clone(), ..Ctx::default() };
            spell(g, p, c, cost.parts(), ctx, move |g, p, done| {
                tap(g, p, c, &done.perms); // (its targets as it resolves, changed ones included)
                Ok(())
            })
        }
        Way::Draw => spell(g, p, c, cost.parts(), no_target(0), |g, p, _| {
            zones::draw(g, p, 1, false)?;
            crate::impls::alela::empower(g, p, 2);
            Ok(())
        }),
        Way::Buff => spell(g, p, c, cost.parts(), no_target(2), |g, p, _| {
            for m in g.player(p).perms.clone() {
                if g.is_creature(m) && !g.perm(m).phased {
                    crate::impls::common::eot(g, m, 1, 2);
                }
            }
            Ok(())
        }),
        Way::Spirit => {
            let cost = way_cost(g, p, c, Way::Spirit);
            spell(g, p, c, cost, Ctx::default(), |g, p, _| crate::impls::bulk_blue::spirit_token(g, p))
        }
        Way::Scion => spell(g, p, c, cost.parts(), Ctx::default(), |g, p, _| {
            let spec = zones::Tokens {
                color: Some(crate::cards::Colors::NONE),
                types: vec!["eldrazi", "scion"],
                ..zones::Tokens::new(1, 1)
            };
            zones::make_tokens(g, p, spec)?;
            Ok(())
        }),
    }
}

/// a mode that targets nothing, as the cast records it
fn no_target(mode: usize) -> Ctx {
    Ctx { modes: Some(vec![mode]), announced: true, ..Ctx::default() }
}

/// tap those of the targets still there
fn tap(g: &mut Game, p: PlayerId, c: CardId, ms: &[PermId]) {
    for &m in ms {
        if targetable(g, p, c, m) {
            g.perm_mut(m).tapped = true;
            crate::glog!(g, "    {} is tapped", g.perm(m).name);
        }
    }
}

/// pay, then the spell goes on the stack with `ctx` (it can be countered, or its target changed) and `effect` runs
/// with the ctx it left with. None, or why it couldn't be cast
fn spell(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    cost: (u32, String),
    ctx: Ctx,
    effect: impl FnOnce(&mut Game, PlayerId, &Ctx) -> Res,
) -> Res<Why> {
    let name = cname(g, c);
    if let Some(why) = mana::pay_card_from_pool(g, p, c, cost.0, &cost.1) {
        return Ok(Some(format!("Can't cast {name}. {why}")));
    }
    let pl = g.player_mut(p);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(Some(format!("{name} left your hand."))) };
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts {name}", g.player(p).name);
    let (imp, aff) = match ctx.target {
        Some(t) if g.perm(t).owner != p => {
            let v = crate::ai::values::pval_for(g, g.perm(t).owner, t);
            (v, vec![(g.perm(t).owner, v)])
        }
        _ => (2.0, vec![]),
    };
    // on the stack first, its cast triggers above it (CR 601.2a, 601.2i)
    let cast = stack::cast_begin(g, p, c, "hand", ctx, imp, aff)?.generic(g);
    if let Some((who, ctx)) = stack::cast_finish(g, p, cast)? {
        effect(g, who, &ctx)?;
        g.player_mut(p).gy.push(c);
    }
    engine::life::check_state(g)?;
    Ok(None)
}

/// a spell with one permanent target: the effect happens to what it targets as it resolves, if still legal
fn on_target(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    cost: (u32, String),
    t: PermId,
    effect: impl FnOnce(&mut Game, PlayerId, CardId, PermId) -> Res,
) -> Res<Why> {
    spell(g, p, c, cost, Ctx { target: Some(t), ..Ctx::default() }, |g, p, ctx| match ctx.target {
        Some(t) if targetable(g, p, c, t) => effect(g, p, c, t),
        _ => {
            crate::glog!(g, "    {} fizzles (its target is gone or no longer legal)", g.db.get(c).name);
            Ok(())
        }
    })
}

/// cast the counter half with further modes (`after_counter` carries them out)
fn counter_with(g: &mut Game, p: PlayerId, c: CardId, modes: Ctx) -> Res<Why> {
    g.person_modes = Some(Box::new(modes));
    let r = super::human::cast_counterspell(g, p, c);
    g.person_modes = None; // (taken as it was cast, or not cast)
    r
}

/// Kozilek's Command (X, choose two different modes) and Eldrazi Confluence (choose three, a mode as often as you
/// like): X, the modes and each mode's target (CR 601.2b-c), then the cast
fn command(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let name = cname(g, c);
    let cancelled = || Ok(Some("Cancelled.".into()));
    let kozilek = name == KOZILEK;
    let (gn, pips) = engine::mana::cost_of(g, p, c).parts();
    if let Some(why) = mana::card_cost_problem(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast {name}. {why}")));
    }
    let mut x = 0u32;
    if kozilek {
        let mut max = 0;
        while max < 60 && mana::card_cost_problem(g, p, c, gn + max + 1, &pips).is_none() {
            max += 1;
        }
        let labels: Vec<String> = (0..=max).map(|x| format!("X = {x}")).collect();
        let prompt = format!("{name}: choose X");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return cancelled();
        };
        x = k as u32;
    }
    // (the mode, its words, does it target a permanent or a player)
    let all: &[(usize, &str, bool)] = if kozilek {
        &[
            (commands::SPAWN, "target player creates X 0/1 Eldrazi Spawn", true),
            (commands::SCRY, "target player scries X, then draws a card", true),
            (commands::EXILE, "exile target creature with mana value X or less", true),
            (commands::GRAVES, "exile up to X cards from graveyards", false),
        ]
    } else {
        &[
            (commands::SHRINK, "target creature gets +3/-3 until end of turn", true),
            (commands::FLICKER, "exile target nonland permanent, then return it tapped", true),
            (commands::SCION, "create a 1/1 Eldrazi Scion", false),
        ]
    };
    let count = if kozilek { 2 } else { 3 };
    let mut picks: Vec<(usize, crate::impls::t6_redirects::Pick)> = vec![];
    let mut cards: Vec<CardId> = vec![];
    for i in 1..=count {
        let open: Vec<&(usize, &str, bool)> = all
            .iter()
            .filter(|m| !kozilek || !picks.iter().any(|x| x.0 == m.0))
            .filter(|m| !m.2 || !commands::command_targets(g, p, c, m.0, x as i32).is_empty())
            .collect();
        let labels: Vec<String> = open.iter().map(|m| m.1.to_string()).collect();
        let prompt = format!("{name}: choose mode {i} of {count}");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return cancelled();
        };
        let &(mode, words, targeted) = open[k];
        let mut target = (None, None);
        if targeted {
            let tg = commands::command_targets(g, p, c, mode, x as i32);
            let labels: Vec<String> = tg.iter().map(|&t| legal::describe_target(g, p, t)).collect();
            let prompt = format!("{name}: {words}");
            let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else {
                return cancelled();
            };
            match tg[k] {
                Target::Perm(m) => target.0 = Some(m),
                Target::Player(q) => target.1 = Some(q),
            }
        } else if kozilek {
            // "up to X target cards from graveyards"
            while cards.len() < x as usize {
                let now: &Game = g;
                let left: Vec<(CardId, String)> = now
                    .players
                    .iter()
                    .flat_map(|q| q.gy.iter().map(move |&card| (card, format!("{} ({}'s)", cname(now, card), q.name))))
                    .filter(|(card, _)| !cards.contains(card))
                    .collect();
                if left.is_empty() {
                    break;
                }
                let labels: Vec<String> = left.iter().map(|x| x.1.clone()).collect();
                let prompt = format!("{name}: exile which card ({} of up to {x})?", cards.len() + 1);
                let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("done"), None)? else { break };
                cards.push(left[k].0);
            }
        }
        picks.push((mode, target));
    }
    picks.sort_by_key(|x| x.0); // modes are carried out in the printed order
    let mut ctx = Ctx { x: x as i32, cards, ..Ctx::default() };
    commands::set_command(&mut ctx, picks);
    spell(g, p, c, (gn + x, pips), ctx, move |g, who, done| {
        if let Some(f) = g.registry.get(c).and_then(|i| i.resolve) {
            f(g, who, c, done)?;
        }
        Ok(())
    })
}

const TAP_ALL: u32 = 1;
const DRAW: u32 = 2;

/// Cryptic Command: the two modes, then the cast
fn cryptic(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let counter = !super::human::counter_cands(g, p, c).is_empty();
    let mut left: Vec<(&str, &str)> = vec![];
    if counter {
        left.push(("counter", "counter target spell"));
    }
    if !targets(g, p, c, |_| true).is_empty() {
        left.push(("bounce", "return target permanent to its owner's hand"));
    }
    left.push(("tap", "tap all creatures your opponents control"));
    left.push(("draw", "draw a card"));
    let mut picked: Vec<&str> = vec![];
    for i in 1..=2 {
        let labels: Vec<String> = left.iter().map(|m| m.1.to_string()).collect();
        let prompt = format!("Cryptic Command: choose mode {i} of 2");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Some("Cancelled.".into()));
        };
        picked.push(left.remove(k).0);
    }
    let mut ctx = Ctx { mode: Some(intern("cryptic")), ..Ctx::default() };
    if picked.contains(&"bounce") {
        let ms = targets(g, p, c, |_| true);
        let Some(t) = pick(g, p, "Cryptic Command: return which permanent?", &ms)? else {
            return Ok(Some("Cancelled.".into()));
        };
        ctx.perms = vec![t];
    }
    ctx.kicks = u32::from(picked.contains(&"tap")) * TAP_ALL + u32::from(picked.contains(&"draw")) * DRAW;
    if picked.contains(&"counter") {
        return counter_with(g, p, c, ctx);
    }
    ctx.target = ctx.perms.first().copied();
    let cost = engine::mana::cost_of(g, p, c);
    spell(g, p, c, cost.parts(), ctx, move |g, p, done| {
        // (its one target, if it has one, may have been changed)
        let bounce: Vec<PermId> = done.target.into_iter().collect();
        if !bounce.is_empty() && !bounce.iter().any(|&m| targetable(g, p, c, m)) {
            crate::glog!(g, "    Cryptic Command fizzles");
            return Ok(());
        }
        cryptic_rest(g, p, c, &bounce, done.kicks)
    })
}

fn cryptic_rest(g: &mut Game, p: PlayerId, c: CardId, bounce: &[PermId], kicks: u32) -> Res {
    for &m in bounce {
        if targetable(g, p, c, m) {
            if g.players.iter().any(|q| q.lands.contains(&m)) {
                zones::bounce(g, m)?;
            } else {
                engine::removal::apply_removal(g, Some(p), m, "bounce", Some(c))?;
            }
        }
    }
    if kicks & TAP_ALL != 0 {
        for q in g.opps(p).collect::<Vec<_>>() {
            for m in g.player(q).perms.clone() {
                if g.is_creature(m) && !g.perm(m).phased {
                    g.perm_mut(m).tapped = true;
                }
            }
        }
        crate::glog!(g, "    the opponents' creatures are tapped");
    }
    if kicks & DRAW != 0 {
        zones::draw(g, p, 1, false)?;
    }
    Ok(())
}

/// the other modes of a person's counterspell, as it resolves (`modes` is what was chosen as it was cast). `legal`: its
/// target spell was still there; with no legal target at all the whole spell does nothing
pub fn after_counter(g: &mut Game, p: PlayerId, c: CardId, modes: &Ctx, legal: bool) -> Res {
    let still = |g: &Game| modes.perms.iter().any(|&m| targetable(g, p, c, m));
    if !legal && !still(g) {
        return Ok(());
    }
    match modes.mode {
        Some("tap") => tap(g, p, c, &modes.perms),
        Some("spirit") => crate::impls::bulk_blue::spirit_token(g, p)?,
        Some("cryptic") => cryptic_rest(g, p, c, &modes.perms, modes.kicks)?,
        Some("gift") => {
            if let Some(o) = modes.victim {
                zones::add_treasure(g, o, 1)?;
            }
            for a in g.players.iter().filter(|x| x.alive).map(|x| x.id).collect::<Vec<_>>() {
                engine::cast::lock_this_turn(g, a, LockKind::AllSpells);
            }
            crate::glog!(g, "    nobody can cast spells this turn");
        }
        _ => {}
    }
    Ok(())
}

/// Bilbo's Gambit: "gift a Treasure" is the caster's choice as they cast it
pub fn ask_gift(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if &*g.db.get(c).name != "Bilbo's Gambit" {
        return Ok(());
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let mut labels = vec!["no gift".to_string()];
    labels.extend(
        opps.iter().map(|&o| format!("gift {} a Treasure: nobody can cast spells this turn", g.player(o).name)),
    );
    let k = choices::choose_one(g, p, "choose", "Bilbo's Gambit: promise a gift?", &labels)?;
    if k > 0 {
        let gift = Ctx { mode: Some(intern("gift")), victim: Some(opps[k - 1]), ..Ctx::default() };
        g.person_modes = Some(Box::new(gift));
    }
    Ok(())
}

/// transmute ({1}{U}{U} Muddle the Mixture, {1}{U}{B} Perplex; sorcery speed): discard it to search for a card with the
/// same mana value
fn transmute(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let name = cname(g, c);
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", "transmute")));
    }
    if crate::impls::t6_stax::needle_stops(g, &name) {
        return Ok(Some(format!("{name}'s abilities can't be activated (its name was chosen).")));
    }
    let pips = if name == "Perplex" { "UB" } else { "UU" };
    if let Some(why) = mana::pay_from_pool(g, p, 1, pips) {
        return Ok(Some(format!("Can't transmute {name}. {why}")));
    }
    let mv = g.db.get(c).cmc;
    crate::glog!(g, "  {} transmutes {name}", g.player(p).name);
    zones::channel_discard(g, p, c)?;
    stack::ability_run(g, p, None, Some(c), "transmute", None, None, |g| {
        let prompt = format!("Transmute: search your library for a card with mana value {mv}");
        let found = choices::search(g, p, &move |g: &Game, x| g.db.get(x).cmc == mv, 1, &prompt, true)?;
        // (`search` takes it out of the library and shuffles)
        for x in found {
            g.player_mut(p).hand.push(x);
            crate::glog!(g, "  {} reveals {}", g.player(p).name, g.db.get(x).name);
        }
        Ok(())
    })?;
    Ok(None)
}

/// Louisoix's Sacrifice ({U}, sacrifice a legendary creature or pay {2}: counter target activated ability, triggered
/// ability, or noncreature spell): the person picks the target and how the extra cost is paid
fn louisoix(g: &mut Game, p: PlayerId, c: CardId, ability: bool) -> Res<Why> {
    let name = cname(g, c);
    let cancelled = || Ok(Some("Cancelled.".into()));
    let items: Vec<(u32, String)> = if ability {
        abilities(g)
    } else {
        super::human::counter_cands(g, p, c)
            .iter()
            .map(|it| (it.id, format!("{}'s {}", g.player(it.controller).name, it.name)))
            .collect()
    };
    if items.is_empty() {
        return Ok(Some(format!("{name} has nothing to counter right now.")));
    }
    let mut k = 0;
    if items.len() > 1 {
        let labels: Vec<String> = items.iter().map(|x| x.1.clone()).collect();
        let prompt = format!("{name}: counter which?");
        let Some(i) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else {
            return cancelled();
        };
        k = i;
    }
    let id = items[k].0;
    let ability = ability || g.stack.iter().any(|x| x.id == id && x.kind != StackKind::Spell);
    // {U} with the taxes, without the {2}; the {2} or a legendary creature on top
    let (gn, pips) = engine::mana::cost_of(g, p, c).parts();
    let legends: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && crate::impls::mine::is_legendary(g, m))
        .collect();
    let can_pay = mana::card_cost_problem(g, p, c, gn + 2, &pips).is_none();
    let mut labels: Vec<String> =
        legends.iter().map(|&m| format!("sacrifice {}", legal::describe_target(g, p, Target::Perm(m)))).collect();
    if can_pay {
        labels.push("pay {2}".into());
    }
    if labels.is_empty() || mana::card_cost_problem(g, p, c, gn, &pips).is_some() {
        return Ok(Some(format!("Can't cast {name}: it costs {{U}} and a legendary creature or {{2}}.")));
    }
    let mut j = 0;
    if labels.len() > 1 {
        let prompt = format!("{name}: the additional cost?");
        let Some(i) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return cancelled();
        };
        j = i;
    }
    let sac = legends.get(j).copied();
    let extra = if sac.is_some() { 0 } else { 2 };
    if let Some(why) = mana::pay_card_from_pool(g, p, c, gn + extra, &pips) {
        return Ok(Some(why));
    }
    let mark = g.trig_queue.len();
    if let Some(m) = sac {
        crate::glog!(g, "  {} sacrifices {}", g.player(p).name, g.perm(m).name);
        stack::paying(g, |g| zones::die(g, m, "sac"))?; // (a dies trigger waits for the spell, above it)
    }
    if !ability {
        let r = stack::cast_counter_spell_paid(g, p, c, id, &[], None, None, mark)?;
        return Ok((!r).then(|| format!("{name} couldn't be cast.")));
    }
    let pl = g.player_mut(p);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(Some(format!("{name} left your hand."))) };
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    let aimed = Ctx { counter: Some(id), ..Ctx::default() };
    let Some((_, now)) = stack::cast_window(g, p, c, "hand", aimed, 4.0, vec![])? else { return Ok(None) };
    let id = now.counter.unwrap_or(id);
    g.player_mut(p).gy.push(c);
    if let Some(it) = g.stack.iter_mut().find(|x| x.id == id && !x.countered) {
        it.countered = true;
        it.countered_by = Some(c);
        let what = it.name.clone();
        crate::glog!(g, "    {what} is countered ({name})");
    }
    Ok(None)
}
