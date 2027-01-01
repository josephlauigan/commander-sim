//! Python's `cards/impl/lands.py`: utility lands for the opponent pools: creature lands, channel lands,
//! sacrifice-to-draw lands, land destruction, graveyard lands and the rest. Lands are not permanents in `perms`, so
//! their abilities are offered through the `land_options` slot (brain.hook_options, through `land_options` here)
//! and upkeep through `land_upkeep` (cardcode::turn_start).
//!
//! Creature lands become a creature (a token standing in for the land) until end of turn: the land leaves the
//! player's lands while animated and comes back at the start of the next turn; if the creature died, the land goes
//! to the graveyard.

use crate::cards::{CardDb, Colors, Types};
use crate::engine::life::lose_life;
use crate::engine::mana::{can_pay, pay, total_mana};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::{ability_run_w, ability_window_card};
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::values::{epow, etgh, hand_proper, indestructible, protected_from, pval, threat, untargetable};
use crate::engine::zones::{
    Enter, Tokens, channel_discard, draw, enter, land_ramp, make_tokens, max_by, mill, searchable,
};
use crate::flow::Res;
use crate::hooks::{Action, Assign, Call, Event, LandOptionsFn, Opt, Registry};
use crate::ids::{CardId, PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

pub const BASICS: [&str; 6] = ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"];

// ------------------------------------------------------------------ helpers
/// Python's `max(xs, key=...)` with a tuple key: the first item with the highest key
fn first_max<T: Copy, K: PartialOrd>(xs: &[T], key: impl Fn(T) -> K) -> Option<T> {
    let mut best: Option<(T, K)> = None;
    for &x in xs {
        let k = key(x);
        if best.as_ref().is_none_or(|b| k > b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

fn name_of(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn land_name(g: &Game, l: PermId) -> &str {
    name_of(g, g.perm(l).card())
}

fn has_land(g: &Game, p: PlayerId, l: PermId) -> bool {
    g.player(p).lands.contains(&l) && !g.perm(l).phased // (a phased-out permanent is not there: CR 702.26b)
}

fn opt(utility: f64, label: String, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Plan { f, arg }) }
}

/// two ids in one option argument (a land and the card, permanent or land it acts on)
fn pack(a: u32, b: u32) -> i64 {
    ((b as i64) << 32) | a as i64
}

fn unpack(arg: i64) -> (u32, u32) {
    ((arg & 0xffff_ffff) as u32, (arg >> 32) as u32)
}

fn remove_first(v: &mut Vec<CardId>, c: CardId) -> bool {
    match v.iter().position(|&x| x == c) {
        Some(i) => {
            v.remove(i);
            true
        }
        None => false,
    }
}

/// lands.land_options: the activated abilities of p's lands (each land's `land_options` slot)
pub fn land_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = vec![];
    for l in g.player(p).lands.clone() {
        if crate::engine::mana::moon_land(g, l) {
            continue; // Blood Moon: no abilities
        }
        if crate::impls::t6_stax::needle_stops(g, name_of(g, g.perm(l).card())) {
            continue; // Pithing Needle names this land
        }
        if let Some(f) = g.registry.get(g.perm(l).card()).and_then(|i| i.land_options) {
            // a summoning-sick creature land (Astral Dragon's copy) can't use a {T} ability: it counts as tapped for them
            let sick = g.perm(l).sick && !g.perm(l).tapped && g.is_creature(l);
            g.perm_mut(l).tapped |= sick;
            let r = f(g, l, p, post);
            if sick {
                g.perm_mut(l).tapped = false;
            }
            o.extend(r?);
        }
    }
    Ok(o)
}

/// lands.land_upkeep: p's lands' upkeep abilities (Emeria, the Sky Ruin)
pub fn land_upkeep(g: &mut Game, p: PlayerId) -> Res {
    for l in g.player(p).lands.clone() {
        if crate::engine::mana::moon_land(g, l) {
            continue;
        }
        if let Some(f) = g.registry.get(g.perm(l).card()).and_then(|i| i.land_upkeep) {
            f(g, l, p)?;
        }
    }
    Ok(())
}

/// lands.pay_without: pay a land's activation cost with other sources (the land itself stays untapped)
pub fn pay_without(g: &mut Game, p: PlayerId, l: PermId, generic: u32, pips: &str) -> Res<bool> {
    let Some(i) = g.player(p).lands.iter().position(|&x| x == l) else { return Ok(false) };
    g.player_mut(p).lands.remove(i);
    let r = if can_pay(g, p, generic, pips, false) {
        pay(g, p, generic, pips, false).map(crate::engine::cost::Paid::ok)
    } else {
        Ok(false)
    };
    let lands = &mut g.player_mut(p).lands;
    lands.insert(i.min(lands.len()), l);
    r
}

/// lands.can_pay_without: could p pay this with sources other than the land?
pub fn can_pay_without(g: &mut Game, p: PlayerId, l: PermId, generic: u32, pips: &str) -> bool {
    let Some(i) = g.player(p).lands.iter().position(|&x| x == l) else { return false };
    g.player_mut(p).lands.remove(i);
    let ok = can_pay(g, p, generic, pips, false);
    g.player_mut(p).lands.insert(i, l);
    ok
}

/// Land l of p's, animated, stops being a creature so that it can leave the battlefield as the land it is: the creature
/// goes and the land is back in `lands`. Nothing to do for a land that is not animated
pub(crate) fn unanimate(g: &mut Game, p: PlayerId, l: PermId) {
    let Some(i) = g.animated.iter().position(|a| a.0 == p && a.2 == l && g.perm(a.1).on_bf) else { return };
    let (_, m, _) = g.animated.remove(i);
    g.player_mut(p).perms.retain(|&x| x != m);
    g.perm_mut(m).on_bf = false;
    g.perm_mut(l).tapped = g.perm(m).tapped;
    g.perm_mut(l).on_bf = true;
    g.player_mut(p).lands.push(l);
    g.bf_ver += 1;
}

/// lands.sac_land: p sacrifices land l (it goes to the graveyard)
pub fn sac_land(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    let cd = g.perm(l).real_card();
    let mut card = false; // (a token land, a Mirrorworks copy, just ceases to exist: no card goes to the graveyard)
    if has_land(g, p, l) {
        card = crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy));
    }
    if card && !g.hooks.is_empty() {
        crate::engine::hooks::fire_trigger_for_land(g, l, Event::LandGy, Call::Cards { p, cards: vec![cd] })?;
    }
    Ok(())
}

/// fixes.destroy_land (a copy: fixes.rs is ported separately; the same few lines)
fn destroy_land(g: &mut Game, q: PlayerId, l: PermId) -> Res {
    if !has_land(g, q, l)
        || crate::dsl::lands_have_kw(g, q, "indestructible")
        || crate::engine::values::indestructible(g, l)
    {
        return Ok(()); // (Avacyn, Angel of Hope: q's lands are indestructible; Darksteel Citadel)
    }
    let cd = g.perm(l).real_card();
    let went = crate::engine::turn::remove_land(g, q, l, Some(crate::engine::zones::Zone::Gy));
    crate::glog!(g, "    {} ({}) is destroyed", name_of(g, cd), g.player(q).name);
    if went && !g.hooks.is_empty() {
        crate::engine::hooks::fire_trigger_for_land(g, l, Event::LandGy, Call::Cards { p: q, cards: vec![cd] })?;
    }
    Ok(())
}

// ------------------------------------------------------------------ creature lands
/// The lands p controls (a phased-out one does not count), an animated one among them: while a creature stands in for a land (`Game::animated`) the land is
/// not in `lands`, but it is still a land p controls. For every count the rules make of "lands you control"
pub fn controlled(g: &Game, p: PlayerId) -> impl Iterator<Item = PermId> + '_ {
    let animated = g.animated.iter().filter(move |a| {
        let m = g.perm(a.1);
        m.on_bf && !m.phased && m.owner == p
    });
    g.player(p).lands.iter().copied().filter(|&l| !g.perm(l).phased).chain(animated.map(|a| a.2))
}

/// p's lands that can be chosen: a phased-out one is treated as though it didn't exist (CR 702.26b)
pub fn present(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).lands.iter().copied().filter(|&l| !g.perm(l).phased).collect()
}

/// p's permanents: the battlefield's and the lands (an animated land once, a phased-out one not at all), and the
/// Treasure, Clue, Food and Blood tokens, which are counts
pub fn permanents(g: &Game, p: PlayerId) -> u32 {
    let pl = g.player(p);
    let body = |m: PermId| g.animated.iter().any(|a| a.1 == m);
    let perms = pl.perms.iter().filter(|&&m| g.perm(m).on_bf && !g.perm(m).phased && !body(m)).count();
    // (the engine keeps the one Incubator token as its counters on the player)
    (perms + count(g, p)) as u32 + crate::engine::values::artifact_tokens(g, p)
}

/// The city's blessing (ascend: ten or more permanents; once had, kept for the game, CR 702.131c): does p have it, or
/// get it now? Asked by the ascend cards
pub fn city_blessing(g: &mut Game, p: PlayerId) -> bool {
    let key = intern("city_blessing");
    if g.player(p).stats.get(&key).is_some_and(|&n| n > 0) {
        return true;
    }
    if permanents(g, p) >= 10 {
        g.player_mut(p).stat(key, 1);
        crate::glog!(g, "    {} has the city's blessing", g.player(p).name);
        return true;
    }
    false
}

/// An ascend permanent gives its controller the blessing as soon as they have ten, not only when the card asks
pub fn ascend_sba(g: &mut Game, src: PermId) -> Res {
    let p = g.perm(src).owner;
    city_blessing(g, p);
    Ok(())
}

/// how many lands p controls (`controlled`)
pub fn count(g: &Game, p: PlayerId) -> usize {
    controlled(g, p).count()
}

/// lands.revert_animated: at the start of a turn, animated lands stop being creatures (or went to the graveyard if
/// the creature died)
pub fn revert_animated(g: &mut Game) -> Res {
    if g.animated.is_empty() {
        return Ok(());
    }
    for (p, m, l) in std::mem::take(&mut g.animated) {
        if g.perm(m).on_bf && g.perm(m).owner == p {
            g.player_mut(p).perms.retain(|&x| x != m);
            g.perm_mut(m).on_bf = false;
            g.perm_mut(m).data.remove(DataKey::PhaseInWith);
            g.perm_mut(l).tapped = g.perm(m).tapped;
            let plus = g.perm(m).plus;
            if plus != 0 && land_name(g, l) == "Raging Ravine" {
                l_counters_set(g, l, plus);
            }
            g.perm_mut(l).on_bf = true;
            g.player_mut(p).lands.push(l);
        } else if g.perm(m).owner == p && g.player(p).alive {
            crate::engine::zones::to_zone_card(g, l, crate::engine::zones::Zone::Gy); // (a token land just ceases to exist)
        }
    }
    Ok(())
}

/// lands.L_counters: +1/+1 counters kept on a creature land (Raging Ravine) between animations
pub fn l_counters(g: &Game, l: PermId) -> i32 {
    g.perm(l).data.int(DataKey::Counters) as i32
}

fn l_counters_set(g: &mut Game, l: PermId, n: i32) {
    g.perm_mut(l).data.set(DataKey::Counters, Val::Int(n as i64));
}

/// lands.animate: land l becomes a pw/tg creature until the start of the next turn (a token standing in for it). One
/// that entered this turn is summoning sick: no attack and no {T} ability, its mana included (CR 302.6).
pub fn animate(g: &mut Game, p: PlayerId, l: PermId, pw: i32, tg: i32, kws: &[&'static str], fly: bool) -> PermId {
    if g.is_creature(l) {
        // already a creature (a token copy made by Astral Dragon): the ability only sets its size and gives it keywords
        // until end of turn (a later effect than the copy's 3/3), so it stays the same object
        let (cp, ct) = (crate::engine::values::epow(g, l), crate::engine::values::etgh(g, l));
        let plus = g.perm(l).plus;
        let x = g.perm_mut(l);
        x.eot_pt = (x.eot_pt.0 + pw + plus - cp, x.eot_pt.1 + tg + plus - ct);
        for &k in kws {
            if !x.eot_kw.contains(&k) {
                x.eot_kw.push(k);
            }
        }
        crate::glog!(g, "  {} animates {}", g.player(p).name, land_name(g, l));
        return l;
    }
    crate::engine::turn::remove_land(g, p, l, None); // (parked: the creature stands in for it until the turn ends)
    let name = intern(land_name(g, l));
    let tapped = g.perm(l).tapped;
    let sick = g.perm(l).sick || g.land_entered_this_turn(l);
    let plus = l_counters(g, l);
    let m = g.new_perm(p, None, name, pw, tg);
    let x = g.perm_mut(m);
    x.fly = fly;
    x.tapped = tapped;
    x.sick = sick;
    x.dt = kws.contains(&"deathtouch");
    x.lifelink = kws.contains(&"lifelink");
    x.ttypes = vec!["land"];
    x.plus = plus;
    x.data.set(DataKey::Land, Val::Land(l));
    for &k in kws {
        if !x.eot_kw.contains(&k) {
            x.eot_kw.push(k);
        }
    }
    x.on_bf = true;
    g.player_mut(p).perms.push(m);
    g.animated.push((p, m, l));
    crate::glog!(g, "  {} animates {}", g.player(p).name, name);
    m
}

/// lands.open_attack: is there an opponent this creature could hit (no untapped blocker that stops it)?
pub fn open_attack(g: &Game, p: PlayerId, power: i32, evasive: bool) -> bool {
    for q in g.opps(p) {
        let blockers: Vec<PermId> = g
            .player(q)
            .perms
            .iter()
            .copied()
            .filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased)
            .collect();
        if evasive || blockers.is_empty() || blockers.iter().map(|&b| etgh(g, b)).max().unwrap_or(0) < power {
            return true;
        }
    }
    false
}

/// a creature land: {gen}{pips}: pw/tg with these keywords until end of turn
struct Manland {
    name: &'static str,
    generic: u32,
    pips: &'static str,
    pw: i32,
    tg: i32,
    kws: &'static [&'static str],
    fly: bool,
}

const MANLANDS: [Manland; 6] = [
    // {1}: 2/2 with all creature types until end of turn (attacks when open)
    Manland { name: "Mutavault", generic: 1, pips: "", pw: 2, tg: 2, kws: &[], fly: false },
    Manland { name: "Hissing Quagmire", generic: 1, pips: "BG", pw: 2, tg: 2, kws: &["deathtouch"], fly: false },
    Manland { name: "Needle Spires", generic: 2, pips: "RW", pw: 2, tg: 1, kws: &["double strike"], fly: false },
    // {2}{R}{G}: 3/3 until end of turn; a +1/+1 counter each time it attacks (kept on the land: CI.keyword_attack)
    Manland { name: "Raging Ravine", generic: 2, pips: "RG", pw: 3, tg: 3, kws: &[], fly: false },
    // {3}{B}: 3/3 menace until end of turn; exiles a card from the defender's graveyard when it attacks
    // (CI.keyword_attack)
    Manland { name: "Hive of the Eye Tyrant", generic: 3, pips: "B", pw: 3, tg: 3, kws: &["menace"], fly: false },
    // --- Tiers 4/5 (winota): {1}: a 1/1 flying artifact creature until end of turn (its {1},{T} pump is left out)
    Manland { name: "Blinkmoth Nexus", generic: 1, pips: "", pw: 1, tg: 1, kws: &[], fly: true },
];

fn manland_of(g: &Game, l: PermId) -> &'static Manland {
    let n = land_name(g, l);
    MANLANDS.iter().find(|x| x.name == n).expect("a creature land")
}

/// lands.manland: animated to attack when it has an open attack
fn manland_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let ml = manland_of(g, l);
    if g.is_creature(l) {
        return Ok(vec![]); // (a token copy that is already a creature, Astral Dragon's: animating it would only shrink it)
    }
    if post != Some(false) || g.perm(l).tapped || !can_pay_without(g, p, l, ml.generic, ml.pips) {
        return Ok(vec![]);
    }
    let pl = g.player(p);
    let played = pl.land_turn == pl.turns as i32 && pl.lands.last() == Some(&l);
    if played || (g.land_entered_this_turn(l) && !ml.kws.contains(&"haste")) {
        return Ok(vec![]); // it would be summoning sick
    }
    let spare = total_mana(g, p, false) as i64 - (ml.generic as i64 + ml.pips.len() as i64) - 1;
    let evasive = ml.fly || ml.kws.contains(&"menace");
    let power = ml.pw + l_counters(g, l);
    if !open_attack(g, p, power, evasive) {
        return Ok(vec![]);
    }
    let u = 0.8 + 0.35 * power as f64 + if spare >= 2 { 0.5 } else { -0.8 };
    Ok(vec![opt(u, format!("animate {}", ml.name), manland_go, l.0 as i64)])
}

fn manland_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    let ml = manland_of(g, l);
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, ml.generic, ml.pips)? {
        return Ok(false);
    }
    if !ability_window_card(g, p, g.perm(l).card(), "becomes a creature", None, None)? {
        return Ok(true);
    }
    animate(g, p, l, ml.pw, ml.tg, ml.kws, ml.fly);
    Ok(true)
}

// ------------------------------------------------------------------ sacrifice-to-draw lands and pain lands
/// lands.cycler_land: {1}, {T}, sacrifice: draw a card (used when flooded); mana costs 1 life
fn cycler_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let cost = 1;
    if g.perm(l).tapped || !can_pay_without(g, p, l, cost, "") {
        return Ok(vec![]);
    }
    let pl = g.player(p);
    let lands = pl.lands.len() + pl.hand.iter().filter(|&&c| g.db.get(c).land).count();
    // (a person may use it whenever the cost can be paid)
    if !crate::human::is_human(g, p) && lands < 7 && !(post.is_none() && lands >= 5) {
        return Ok(vec![]);
    }
    let u = if post.is_none() { 1.2 } else { 0.6 };
    Ok(vec![opt(u, format!("{} draw", land_name(g, l)), cycler_go, l.0 as i64)])
}

fn cycler_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, 1, "")? {
        return Ok(false);
    }
    sac_land(g, p, l)?;
    crate::glog!(g, "  {} sacrifices {}: draws a card", g.player(p).name, land_name(g, l));
    if ability_window_card(g, p, g.perm(l).card(), "draw a card", None, None)? {
        draw(g, p, 1, false)?;
    }
    Ok(true)
}

// ------------------------------------------------------------------ channel lands (from hand)
const BOSEIJU: &str = "Boseiju, Who Endures";

/// "target artifact, enchantment, or nonbasic land an opponent controls"
pub fn boseiju_targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    let green = crate::cards::Colors::from_letters("G");
    g.opps(p)
        .flat_map(|q| {
            let x = g.player(q);
            x.perms
                .iter()
                .copied()
                .filter(|&m| {
                    let t = crate::engine::values::ptypes(g, m);
                    t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT)
                })
                .chain(x.lands.iter().copied().filter(|&l| {
                    let t = crate::engine::values::ptypes(g, l); // (its types now: a Lattice, a copy)
                    !g.db.get(g.perm(l).card()).basic || t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT)
                }))
                .collect::<Vec<_>>()
        })
        .filter(|&m| g.perm(m).on_bf && !untargetable(g, m) && !protected_from(g, m, green))
        .collect()
}

/// the generic mana of channel {1}{G}: {1} less for each legendary creature you control
pub fn boseiju_cost(g: &Game, p: PlayerId) -> u32 {
    let legendary = g
        .player(p)
        .perms
        .iter()
        .any(|&m| !g.perm(m).phased && g.is_creature(m) && crate::impls::legends::legendary(g, m));
    u32::from(!legendary)
}

/// the argument of a person's channel: they pick the target
const BOSEIJU_ASK: i64 = i64::MAX;

/// channel {1}{G}: destroy an opponent's artifact, enchantment or nonbasic land (its controller may search for a land
/// with a basic land type). The AI uses it on a valuable artifact or enchantment, else on an opponent's key land
fn boseiju(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if !hand_proper(g, p).contains(&c) || !can_pay(g, p, boseiju_cost(g, p), "G", false) {
        return Ok(vec![]);
    }
    let targets = boseiju_targets(g, p);
    if crate::human::is_human(g, p) {
        if targets.is_empty() {
            return Ok(vec![]);
        }
        let how = crate::hooks::CardUse::Ability;
        return Ok(vec![Opt::uses(0.0, "channel Boseiju".into(), how, boseiju_go, BOSEIJU_ASK)]);
    }
    let lands: Vec<PermId> = g.opps(p).flat_map(|q| g.player(q).lands.clone()).collect();
    let nonland: Vec<PermId> = targets.iter().copied().filter(|m| !lands.contains(m)).collect();
    if let Some(t) = max_by(&nonland, |m| pval(g, m)).filter(|&t| pval(g, t) >= 4.0) {
        return Ok(vec![Opt::uses(
            pval(g, t) - 2.0,
            "channel Boseiju".into(),
            crate::hooks::CardUse::Ability,
            boseiju_go,
            t.0 as i64,
        )]);
    }
    let key: Vec<PermId> = targets
        .into_iter()
        .filter(|&l| lands.contains(&l) && KEY_LANDS.contains(&&*g.db.get(g.perm(l).card()).name))
        .filter(|&l| !indestructible(g, l))
        .collect();
    let Some(t) = max_by(&key, |l| threat(g, p, g.perm(l).owner)) else { return Ok(vec![]) };
    let how = crate::hooks::CardUse::Ability;
    Ok(vec![Opt::uses(2.0, "channel Boseiju".into(), how, boseiju_go, t.0 as i64)])
}

fn boseiju_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    if arg == BOSEIJU_ASK {
        let Some(c) = g.db.id(BOSEIJU) else { return Ok(false) };
        let why = boseiju_person(g, p, c)?;
        return Ok(why.is_none());
    }
    let t = PermId(arg as u32);
    let Some(c) = g.db.id(BOSEIJU) else { return Ok(false) };
    let cost = boseiju_cost(g, p);
    if !hand_proper(g, p).contains(&c) || !boseiju_targets(g, p).contains(&t) || !can_pay(g, p, cost, "G", false) {
        return Ok(false);
    }
    if !pay(g, p, cost, "G", false)?.ok() {
        return Ok(false);
    }
    boseiju_channel(g, p, c, t)?;
    Ok(true)
}

/// a person's channel: the target is theirs to pick
pub(crate) fn boseiju_person(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<String>> {
    if !hand_proper(g, p).contains(&c) {
        return Ok(Some("Can't channel Boseiju: it is not in your hand.".into()));
    }
    if crate::impls::t6_stax::needle_stops(g, BOSEIJU) {
        return Ok(Some("Pithing Needle names Boseiju: its activated abilities can't be activated.".into()));
    }
    let targets = boseiju_targets(g, p);
    if targets.is_empty() {
        return Ok(Some("Boseiju needs an opponent's artifact, enchantment or nonbasic land to target.".into()));
    }
    let cost = boseiju_cost(g, p);
    if let Some(why) = crate::human::mana::cost_problem(g, p, cost, "G") {
        return Ok(Some(format!("Can't channel Boseiju. {why}")));
    }
    let labels: Vec<String> = targets
        .iter()
        .map(|&m| format!("{} ({})", g.perm(m).name, g.player(g.perm(m).owner).name)) // a token has no card
        .collect();
    let prompt = "Boseiju: destroy which artifact, enchantment or nonbasic land?";
    let Some(k) = crate::human::choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else {
        return Ok(None);
    };
    if let Some(why) = crate::human::mana::pay_from_pool(g, p, cost, "G") {
        return Ok(Some(format!("Can't channel Boseiju. {why}")));
    }
    boseiju_channel(g, p, c, targets[k])?;
    Ok(None)
}

/// the cost is paid: discard Boseiju, then the ability on the stack
fn boseiju_channel(g: &mut Game, p: PlayerId, c: CardId, t: PermId) -> Res {
    channel_discard(g, p, c)?; // a discard: one event, before the ability
    crate::glog!(g, "  {} channels Boseiju", g.player(p).name);
    let worth = pval(g, t);
    let what = format!("destroy {}", g.perm(t).name); // a token has no card
    let at = std::cell::Cell::new(t);
    let legal = move |g: &Game, n: PermId| boseiju_targets(g, p).contains(&n);
    ability_run_w(g, p, None, Some(c), &what, Some(worth), crate::engine::stack::aim_cell(&at, legal), 0.0, |g, _| {
        let t = at.get(); // (a response may have changed the target)
        crate::engine::damage::targeted(g, p, &[t], |g| {
            if !boseiju_targets(g, p).contains(&t) {
                return Ok(()); // no longer a legal target: nothing happens, the search included
            }
            if !crate::engine::damage::ward(g, p, t)? {
                return Ok(());
            }
            let q = g.perm(t).owner;
            if g.player(q).lands.contains(&t) {
                crate::impls::fixes::destroy_land(g, q, t)?;
            } else {
                apply_removal(g, Some(p), t, "destroy", None)?;
            }
            // "That player may search their library for a land card with a basic land type"
            crate::engine::zones::search_land(g, q, &|g, c| !g.db.get(c).land_types.is_empty(), false)
        })
    })?;
    Ok(())
}

/// **Brokers Hideout, Riveteers Overlook**: "When this land enters, sacrifice it. When you do, search your library for
/// a basic [two or three types] card, put it onto the battlefield tapped, then shuffle and you gain 1 life."
fn hideout(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    if !has_land(g, p, l) {
        return Ok(());
    }
    let types = match &*g.db.get(g.perm(l).card()).name {
        "Brokers Hideout" => Colors::from_letters("GWU"), // Forest, Plains, Island
        _ => Colors::from_letters("BRG"),                 // Swamp, Mountain, Forest
    };
    sac_land(g, p, l)?;
    crate::engine::zones::search_land_mandatory(
        g,
        p,
        &|g, c| g.db.get(c).basic && g.db.get(c).land_types.intersects(types),
        true,
    )?;
    crate::engine::life::gain(g, p, 1)
}

/// **Ash Barrens**: basic landcycling {1}
fn barrens(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // a person is offered it whatever is in their pool (`barrens_cycle` says when it can't be paid)
    if (!crate::human::is_human(g, p) && !can_pay(g, p, 1, "", false))
        || g.player(p).library.is_empty()
        || crate::impls::t6_stax::needle_stops(g, "Ash Barrens")
        || crate::engine::cast::abilities_locked(g, p)
    {
        return Ok(vec![]);
    }
    let how = crate::hooks::CardUse::Ability;
    let act = Opt::uses(0.0, "Ash Barrens (basic landcycling)".into(), how, barrens_cycle, c.0 as i64);
    if crate::human::is_human(g, p) {
        return Ok(vec![act]);
    }
    // the AI: when its lands miss a colour of the deck, and the land drop is not lost by it (another land in hand, or
    // none left to make this turn)
    let pl = g.player(p);
    let have = pl.lands.iter().fold(Colors::NONE, |a, &l| a.union(crate::engine::chars::land_types(g, l)));
    let missing = "WUBRG".chars().any(|ch| pl.ident.has(ch) && !have.has(ch));
    let another = hand_proper(g, p).iter().any(|&x| x != c && g.db.get(x).land);
    if !missing || (!another && post.is_none()) {
        return Ok(vec![]);
    }
    Ok(vec![Opt { utility: 1.4, ..act }])
}

/// the person's "cast" on an Ash Barrens in hand
pub(crate) fn barrens_person(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<String>> {
    if !barrens_cycle(g, p, i64::from(c.0))? {
        return Ok(Some("Can't basic landcycle Ash Barrens: put {1} in your pool.".into()));
    }
    Ok(None)
}

fn barrens_cycle(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if crate::engine::cast::abilities_locked(g, p)
        || crate::impls::t6_stax::needle_stops(g, "Ash Barrens")
        || !hand_proper(g, p).contains(&c)
        || !can_pay(g, p, 1, "", false)
        || !pay(g, p, 1, "", false)?.ok()
    {
        return Ok(false);
    }
    crate::glog!(g, "  {} basic landcycles Ash Barrens", g.player(p).name);
    crate::engine::zones::discard_cards(g, p, &[c])?;
    ability_run_w(g, p, None, Some(c), "basic landcycling", None, None, 0.0, |g, _| {
        crate::engine::zones::land_to_hand(g, p)
    })?;
    Ok(true)
}

/// **Sanctum of Ugin**: "Whenever you cast a colorless spell with mana value 7 or greater, you may sacrifice this land.
/// If you do, search your library for a colorless creature card, reveal it, put it into your hand, then shuffle."
/// (engine/cast.rs `on_cast`)
pub fn sanctum_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let d = g.db.get(c);
    let x = g.cur_cast.as_ref().filter(|(cast, _, _)| *cast == c).map_or(0, |(_, ctx, _)| ctx.x.max(0) as u32);
    let mv = d.cmc.saturating_add(x.saturating_mul(d.xcount));
    if d.land || !d.colors.is_empty() || mv < 7 {
        return Ok(());
    }
    let sanctums: Vec<PermId> = g
        .player(p)
        .lands
        .iter()
        .copied()
        .filter(|&l| &*g.db.get(g.perm(l).card()).name == "Sanctum of Ugin" && !crate::engine::mana::moon_land(g, l))
        .collect();
    for l in sanctums {
        let found: Vec<CardId> =
            searchable(g, p).into_iter().filter(|&x| g.db.get(x).creature && g.db.get(x).colors.is_empty()).collect();
        // the AI: the creature worth most that it does not hold, when there is one
        let want = if crate::human::is_human(g, p) { None } else { max_by(&found, |x| card_worth(g, p, x, false)) };
        if !crate::human::is_human(g, p) && want.is_none() {
            continue;
        }
        if !has_land(g, p, l)
            || !crate::engine::stack::may_window(g, p, Some(l), "sacrifice it and search for a creature", None)?
        {
            continue;
        }
        sac_land(g, p, l)?;
        if crate::engine::zones::agent_search(g, p, &found, 1, "search for a colourless creature card", false)? {
            continue; // Opposition Agent
        }
        let pick = if crate::human::is_human(g, p) {
            let mut names: Vec<String> = found.iter().map(|&x| g.db.get(x).name.to_string()).collect();
            names.sort();
            names.dedup();
            let prompt = "Sanctum of Ugin: search for which colourless creature card?";
            let k = crate::human::choices::choose(g, p, "search", prompt, &names, Some("find nothing"), None)?;
            k.and_then(|j| found.iter().copied().find(|&x| *g.db.get(x).name == *names[j]))
        } else {
            want
        };
        if let Some(x) = pick
            && crate::engine::zones::take_found(g, p, x)
        {
            g.player_mut(p).hand.push(x);
            crate::glog!(g, "    {} reveals {} and puts it into their hand", g.player(p).name, g.db.get(x).name);
        }
        shuffle_library(g, p);
    }
    Ok(())
}

const SOKENZAN: &str = "Sokenzan, Crucible of Defiance";

/// channel {3}{R} (less per legendary creature): two hasty 1/1 Spirits, when lands are plentiful
fn sokenzan(g: &mut Game, _c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let pl = g.player(p);
    let leg = pl
        .perms
        .iter()
        .filter(|&&m| g.is_creature(m) && g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Leg)))
        .count() as u32;
    let cost = 3u32.saturating_sub(leg);
    let lands = pl.lands.len() + pl.hand.iter().filter(|&&x| g.db.get(x).land).count();
    if post != Some(false) || !can_pay(g, p, cost, "R", false) || lands < 6 {
        return Ok(vec![]);
    }
    Ok(vec![Opt::uses(1.5, "channel Sokenzan".into(), crate::hooks::CardUse::Ability, sokenzan_go, cost as i64)])
}

fn sokenzan_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let cost = arg as u32;
    let Some(c) = g.db.id(SOKENZAN) else { return Ok(false) };
    if !hand_proper(g, p).contains(&c) || !can_pay(g, p, cost, "R", false) {
        return Ok(false);
    }
    if !pay(g, p, cost, "R", false)?.checked() {
        return Ok(false);
    }
    channel_discard(g, p, c)?; // a discard: one event, before the ability
    crate::glog!(g, "  {} channels Sokenzan", g.player(p).name);
    crate::engine::stack::ability_run_w(g, p, None, Some(c), "two 1/1 Spirits", None, None, 0.0, |g, _| {
        let color = Some(Colors::NONE);
        make_tokens(g, p, Tokens { sick: false, color, types: vec!["spirit"], ..Tokens::new(2, 1) }).map(|_| ())
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ land destruction lands
pub const KEY_LANDS: [&str; 16] = [
    "Gaea's Cradle",
    "Cabal Coffers",
    "Urborg, Tomb of Yawgmoth",
    "Ancient Tomb",
    "Urza's Saga",
    "Nykthos, Shrine to Nyx",
    "Serra's Sanctum",
    "Itlimoc, Cradle of the Sun",
    "Tolarian Academy",
    "Dark Depths",
    "Field of the Dead",
    "Mishra's Workshop",
    "Glacial Chasm",
    "Maze of Ith",
    "Kor Haven",
    "Gavony Township",
];

/// lands.best_key_land: the key nonbasic land (KEY_LANDS, or one making two or more mana) of the most threatening
/// opponent
pub fn best_key_land(g: &Game, p: PlayerId) -> Option<(PlayerId, PermId)> {
    let cands: Vec<(PlayerId, PermId)> = g
        .opps(p)
        .flat_map(|q| g.player(q).lands.iter().map(move |&l| (q, l)))
        .filter(|&(_, l)| !BASICS.contains(&land_name(g, l)))
        .collect();
    let key: Vec<(PlayerId, PermId)> = cands
        .into_iter()
        .filter(|&(_, l)| {
            KEY_LANDS.contains(&land_name(g, l)) || g.db.get(g.perm(l).card()).tags.int(Tag::Amt).unwrap_or(1) >= 2
        })
        .collect();
    max_by(&key, |x| threat(g, p, x.0))
}

/// Ghost Quarter: T, sacrifice: destroys a key opposing land (its controller fetches a basic). Tectonic Edge: {1},
/// T, sacrifice: destroys a key nonbasic land of an opponent with four or more lands.
fn ld_land_options(g: &mut Game, l: PermId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let name = land_name(g, l);
    let cost = if name == "Tectonic Edge" { 1 } else { 0 };
    if g.perm(l).tapped || !can_pay_without(g, p, l, cost, "") {
        return Ok(vec![]);
    }
    let Some((q, t)) = best_key_land(g, p) else { return Ok(vec![]) };
    if land_name(g, l) == "Tectonic Edge" && count(g, q) < 4 {
        return Ok(vec![]);
    }
    let label = format!("{} -> {}", land_name(g, l), land_name(g, t));
    Ok(vec![opt(2.5, label, ld_land_go, pack(l.0, t.0))])
}

pub(crate) fn ld_land_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, t) = unpack(arg);
    let (l, t) = (PermId(l), PermId(t));
    let ghost = land_name(g, l) == "Ghost Quarter";
    let cost = if ghost { 0 } else { 1 };
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, cost, "")? {
        return Ok(false);
    }
    let q = g.perm(t).owner;
    if !has_land(g, q, t) {
        return Ok(false);
    }
    sac_land(g, p, l)?;
    let what = format!("destroy {}", land_name(g, t));
    let cd = g.perm(l).card();
    ability_run_w(g, p, None, Some(cd), &what, None, None, 0.0, |g, is_copy| {
        let (mut q, mut t) = (q, t);
        if is_copy && crate::human::is_human(g, p) {
            // "you may choose a new target for the copy" (a person's Rings of Brighthearth / Peter Parker's Camera)
            let now: Vec<(PlayerId, PermId)> =
                g.players.iter().filter(|x| x.alive).flat_map(|x| x.lands.iter().map(move |&y| (x.id, y))).collect();
            let labels: Vec<String> = now
                .iter()
                .map(|&(o, x)| {
                    format!(
                        "{} ({})",
                        land_name(g, x),
                        if o == p { "yours".to_string() } else { g.player(o).name.to_string() }
                    )
                })
                .collect();
            let prompt = "The copy of the land's ability: destroy which land?";
            if let Some(k) =
                crate::human::choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)?
            {
                (q, t) = now[k];
            }
        }
        if !has_land(g, q, t) {
            return Ok(());
        }
        destroy_land(g, q, t)?;
        if ghost {
            land_ramp(g, q, 1, true)?;
        }
        Ok(())
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ mana and value lands
/// enters tapped without another land early; {1}{B}{B}, {T}: draw a card, then lose life equal to the cards in
/// hand (at the end of an opponent's turn, when life allows)
fn locthwain(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.perm(l).tapped || !can_pay_without(g, p, l, 1, "BB") {
        return Ok(vec![]);
    }
    if g.player(p).life - (g.player(p).hand.len() as i32 + 1) < 15 {
        return Ok(vec![]);
    }
    Ok(vec![opt(1.5, "Castle Locthwain".into(), locthwain_go, l.0 as i64)])
}

pub(crate) fn locthwain_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, 1, "BB")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} uses Castle Locthwain", g.player(p).name);
    // on the stack as an ability, so a person's Rings of Brighthearth copy it (each copy draws and loses life too)
    let cd = g.perm(l).card();
    crate::engine::stack::ability_run(g, p, None, Some(cd), "draw a card", None, None, |g| {
        draw(g, p, 1, false)?;
        let n = g.player(p).hand.len() as i32;
        lose_life(g, p, n, Some(p), "other", None)
    })?;
    Ok(true)
}

/// creatures you control can attack: untapped, not summoning sick, able to attack
fn ready_attackers(g: &Game, p: PlayerId) -> usize {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.sick && !x.tapped && !x.noatk
        })
        .count()
}

/// {1}{R}{R},{T}: creatures you control get +1/+0 until end of turn (before an attack with four or more)
fn embereth(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || g.perm(l).tapped || !can_pay_without(g, p, l, 1, "RR") {
        return Ok(vec![]);
    }
    let ready = ready_attackers(g, p);
    if ready < 4 {
        return Ok(vec![]);
    }
    Ok(vec![opt(0.5 + 0.35 * ready as f64, "Castle Embereth".into(), embereth_go, l.0 as i64)])
}

fn embereth_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, 1, "RR")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} uses Castle Embereth", g.player(p).name);
    if ability_window_card(g, p, g.perm(l).card(), "creatures get +1/+0", None, None)? {
        for m in g.player(p).perms.clone() {
            if g.is_creature(m) {
                g.perm_mut(m).eot_pt.0 += 1;
            }
        }
    }
    Ok(true)
}

/// {3},{T}, pay life equal to the colors in your commander's identity: draw a card (at the end of an opponent's
/// turn)
fn war_room(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let n = g.player(p).ident.count() as i32;
    if post.is_some() || g.perm(l).tapped || !can_pay_without(g, p, l, 3, "") || g.player(p).life - n < 12 {
        return Ok(vec![]);
    }
    Ok(vec![opt(1.3, "War Room".into(), war_room_go, l.0 as i64)])
}

pub(crate) fn war_room_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    let n = g.player(p).ident.count() as i32;
    // (life can't be paid beyond what there is, CR 119.4)
    if !has_land(g, p, l) || g.perm(l).tapped || !crate::engine::mana::can_pay_life(g, p, n) {
        return Ok(false);
    }
    if !pay_without(g, p, l, 3, "")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    lose_life(g, p, n, Some(p), "other", None)?;
    crate::glog!(g, "  {} uses War Room", g.player(p).name);
    let cd = g.perm(l).card();
    crate::engine::stack::ability_run(g, p, None, Some(cd), "draw a card", None, None, |g| draw(g, p, 1, false))?;
    Ok(true)
}

/// Karn's Bastion (Full): {4},{T}: proliferate (at end of turn, when it helps; in your main phase for a lore counter
/// on Summon: Bahamut, a Saga whose CI.SAGA rule wants one)
fn bastion(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let saga: i32 = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            x.data.get(DataKey::Lore).is_some()
                && !x.phased
                && x.cd.and_then(|c| g.registry.get(c)).and_then(|i| i.saga).is_some_and(|s| (s.0)(g, p, m))
        })
        .count() as i32
        * 2;
    if (post.is_some() && saga == 0) || g.perm(l).tapped || !can_pay_without(g, p, l, 4, "") {
        return Ok(vec![]);
    }
    let mine =
        g.player(p).perms.iter().filter(|&&m| g.perm(m).plus > 0 || g.perm(m).loyalty.is_some_and(|x| x != 0)).count();
    let theirs = g.opps(p).flat_map(|q| g.player(q).perms.iter()).filter(|&&m| g.perm(m).plus > 0).count();
    let worth = mine as i32 - theirs as i32 + saga;
    if worth < 2 {
        return Ok(vec![]);
    }
    let u = 0.8 + 0.3 * worth as f64 + if saga != 0 { 2.0 } else { 0.0 }; // a chapter: a destroy, two cards
    Ok(vec![opt(u, "Karn's Bastion".into(), bastion_go, l.0 as i64)])
}

pub(crate) fn bastion_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, 4, "")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    g.player_mut(p).stat("proliferate_bastion", 1);
    // a person's Rings of Brighthearth copy proliferates again (Rings of Brighthearth copies only a person's ability: the AI's window is unchanged)
    let cd = g.perm(l).card();
    crate::engine::stack::ability_run(g, p, None, Some(cd), "proliferate", None, None, |g| {
        super::common::proliferate(g, p, 1)
    })?;
    Ok(true)
}

/// {1}{U},{T}: the best artifact from the graveyard on top of the library
fn academy_ruins(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.perm(l).tapped || !can_pay_without(g, p, l, 1, "U") {
        return Ok(vec![]);
    }
    let arts: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).types.has(Types::ARTIFACT) && !g.db.get(c).land)
        .collect();
    let Some(c) = first_max(&arts, |c| (card_worth(g, p, c, false), g.db.get(c).cmc)) else { return Ok(vec![]) };
    if card_worth(g, p, c, false) < 40.0 {
        return Ok(vec![]);
    }
    Ok(vec![opt(1.5, "Academy Ruins".into(), ruins_go, pack(l.0, c.0 as u32))])
}

fn ruins_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, c) = unpack(arg);
    let (l, c) = (PermId(l), CardId(c as u16));
    if !has_land(g, p, l) || g.perm(l).tapped || !g.player(p).gy.contains(&c) || !pay_without(g, p, l, 1, "U")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} puts {} on top with Academy Ruins", g.player(p).name, name_of(g, c));
    let what = format!("{} on top", name_of(g, c));
    if ability_window_card(g, p, g.perm(l).card(), &what, None, None)? && remove_first(&mut g.player_mut(p).gy, c) {
        g.player_mut(p).library.push(c);
    }
    Ok(true)
}

/// {1}{W},{T}: prevents the combat damage of the biggest unblocked attacker (4+ power): it leaves the attack
fn kor_haven(g: &mut Game, l: PermId, d: PlayerId, p: PlayerId, atk: &mut Vec<PermId>, assign: &mut Assign) -> Res {
    if crate::human::is_human(g, d) {
        return Ok(()); // a person uses it at their own priority in the declare blockers step (`human::defense`)
    }
    let unb: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&a| !assign.iter().any(|x| x.0 == a) && g.perm(a).on_bf && g.perm(a).owner == p)
        .collect();
    if g.perm(l).tapped || !can_pay_without(g, d, l, 1, "W") {
        return Ok(());
    }
    let Some(a) = max_by(&unb, |m| epow(g, m) as f64) else { return Ok(()) };
    if epow(g, a) < 4 || !pay_without(g, d, l, 1, "W")? {
        return Ok(());
    }
    g.perm_mut(l).tapped = true;
    if let Some(i) = atk.iter().position(|&x| x == a) {
        atk.remove(i);
    }
    crate::glog!(g, "    {} uses Kor Haven on {}", g.player(d).name, g.perm(a).name);
    Ok(())
}

/// {2}{W}{B},{T}: deathtouch and lifelink for the team before an attack with three or more
fn vault(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || g.perm(l).tapped || !can_pay_without(g, p, l, 2, "WB") {
        return Ok(vec![]);
    }
    let ready = ready_attackers(g, p);
    if ready < 3 {
        return Ok(vec![]);
    }
    Ok(vec![opt(0.3 * ready as f64, "Vault of the Archangel".into(), vault_go, l.0 as i64)])
}

fn vault_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !has_land(g, p, l) || g.perm(l).tapped || !pay_without(g, p, l, 2, "WB")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} uses Vault of the Archangel", g.player(p).name);
    if ability_window_card(g, p, g.perm(l).card(), "deathtouch and lifelink", None, None)? {
        for m in g.player(p).perms.clone() {
            if g.is_creature(m) {
                let kw = &mut g.perm_mut(m).eot_kw;
                for k in ["deathtouch", "lifelink"] {
                    if !kw.contains(&k) {
                        kw.push(k);
                    }
                }
            }
        }
    }
    Ok(true)
}

/// taps for {G}; {T}: a 1/1 attacker gets +1/+2 when the mana is not needed
fn pendelhaven(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || g.perm(l).tapped {
        return Ok(vec![]);
    }
    let one = g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        g.is_creature(m) && epow(g, m) == 1 && etgh(g, m) == 1 && !x.sick && !x.tapped
    });
    let Some(m) = one else { return Ok(vec![]) };
    if total_mana(g, p, false) >= 6 {
        return Ok(vec![]);
    }
    Ok(vec![opt(0.4, "Pendelhaven".into(), pendelhaven_go, pack(l.0, m.0))])
}

fn pendelhaven_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, m) = unpack(arg);
    let (l, m) = (PermId(l), PermId(m));
    if !has_land(g, p, l) || g.perm(l).tapped {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    let mut m = m;
    if ability_window_card(
        g,
        p,
        g.perm(l).card(),
        "+1/+2",
        None,
        crate::engine::stack::aim(&mut m, move |g: &Game, n| {
            g.is_creature(n) // "target 1/1 creature": anyone's
                && crate::engine::values::epow(g, n) == 1
                && crate::engine::values::etgh(g, n) == 1
        }),
    )? && g.perm(m).on_bf
    {
        let x = g.perm_mut(m);
        x.eot_pt.0 += 1;
        x.eot_pt.1 += 2;
    }
    Ok(true)
}

/// green creatures of p's that entered this turn (summoning sick)
fn oran_new(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && g.perm(m).sick && g.perm(m).cd.is_some_and(|c| g.db.get(c).colors.has('G')))
        .collect()
}

/// enters tapped; {T}: +1/+1 counters on green creatures that entered this turn (end of your main phase)
fn oran_rief(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(true) || g.perm(l).tapped {
        return Ok(vec![]);
    }
    let new = oran_new(g, p);
    if new.len() < 2 {
        return Ok(vec![]);
    }
    Ok(vec![opt(0.4 * new.len() as f64, "Oran-Rief".into(), oran_go, l.0 as i64)])
}

fn oran_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    let new = oran_new(g, p); // the creatures the option saw (nothing happened in between)
    if !has_land(g, p, l) || g.perm(l).tapped {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    if ability_window_card(g, p, g.perm(l).card(), "+1/+1 counters", None, None)? {
        for m in new {
            if g.perm(m).on_bf && g.perm(m).owner == p {
                repl::put_plus(g, m, 1);
            }
        }
    }
    Ok(true)
}

/// Yavimaya Hollow: {G},{T}: regenerates a valuable creature that would be destroyed
fn hollow(g: &mut Game, l: PermId, p: PlayerId, m: PermId) -> Res<bool> {
    if g.perm(l).tapped || pval(g, m) < 4.0 || !can_pay_without(g, p, l, 0, "G") {
        return Ok(false);
    }
    if !pay_without(g, p, l, 0, "G")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::engine::zones::regenerated(g, m);
    crate::glog!(g, "    {} regenerates {} with Yavimaya Hollow", g.player(p).name, g.perm(m).name);
    Ok(true)
}

/// lands.try_regenerate: a land that regenerates (Yavimaya Hollow, the one land with a 'regenerate' hook) saves m
/// from destruction
pub fn try_regenerate(g: &mut Game, m: PermId) -> Res<bool> {
    let p = g.perm(m).owner;
    for l in g.player(p).lands.clone() {
        if land_name(g, l) == "Yavimaya Hollow" && hollow(g, l, p, m)? {
            return Ok(true);
        }
    }
    Ok(false)
}

// ------------------------------------------------------------------ enter-the-battlefield lands
/// enters tapped; the best creature card from the graveyard on top of the library
fn mortuary(g: &mut Game, p: PlayerId, _l: PermId) -> Res {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    if let Some(c) = first_max(&cs, |c| (g.db.get(c).bomb, card_worth(g, p, c, false))) {
        remove_first(&mut g.player_mut(p).gy, c);
        g.player_mut(p).library.push(c);
        crate::glog!(g, "    Mortuary Mire puts {} on top", name_of(g, c));
    }
    Ok(())
}

fn is_island(g: &Game, l: PermId) -> bool {
    crate::engine::chars::land_types(g, l).has('U') // layer 4: Leyline of the Guildpact
}

/// enters untapped with three other Islands, then puts the best instant or sorcery from the graveyard on top
fn sanctuary(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    let islands = controlled(g, p).filter(|&x| x != l && is_island(g, x)).count();
    if islands >= 3 {
        g.perm_mut(l).tapped = false; // enters untapped: a replacement
    }
    // "When this land enters, if you control three or more other Islands, you may put target instant or sorcery card
    // from your graveyard on top of your library": a triggered ability
    for _ in 0..crate::engine::hooks::enters_trigger_times(g, p, Some(l), Some(l)) {
        if islands < 3 {
            break;
        }
        let cs: Vec<CardId> =
            g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).instant || g.db.get(c).sorcery).collect();
        let pick = if crate::human::is_human(g, p) {
            let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            if labels.is_empty() {
                None
            } else {
                crate::human::choices::choose(
                    g,
                    p,
                    "choose",
                    "Mystic Sanctuary: put an instant or sorcery card from your graveyard on top of your library?",
                    &labels,
                    Some("no"),
                    None,
                )?
                .map(|k| cs[k])
            }
        } else {
            max_by(&cs, |c| card_worth(g, p, c, false))
        };
        if let Some(c) = pick {
            remove_first(&mut g.player_mut(p).gy, c);
            g.player_mut(p).library.push(c);
            crate::glog!(g, "    Mystic Sanctuary puts {} on top", name_of(g, c));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Vivid lands: two charge counters for any colour
const VIVID: [(&str, char); 5] =
    [("Vivid Creek", 'U'), ("Vivid Grove", 'G'), ("Vivid Marsh", 'B'), ("Vivid Meadow", 'W'), ("Vivid Crag", 'R')];

fn vivid_color(g: &Game, l: PermId) -> char {
    let n = land_name(g, l);
    VIVID.iter().find(|x| x.0 == n).map_or('C', |x| x.1)
}

/// enters with two (however it entered)
fn vivid_charge(g: &Game, l: PermId) -> i64 {
    g.perm(l).data.get(DataKey::Charge).map_or(2, Val::int)
}

/// {T}: its own colour, or (with a charge counter left) any colour in p's identity
fn vivid_cols(g: &Game, _p: PlayerId, l: PermId) -> Colors {
    let own = Colors::from_letters(&vivid_color(g, l).to_string());
    if vivid_charge(g, l) != 0 { Colors::ALL } else { own }
}

/// a colour other than its own used a charge counter
fn vivid_tap(g: &mut Game, _p: PlayerId, l: PermId, _n: u32) -> Res {
    let own = vivid_color(g, l);
    if "WUBRG".chars().any(|x| x != own && g.tap_cols.has(x)) {
        let n = (vivid_charge(g, l) - 1).max(0);
        g.perm_mut(l).data.set(DataKey::Charge, Val::Int(n));
    }
    Ok(())
}

// ------------------------------------------------------------------ hideaway: Mosswort Bridge
/// hideaway 4: keeps the best spell (a creature by mana value, else by worth)
fn mosswort(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    let n = 4.min(g.player(p).library.len());
    let mut top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
    if top.is_empty() {
        return Ok(());
    }
    let c = first_max(&top, |c| {
        let d = g.db.get(c);
        (!d.land, if d.creature { d.cmc as f64 } else { card_worth(g, p, c, false) / 20.0 })
    })
    .unwrap();
    remove_first(&mut top, c);
    g.player_mut(p).library.splice(0..0, top);
    hide_card(g, l, c);
    crate::glog!(g, "    Mosswort Bridge hides a card");
    Ok(())
}

/// Cards linked to all instances of this land's hideaway ability, retaining the existing singleton representation.
pub(super) fn hidden(g: &Game, l: PermId) -> Vec<CardId> {
    match g.perm(l).data.get(DataKey::Hidden) {
        Some(Val::Card(c)) => vec![*c],
        Some(Val::List(xs)) => xs.iter().filter_map(|v| if let Val::Card(c) = v { Some(*c) } else { None }).collect(),
        _ => vec![],
    }
}

pub(super) fn hide_card(g: &mut Game, l: PermId, c: CardId) {
    let mut cards = hidden(g, l);
    cards.push(c);
    set_hidden(g, l, cards);
}

pub(super) fn take_hidden(g: &mut Game, l: PermId, c: CardId) {
    let mut cards = hidden(g, l);
    remove_first(&mut cards, c);
    set_hidden(g, l, cards);
}

fn set_hidden(g: &mut Game, l: PermId, cards: Vec<CardId>) {
    let v = match cards.as_slice() {
        [] => Val::None,
        [c] => Val::Card(*c),
        _ => Val::List(cards.into_iter().map(Val::Card).collect()),
    };
    g.perm_mut(l).data.set(DataKey::Hidden, v);
}

/// {G},{T}: casts the hidden card free with 10 power on board
fn mosswort_play(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.perm(l).tapped || !can_pay_without(g, p, l, 0, "G") {
        return Ok(vec![]);
    }
    let power: i32 = g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).map(|&m| epow(g, m)).ssum();
    if power < 10 {
        return Ok(vec![]);
    }
    Ok(hidden(g, l)
        .into_iter()
        .map(|c| {
            let label = format!("Mosswort Bridge ({})", name_of(g, c));
            opt(1.0 + g.db.get(c).cmc as f64 / 3.0, label, mosswort_go, pack(l.0, c.0 as u32))
        })
        .collect())
}

fn mosswort_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, c) = unpack(arg);
    let (l, c) = (PermId(l), CardId(c as u16));
    if !hidden(g, l).contains(&c) {
        return Ok(false);
    }
    if !has_land(g, p, l)
        || g.perm(l).tapped
        || (!g.db.get(c).land
            && (!crate::engine::cast::castable(g, p, c, "exile") || crate::engine::cast::ai_wastes_free_cast(g, p, c)))
    {
        return Ok(false);
    }
    // a spell that would not be cast stays hidden, and nothing is paid
    let mut asked = crate::state::Ctx::default();
    if !g.db.get(c).land && !crate::engine::cast::will_cast(g, p, c, "lib", "exile", &mut asked)? {
        return Ok(false);
    }
    if !pay_without(g, p, l, 0, "G")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    let what = format!("play {}", name_of(g, c));
    if !ability_window_card(g, p, g.perm(l).card(), &what, None, None)? {
        return Ok(true); // the ability was countered: the card stays hidden
    }
    if g.db.get(c).land {
        take_hidden(g, l, c);
        play_land_card_free(g, p, c)?;
    } else {
        // asked again as the ability resolves: not cast then, it stays hidden
        let _ = crate::engine::cast::cast_held(g, p, c, "exile", "exile", asked, |h| {
            // a cost increase is still paid (CR 601.2f, 118.9d)
            if !crate::engine::cast::pay_free_resolving(h, p, c, "exile")?.ok() {
                return Ok(false);
            }
            take_hidden(h, l, c);
            Ok(true)
        })?;
    }
    Ok(true)
}

/// lands.play_land_card_free: a hideaway land's card that is a land is played
pub fn play_land_card_free(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    crate::engine::turn::play_land_card(g, p, c, "plays")
}

// ------------------------------------------------------------------ Emeria, the Sky Ruin
/// enters tapped; with seven Plains, each upkeep returns the best creature card from the graveyard
fn emeria(g: &mut Game, _l: PermId, p: PlayerId) -> Res {
    let plains = controlled(g, p)
        .filter(|&x| {
            let d = g.db.get(g.perm(x).card());
            &*d.name == "Plains" || d.has_subtype("plains")
        })
        .count();
    if plains < 7 {
        return Ok(());
    }
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    if let Some(c) = first_max(&cs, |c| (g.db.get(c).bomb, card_worth(g, p, c, false))) {
        remove_first(&mut g.player_mut(p).gy, c);
        enter(g, p, c, Enter::default())?;
        crate::glog!(g, "    Emeria returns {}", name_of(g, c));
    }
    Ok(())
}

// ------------------------------------------------------------------ Tolaria West: transmute
/// enters tapped; transmute {1}{U}{U}: discard it to tutor a card with mana value 0 (a combo artifact or a key land)
fn tolaria(g: &mut Game, _c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !can_pay(g, p, 1, "UU", false) {
        return Ok(vec![]);
    }
    if crate::human::is_human(g, p) {
        let how = crate::hooks::CardUse::SorceryAbility;
        return Ok(vec![Opt::uses(1.0, "transmute Tolaria West".into(), how, tolaria_go, 0)]);
    }
    let wish = crate::ai::plans::wish_list(g, p);
    let zero: Vec<CardId> = searchable(g, p).into_iter().filter(|&x| g.db.get(x).cmc == 0).collect();
    if zero.is_empty() {
        return Ok(vec![]);
    }
    let t = match zero.iter().copied().find(|x| wish.contains(x)) {
        Some(t) => t,
        None => first_max(&zero, |x| (KEY_LANDS.contains(&name_of(g, x)), card_worth(g, p, x, false))).unwrap(),
    };
    let in_wish = wish.contains(&t);
    if !in_wish && !(g.db.get(t).land && KEY_LANDS.contains(&name_of(g, t))) && card_worth(g, p, t, false) < 45.0 {
        return Ok(vec![]);
    }
    let label = format!("transmute Tolaria West ({})", name_of(g, t));
    Ok(vec![Opt::uses(
        if in_wish { 2.5 } else { 1.5 },
        label,
        crate::hooks::CardUse::SorceryAbility,
        tolaria_go,
        t.0 as i64,
    )])
}

fn tolaria_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let t = CardId(arg as u16);
    let Some(c) = g.db.id("Tolaria West") else { return Ok(false) };
    let person = crate::human::is_human(g, p);
    let listed = person || g.player(p).library.contains(&t);
    if !g.player(p).hand.contains(&c) || !listed || !can_pay(g, p, 1, "UU", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "UU", false)?.checked() {
        return Ok(false);
    }
    crate::engine::zones::discard_cards(g, p, &[c])?; // the discard is a cost
    crate::glog!(g, "  {} transmutes Tolaria West", g.player(p).name);
    let imp = super::t6_blue::transmute_imp(g, p);
    crate::engine::stack::ability_run(g, p, None, Some(c), "transmute", imp, None, |g| {
        if person {
            // (a person chooses as the ability resolves: no card was named)
            crate::impls::t1::tutor_named(g, p, &|g, x| g.db.get(x).cmc == 0, 1, "hand", "Tolaria West")?;
            return Ok(());
        }
        let it = |_: &Game, x: CardId| x == t;
        let got =
            crate::engine::zones::search_cards(g, p, 1, "Tolaria West: transmute", &it, &mut |_, cs| cs.to_vec())?;
        for t in got {
            g.player_mut(p).hand.push(t);
            crate::glog!(g, "    {} finds {}", g.player(p).name, name_of(g, t));
        }
        Ok(())
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Dakmor Salvage: dredge 2
/// lands.dakmor_dredge: enters tapped; dredge 2 instead of drawing when out of lands in hand
pub fn dakmor_dredge(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = g.player(p).gy.iter().copied().find(|&x| name_of(g, x) == "Dakmor Salvage") else {
        return Ok(false);
    };
    let pl = g.player(p);
    // (dredging mills two: it needs two cards; the margin of play is kept only where an empty library loses)
    let short = pl.library.len() < 2 || pl.library.len() < 25 && crate::ai::guards::library_reserve(g, p) > 0;
    if short || g.sizing || pl.hand.iter().filter(|&&x| g.db.get(x).land).count() >= 1 {
        return Ok(false);
    }
    mill(g, p, 2)?;
    remove_first(&mut g.player_mut(p).gy, c);
    g.player_mut(p).hand.push(c);
    crate::glog!(g, "  {} dredges Dakmor Salvage", g.player(p).name);
    Ok(true)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let land_opts: [(&str, LandOptionsFn); 20] = [
        ("Mutavault", manland_options),
        ("Blinkmoth Nexus", manland_options), // --- Tiers 4/5 (winota)
        ("Hissing Quagmire", manland_options),
        ("Needle Spires", manland_options),
        ("Raging Ravine", manland_options),
        ("Hive of the Eye Tyrant", manland_options),
        ("Horizon Canopy", cycler_options),
        ("Silent Clearing", cycler_options),
        ("Sunbaked Canyon", cycler_options),
        ("Waterlogged Grove", cycler_options),
        ("Fiery Islet", cycler_options),
        ("Ghost Quarter", ld_land_options),
        ("Tectonic Edge", ld_land_options),
        ("Castle Locthwain", locthwain),
        ("Castle Embereth", embereth),
        ("War Room", war_room),
        ("Karn's Bastion", bastion),
        ("Academy Ruins", academy_ruins),
        ("Vault of the Archangel", vault),
        ("Pendelhaven", pendelhaven),
    ];
    for (name, f) in land_opts {
        r.card(db, name)?.land_options = Some(f);
    }
    r.card(db, "Oran-Rief, the Vastwood")?.land_options = Some(oran_rief);
    r.card(db, "Mosswort Bridge")?.land_options = Some(mosswort_play);
    r.card(db, BOSEIJU)?.hand_options = Some(boseiju);
    r.card(db, "Ash Barrens")?.hand_options = Some(barrens);
    r.card(db, JIDOOR)?.hand_options = Some(overture_options);
    r.card(db, "Overture")?.resolve = Some(overture_resolve);
    for name in ["Brokers Hideout", "Riveteers Overlook"] {
        let c = r.card(db, name)?;
        c.land_etb = Some(hideout);
        *c = c.enter_trigger(Event::LandEtb); // "When this land enters, sacrifice it"
    }
    r.card(db, SOKENZAN)?.hand_options = Some(sokenzan);
    r.card(db, "Tolaria West")?.hand_options = Some(tolaria);
    r.card(db, "Kor Haven")?.land_defend = Some(kor_haven);
    let c = r.card(db, "Mortuary Mire")?;
    c.land_etb = Some(mortuary);
    *c = c.enter_trigger(Event::LandEtb); // "When this land enters, you may put target creature card on top"
    r.card(db, "Mystic Sanctuary")?.land_etb = Some(sanctuary); // mixed: untapped is a replacement, the return a trigger
    let c = r.card(db, "Mosswort Bridge")?;
    c.land_etb = Some(mosswort);
    *c = c.enter_trigger(Event::LandEtb); // Hideaway 4: "When this land enters"
    r.card(db, "Emeria, the Sky Ruin")?.land_upkeep = Some(emeria);
    for (name, _) in VIVID {
        if db.id(name).is_none() {
            continue; // Python defines all five; the export has only those in a decklist
        }
        let imp = r.card(db, name)?;
        imp.land_cols = Some(vivid_cols);
        imp.on_tap_land = Some(vivid_tap);
    }
    register_audit2(r, db)?;
    Ok(())
}

// ------------------------------------------------------------------ land audit 2: lands that made mana for free
/// **Spire of Industry**: {T}: Add {C}. {T}, Pay 1 life: any colour, only if you control an artifact (the life is the
/// `pain` tag's). Without an artifact it makes colourless only
fn spire_cols(g: &Game, p: PlayerId, _l: PermId) -> Colors {
    if crate::engine::values::artifact_count(g, p) > 0 { Colors::ALL } else { Colors::NONE }
}

/// **Exotic Orchard**: {T}: one mana of any colour that a land an opponent controls could produce. Opponents'
/// Exotic Orchards are left out (two of them with nothing else make no colour)
fn orchard_cols(g: &Game, p: PlayerId, _l: PermId) -> Colors {
    let mut cols = Colors::NONE;
    for q in g.opps(p) {
        for x in controlled(g, q) {
            let d = g.db.get(g.perm(x).card());
            if &*d.name == "Exotic Orchard" {
                continue;
            }
            cols = cols.union(crate::engine::mana::land_colors_could(g, q, x));
        }
    }
    cols
}

// Three questions about a land that takes life, asked apart. May the life be paid at all (`can_pay_life`: CR 119.4,
// and a total that can't change pays nothing)? Is it a cost or damage (damage can be prevented, and is dealt whatever
// the total may do)? Would it lose p the game (`can't lose`, Phyrexian Unlife, Angel's Grace, Serra's emblem)?

/// does AI seat p weigh the loss at all? A person decides for themselves, on the turn p tries to win the life may be the
/// win, and a player who can't lose loses nothing by it (a permanent that says so: Platinum Angel; a shelter that ends
/// with the turn leaves the loss to the next state-based check after it, so it does not count for a payment)
pub(crate) fn guards_life(g: &Game, p: PlayerId) -> bool {
    !crate::human::is_human(g, p) && g.t6_going != Some(p) && !crate::impls::t0_giada::cant_lose(g, p)
}

/// more life than `n` damage or payment can cost through four doublers: nothing about the board is asked above it, since
/// these are asked every time a land's mana is counted
fn out_of_reach(g: &Game, p: PlayerId, n: i32) -> bool {
    g.player(p).life > n.saturating_mul(16)
}

/// would paying `n` life lose AI seat p the game? A payment is not damage: nothing prevents it
fn payment_loses(g: &Game, p: PlayerId, n: i32) -> bool {
    !out_of_reach(g, p, n)
        && guards_life(g, p)
        && !crate::impls::tymna_cards::unlife(g, p)
        && g.player(p).life <= crate::impls::t45_edgar::bloodletter(g, p, n)
}

/// may p pay `n` life as the cost of a land (its mana, a fetch, entering untapped)? A person may pay their last
pub(crate) fn may_pay(g: &Game, p: PlayerId, n: i32) -> bool {
    crate::engine::mana::can_pay_life(g, p, n) && !payment_loses(g, p, n)
}

pub fn register_audit2(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Spire of Industry")?.land_cols = Some(spire_cols);
    r.card(db, "Exotic Orchard")?.land_cols = Some(orchard_cols);
    Ok(())
}

// ================================================================== Jidoor, Aristocratic Capital // Overture
const JIDOOR: &str = "Jidoor, Aristocratic Capital // Overture";

fn overture_ok(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    // (a card already on its adventure waits in exile: the mark)
    pl.hand.contains(&c)
        && !pl.impulse_long.iter().any(|x| x.0 == c)
        && g.db.id("Overture").is_some_and(|spell| {
            crate::engine::cast::castable(g, p, spell, "hand") && {
                let cost = crate::engine::mana::cost_of(g, p, spell);
                crate::engine::mana::can_pay_price(g, p, spell, &cost, false)
            }
        })
        && g.opps(p).next().is_some()
}

/// Overture, the adventure ({4}{U}{U}, sorcery): the AI casts it while an opponent has a library worth halving
fn overture_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) && post != Some(true) || g.active != Some(p) || !overture_ok(g, p, c) {
        return Ok(vec![]);
    }
    if g.opps(p).all(|q| g.player(q).library.len() < 2) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.5,
        label: "Overture (adventure): an opponent mills half their library".into(),
        act: Some(Action::Plan { f: overture_go, arg: c.0 as i64 }),
    }])
}

/// Target opponent mills half their library, rounded down. The card is then exiled and may be played later as the land
/// (it waits in the hand, marked in `impulse_long`, which never runs out); countered, it goes to the graveyard.
fn overture_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !overture_ok(g, p, c) {
        return Ok(false);
    }
    let opps = crate::engine::values::target_opponents(g, p, g.db.get(c).colors);
    if opps.is_empty() {
        return Ok(false);
    }
    let q = if crate::human::is_human(g, p) {
        crate::human::cards::pick_player(g, p, "target", "Overture: which opponent mills half their library?", &opps)?
    } else {
        opps.iter().copied().fold(
            opps[0],
            |a, b| {
                if g.player(b).library.len() > g.player(a).library.len() { b } else { a }
            },
        )
    };
    let spell = g.db.id("Overture").unwrap();
    let cost = crate::engine::mana::cost_of(g, p, spell);
    if !crate::engine::mana::pay_price(g, p, spell, &cost, false)?.ok() {
        return Ok(false);
    }
    if let Some(i) = g.player(p).hand.iter().position(|&x| x == c) {
        g.player_mut(p).hand.remove(i);
    }
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    crate::glog!(g, "  {} casts Overture (the adventure of Jidoor)", g.player(p).name);
    let ctx = Ctx { face: Some(q), ..Default::default() };
    // countered, the card goes where the sorcery face's counter sends it
    let pending = crate::engine::stack::cast_begin(g, p, spell, "hand", ctx, 2.0, vec![(q, 1.5)])?.of(c);
    let Some((who, ctx)) = crate::engine::stack::cast_finish(g, p, pending)? else { return Ok(true) };
    if who != p {
        // taken (Commandeer): it resolves for its new controller, and the card goes to its owner's graveyard
        crate::engine::cast::resolve(g, who, spell, &ctx, crate::sym::intern("copy"))?;
        crate::engine::zones::put_in_gy(g, p, c);
        crate::engine::stack::flush_gy_shuffles(g)?;
        return Ok(true);
    }
    let q = ctx.face.unwrap_or(q);
    // "target opponent", still one as it resolves (CR 608.2b): with no legal target it does not resolve, so the card
    // goes to the graveyard and not on its adventure
    let colors = g.db.get(spell).colors;
    if !crate::engine::values::target_opponents(g, p, colors).contains(&q) {
        crate::glog!(g, "    Overture fizzles (its target is gone or no longer legal)");
        crate::engine::zones::put_in_gy(g, p, c);
        crate::engine::stack::flush_gy_shuffles(g)?;
        return Ok(true);
    }
    overture_resolve(g, p, spell, &ctx)?;
    let pl = g.player_mut(p);
    pl.hand.push(c);
    pl.impulse_long.push((c, u32::MAX));
    Ok(true)
}

fn overture_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let q = ctx.face.or_else(|| g.opps(p).max_by_key(|&q| g.player(q).library.len()));
    if let Some(q) = q.filter(|&q| g.player(q).alive && q != p) {
        let n = g.player(q).library.len() / 2;
        mill(g, q, n)?;
    }
    Ok("gy")
}
