//! Python's `cards/impl/partials.py`: the abilities the audit listed as missing, implemented from their rules text
//! (the Tier 1 and Sauron cards for M5, the rest in phase 6: `register_phase6`).

use super::common;
use crate::cardcode;
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::{cast_card, castable, casts_this_turn};
use crate::engine::hooks::fire_trigger;
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{
    Source, Unit, can_pay, can_pay_price, can_pay_spell, cost_of, pay, pay_price, total_mana,
};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::cast_window;
use crate::engine::stack::{abilities_answered, ability_window, stack_window, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::tutors::shuffle_only;
use crate::engine::values::{epow, etgh, has_type, once_per_turn, pval, threat, untargetable};
use crate::engine::zones::{
    Enter, Tokens, bounce, die, discard_cards, draw, enter, exile_perm, leave, make_tokens, max_by, min_by,
};
use crate::flow::Res;
use crate::hooks::{Action, Call, CardImpl, Event, Opt, Registry, Sacrificed, Src};
use crate::human::mana::{could_pay, may_pay, may_pay_own_cost};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{Ctx, DataKey, Game, StackItem, StackKind, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ helpers shared by the card modules
/// set a triggered-event slot's "runs at once" bit: Python runs a hook at once when its source has no
/// `trigger_window` (`engine.converted`). A later module replacing an earlier one's hook sets the bit either way.
pub(crate) fn at_once(c: &mut CardImpl, e: Event, yes: bool) {
    let bit = 1u128 << (e as u32);
    if yes {
        c.at_once |= bit;
    } else {
        c.at_once &= !bit;
    }
}

/// as it enters, the card's own size rule goes live (`Game::selfpt`): a state registration, shared by Righteous
/// Valkyrie, Boon of the Spirit Realm and Urza, Lord High Artificer
pub(crate) fn selfpt_as(g: &mut Game, _p: PlayerId, _m: PermId) -> Res {
    g.selfpt = true;
    Ok(())
}

/// common.best_opp_creature: the most valuable targetable creature of p's opponents that passes `pred`
pub(crate) fn best_opp_creature(g: &Game, p: PlayerId, pred: impl Fn(&Game, PermId) -> bool) -> Option<PermId> {
    common::best_opp_creature(g, p, |m| pred(g, m))
}

/// common.best_opp_nonland: the most valuable targetable permanent of p's opponents that passes `pred`
pub(crate) fn best_opp_nonland(g: &Game, p: PlayerId, pred: impl Fn(&Game, PermId) -> bool) -> Option<PermId> {
    common::best_opp_nonland(g, p, |m| pred(g, m))
}

/// common.auras_on: the Auras on m that the card code tracks
pub(crate) fn auras_on(g: &Game, m: PermId) -> Vec<PermId> {
    common::auras_on(g, m)
}

/// the first of xs with the greatest key (Python's `max(xs, key=..)` with a tuple key)
pub(crate) fn first_max<T: Copy, K: PartialOrd>(xs: &[T], key: impl Fn(T) -> K) -> Option<T> {
    let mut best: Option<(T, K)> = None;
    for &x in xs {
        let k = key(x);
        if best.as_ref().is_none_or(|b| k > b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// the first of xs with the least key (Python's `min(xs, key=..)` with a tuple key)
pub(crate) fn first_min<T: Copy, K: PartialOrd>(xs: &[T], key: impl Fn(T) -> K) -> Option<T> {
    let mut best: Option<(T, K)> = None;
    for &x in xs {
        let k = key(x);
        if best.as_ref().is_none_or(|b| k < b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// a permanent's card name ("" for a token)
pub(crate) fn name_of(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &g.db.get(c).name)
}

/// m is a card of type t (Python's `m.cd is not None and t in m.cd.types`)
pub(crate) fn of_type(g: &Game, m: PermId, t: Types) -> bool {
    crate::engine::values::ptypes(g, m).has(t)
}

/// m is on p's battlefield (Python's `m in p.perms`)
pub(crate) fn on(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).on_bf && g.perm(m).owner == p
}

/// a keyword until end of turn (Python's `g.eot_kw.setdefault(id(m), set()).add(kw)`)
pub(crate) fn eot_kw(g: &mut Game, m: PermId, kw: Sym) {
    let x = g.perm_mut(m);
    if !x.eot_kw.contains(&kw) {
        x.eot_kw.push(kw);
    }
}

/// remove card c from a list (Python's `list.remove`: the first copy)
pub(crate) fn remove_card(v: &mut Vec<CardId>, c: CardId) -> bool {
    match v.iter().position(|&x| x == c) {
        Some(i) => {
            v.remove(i);
            true
        }
        None => false,
    }
}

/// two ids in an option's argument
pub(crate) fn pack(a: u32, b: u32) -> i64 {
    a as i64 | (b as i64) << 32
}

pub(crate) fn unpack(x: i64) -> (u32, u32) {
    ((x & 0xffff_ffff) as u32, (x >> 32) as u32)
}

/// engine.ability_window for an ability of a card (from the graveyard, or a permanent's card after it was
/// sacrificed as the cost): Python passes the card as `src`
pub(crate) fn ability_window_card(g: &mut Game, p: PlayerId, cd: CardId, name: &str) -> Res<bool> {
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(true);
    }
    let it = StackItem {
        id: g.stack_pushes + 1,
        controller: p,
        card: Some(cd),
        ctx: Ctx::default(),
        zone: "ability",
        imp: 3.0,
        aff: vec![],
        generic: false,
        kind: StackKind::Ability,
        name: format!("{}: {name}", g.db.get(cd).name),
        passed: vec![],
        countered: false,
        countered_by: None,
    };
    stack_window(g, p, it)
}

pub(crate) fn turn_now(g: &Game) -> Val {
    Val::Stamp(g.turn_stamp())
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

/// the card's own cost, paid (Python's `pay(g, p, *cost_of(p, c))`)
fn pay_cost(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let (gn, pips) = cost_of(g, p, c).parts();
    pay_price(g, p, c, gn, &pips, false)
}

fn can_pay_cost(g: &Game, p: PlayerId, c: CardId) -> bool {
    let (gn, pips) = cost_of(g, p, c).parts();
    can_pay_price(g, p, c, gn, &pips, false)
}

// ======================================================== Brutal Hordechief: you choose how they block
/// {3}{R/W}{R/W}: opponents block as you choose (their creatures block where they die without killing)
fn hordechief_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p
        || post != Some(false)
        || !can_pay(g, p, 3, "RR", false) && !can_pay(g, p, 3, "WW", false) && !can_pay(g, p, 3, "RW", false)
    {
        return Ok(vec![]);
    }
    let ready = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.sick && !x.tapped && !x.noatk
        })
        .count();
    let theirs = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !g.perm(m).tapped)
        .count();
    if ready < 3 || theirs == 0 || g.perm(src).data.get(DataKey::Lure) == Some(&turn_now(g)) {
        return Ok(vec![]);
    }
    // the hybrid pips are chosen as the option is offered
    let pips = HORDECHIEF_PIPS.iter().position(|x| can_pay(g, p, 3, x, false)).unwrap();
    Ok(vec![Opt {
        utility: 0.5 * theirs as f64,
        label: "Brutal Hordechief (choose blocks)".into(),
        act: Some(Action::Ability { src, f: hordechief_go, arg: pips as i64 }),
    }])
}

const HORDECHIEF_PIPS: [&str; 3] = ["RR", "RW", "WW"];

fn hordechief_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let pips = HORDECHIEF_PIPS[arg as usize];
    if !can_pay(g, p, 3, pips, false) {
        return Ok(false);
    }
    if !pay(g, p, 3, pips, false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "opponents block as you choose", None, None)? {
        return Ok(true);
    }
    let now = turn_now(g);
    g.perm_mut(src).data.set(DataKey::Lure, now);
    crate::glog!(g, "  {} activates Brutal Hordechief: opponents block as {} chooses", pname(g, p), pname(g, p));
    Ok(true)
}

/// after the activation, every untapped creature of the defender blocks, assigned where it dies without killing
pub(crate) fn hordechief_blocks(
    g: &mut Game,
    src: Src,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if g.perm(src).owner != p || g.perm(src).data.get(DataKey::Lure) != Some(&turn_now(g)) {
        return Ok(());
    }
    assign.clear();
    let bs: Vec<PermId> = g
        .player(d)
        .perms
        .iter()
        .copied()
        .filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased)
        .collect();
    if crate::human::is_human(g, p) {
        // --- model-gaps-a4: "you choose how those creatures block": the person assigns each blocker
        for b in bs {
            let ok: Vec<PermId> =
                atk.iter().copied().filter(|&a| on(g, p, a) && crate::engine::combat::can_block(g, b, a)).collect();
            if ok.is_empty() {
                continue;
            }
            let labels: Vec<String> =
                ok.iter().map(|&a| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(a))).collect();
            let prompt = format!("Brutal Hordechief: {} blocks which attacker?", g.perm(b).name);
            let k = crate::human::choices::choose_one(g, p, "choose", &prompt, &labels)?;
            assign.push((ok[k], b));
        }
        return Ok(());
    }
    // each attacker's size read once: each reads the whole board, and picking blocks changes none of it
    let sizes: Vec<(PermId, i32, i32)> =
        atk.iter().copied().filter(|&a| on(g, p, a)).map(|a| (a, epow(g, a), etgh(g, a))).collect();
    for b in bs {
        let (bp, bt) = (epow(g, b), etgh(g, b));
        let good: Vec<(PermId, i32)> =
            sizes.iter().filter(|&&(_, ap, at)| ap >= bt && bp < at).map(|&(a, ap, _)| (a, ap)).collect();
        if let Some((a, _)) = max_by(&good, |x| x.1 as f64)
            && !assign.iter().any(|x| x.0 == a)
        {
            assign.push((a, b));
        }
    }
    Ok(())
}

// ======================================================== Chaos Warp: the revealed permanent comes in
/// the target is shuffled away; a revealed permanent card enters for its owner
fn chaos_warp(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    let q = g.perm(t).owner;
    apply_removal(g, Some(p), t, "tuck", Some(c))?;
    if let Some(&top) = g.player(q).library.last() {
        crate::glog!(g, "    {} reveals {}", pname(g, q), g.db.get(top).name);
        let d = g.db.get(top);
        if d.perm && !d.land {
            g.player_mut(q).library.pop();
            enter(g, q, top, Enter::default())?;
        } else if d.land {
            g.player_mut(q).library.pop();
            crate::engine::turn::land_put_in(g, q, top, Default::default())?;
        }
    }
    Ok("gy")
}

// ======================================================== Druid Class level 3
/// level 3 ({4}{G}): a land becomes a creature with power and toughness equal to your lands.
///
/// Bug fix (phase 6): Python's hook replaces t1's level-2 option and offers level 3 only from level 2, so Druid
/// Class never left level 1 (no extra land drop, no level 3). Level 2 ({2}{G}, as t1's) is offered here too.
fn druid3_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let level = g.perm(src).data.get(DataKey::Level).map_or(1, Val::int);
    if g.perm(src).owner != p || post != Some(false) {
        return Ok(vec![]);
    }
    if level < 2 {
        if !can_pay(g, p, 2, "G", false) {
            return Ok(vec![]);
        }
        return Ok(vec![opt_ability(2.0, "Druid Class level 2".into(), src, druid2_go, 0)]);
    }
    if level != 2 || !can_pay(g, p, 4, "G", false) {
        return Ok(vec![]);
    }
    let n = crate::impls::lands::count(g, p);
    if n < 7 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0 + n as f64 / 4.0,
        label: "Druid Class level 3".into(),
        act: Some(Action::Ability { src, f: druid3_go, arg: 0 }),
    }])
}

fn druid3_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 4, "G", false) || g.player(p).lands.is_empty() {
        return Ok(false);
    }
    if !pay(g, p, 4, "G", false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "level 3", None, None)? || !on(g, p, src) || g.player(p).lands.is_empty() {
        return Ok(true);
    }
    g.perm_mut(src).data.set(DataKey::Level, Val::Int(3));
    let lands = g.player(p).lands.clone();
    let l = first_min(&lands, |l| {
        let d = g.db.get(g.perm(l).card());
        (d.tags.str(Tag::C).map_or(0, |s| s.chars().count()), !matches!(&*d.name, "Forest" | "Island"))
    })
    .unwrap();
    crate::engine::turn::remove_land(g, p, l, None); // (parked: the creature stands in for it)
    let n = crate::impls::lands::count(g, p) as i32 + 1;
    let name = intern(&g.db.get(g.perm(l).card()).name);
    let m = g.new_perm(p, None, name, n, n);
    let x = g.perm_mut(m);
    x.sick = false;
    x.ttypes = vec!["land"];
    x.data.set(DataKey::Land, Val::Land(l));
    x.data.set(DataKey::DruidClass, Val::Bool(true));
    x.on_bf = true;
    g.player_mut(p).perms.push(m);
    crate::glog!(g, "  {} levels Druid Class to 3: {} becomes a {}/{} creature", pname(g, p), name, n, n);
    Ok(true)
}

/// the level-3 land creature's size follows your lands
fn druid_size(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if g.perm(src).owner != p {
        return Ok(());
    }
    let n = crate::impls::lands::count(g, p) as i32 + 1;
    for m in g.player(p).perms.clone() {
        if g.perm(m).data.truthy(DataKey::DruidClass) {
            let x = g.perm_mut(m);
            x.pow = n;
            x.tgh = n;
        }
    }
    Ok(())
}

// ======================================================== Eidolon of Countless Battles: bestow
/// partials.eidolon_x: creatures and Auras p controls, and bestowed Eidolons
pub fn eidolon_x(g: &Game, p: PlayerId) -> i32 {
    let ps = &g.player(p).perms;
    let cr = ps.iter().filter(|&&x| g.is_creature(x) && !g.perm(x).phased).count();
    let auras = ps
        .iter()
        .filter(|&&x| !g.perm(x).phased && g.perm(x).cd.is_some_and(|c| g.db.get(c).has_subtype("aura")))
        .count();
    let bestowed: usize = ps.iter().map(|&x| bestowed(g, x).len()).sum();
    (cr + auras + bestowed) as i32
}

/// c, bestowed, resolves as an Aura on `host`; `owner` owns it
pub fn bestow_on(g: &mut Game, host: PermId, c: CardId, owner: PlayerId) {
    let theirs = g.perm(host).owner != owner;
    let data = &mut g.perm_mut(host).data;
    let mut entry = vec![Val::Card(c)];
    if theirs {
        entry.push(Val::Player(owner)); // a taken spell: the card is still its owner's
    }
    match data.get_mut(DataKey::Bestow) {
        Some(Val::List(v)) => v.extend(entry),
        _ => data.set(DataKey::Bestow, Val::List(entry)),
    }
    g.selfpt = true;
}

/// who owns the bestowed card c on m, where that isn't m's controller
fn bestow_owner(g: &Game, m: PermId, c: CardId) -> Option<PlayerId> {
    let Some(Val::List(v)) = g.perm(m).data.get(DataKey::Bestow) else { return None };
    let i = v.iter().position(|x| matches!(x, Val::Card(y) if *y == c))?;
    match v.get(i + 1) {
        Some(Val::Player(q)) => Some(*q),
        _ => None,
    }
}

fn bestowed(g: &Game, m: PermId) -> Vec<CardId> {
    match g.perm(m).data.get(DataKey::Bestow) {
        Some(Val::List(v)) => v.iter().filter_map(|x| if let Val::Card(c) = x { Some(*c) } else { None }).collect(),
        _ => vec![],
    }
}

/// bestow {2}{W}{W}: an Aura on the best creature (the commander in Light-Paws), +X/+X for creatures and Auras
fn bestow_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !crate::engine::mana::can_pay_cast(g, p, c, 2, "WW") {
        return Ok(vec![]);
    }
    let Some(host) = common::own_host(g, p, &common::AURA, None) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 3.0 + 0.5 * eidolon_x(g, p) as f64,
        label: "bestow Eidolon".into(),
        act: Some(Action::Plan { f: bestow_go, arg: pack(c.0 as u32, host.0) }),
    }])
}

fn bestow_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, host) = unpack(arg);
    let (c, host) = (CardId(c as u16), PermId(host));
    if !g.player(p).hand.contains(&c) || !on(g, p, host) || !crate::engine::mana::can_pay_cast(g, p, c, 2, "WW") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 2, "WW")?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} bestows Eidolon of Countless Battles on {}", pname(g, p), g.perm(host).name);
    let aimed = Ctx { target: Some(host), ..Ctx::default() };
    let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "hand", aimed, 4.0, vec![])? else {
        return Ok(true);
    };
    let Some(host) = crate::engine::stack::still_aimed(g, who, p, c, &now).filter(|&m| g.perm(m).on_bf) else {
        // its target is gone: it resolves as a creature
        enter(g, who, c, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
        return Ok(true);
    };
    bestow_on(g, host, c, p);
    Ok(true)
}

/// partials.bestow_bonus: a bestowed Eidolon's +X/+X on its host; --- Tiers 1/2 (tatyova-teysa): a bestowed Indebted
/// Spirit's +1/+1
pub fn bestow_bonus(g: &Game, m: PermId) -> i32 {
    let cs = bestowed(g, m);
    if cs.is_empty() {
        return 0;
    }
    let spirit = |c: &CardId| &*g.db.get(*c).name == super::t12_tatyova_teysa::INDEBTED;
    let spirits = cs.iter().filter(|c| spirit(c)).count() as i32;
    let eidolons = cs.len() as i32 - spirits;
    spirits + if eidolons == 0 { 0 } else { eidolons * eidolon_x(g, g.perm(m).owner) }
}

/// partials.bestow_fall: the host left the battlefield: a bestowed Eidolon becomes a creature; --- Tiers 1/2
/// (tatyova-teysa): a host that died with Indebted Spirit on it had afterlife 1
pub fn bestow_fall(g: &mut Game, m: PermId) -> Res {
    let o = g.perm(m).owner;
    let died = g.dying == Some(m);
    for c in bestowed(g, m) {
        if g.player(o).alive {
            enter(g, o, c, Enter { orig: bestow_owner(g, m, c), ..Enter::default() })?;
            if died && &*g.db.get(c).name == super::t12_tatyova_teysa::INDEBTED {
                super::t12_tatyova_teysa::indebted_afterlife(g, o)?;
            }
        }
    }
    g.perm_mut(m).data.set(DataKey::Bestow, Val::List(vec![]));
    Ok(())
}

// ======================================================== Elvish Spirit Guide; special mana units
/// Cards that can be exiled from hand for one mana of a colour (card name, colour letter): the Spirit Guides.
const HAND_MANA: &[(&str, &str)] = &[("Elvish Spirit Guide", "G"), ("Simian Spirit Guide", "R")];

/// partials.hand_mana: mana from cards in hand exiled as the cost (data-driven: `HAND_MANA`)
pub fn hand_mana(g: &Game, p: PlayerId) -> Vec<Unit> {
    g.player(p)
        .hand
        .iter()
        .filter_map(|&c| {
            let n = &*g.db.get(c).name;
            HAND_MANA.iter().find(|h| h.0 == n).map(|h| Unit::free(Source::HandCard(c), Colors::from_letters(h.1), 1))
        })
        .collect()
}

/// partials.special_unit_paid: a special mana unit was used: pay its cost (a card from hand is exiled, a Scion or
/// Spawn sacrificed, Quirion Ranger returns a Forest, Wirewood Symbiote an Elf)
pub fn special_unit_paid(g: &mut Game, p: PlayerId, u: Unit) -> Res {
    match u.src {
        Source::HandCard(c) => {
            if remove_card(&mut g.player_mut(p).hand, c) {
                g.player_mut(p).exile.push(c);
                let (name, col) = HAND_MANA.iter().find(|h| h.0 == &*g.db.get(c).name).map_or(("a card", "C"), |h| *h);
                crate::glog!(g, "    {} exiles {} from hand for {{{}}}", pname(g, p), name, col);
            }
        }
        Source::Scion(m) => {
            if on(g, p, m) {
                leave(g, m)?;
                if !g.hooks.is_empty() {
                    fire_trigger(g, Event::Sacrifice, crate::hooks::Call::Sacrifice { p, what: Sacrificed::Perm(m) })?;
                }
            }
        }
        Source::Quirion(src, dork) => {
            crate::engine::mana::tapped_again(g, p, dork, u.cols, u.amt)?;
            let now = turn_now(g);
            g.perm_mut(src).data.set(DataKey::Used, now);
            let forest = g.player(p).lands.iter().copied().find(|&l| &*g.db.get(g.perm(l).card()).name == "Forest");
            if let Some(l) = forest {
                crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Hand));
            }
        }
        Source::Symbiote(src, dork, elf) => {
            crate::engine::mana::tapped_again(g, p, dork, u.cols, u.amt)?;
            let now = turn_now(g);
            g.perm_mut(src).data.set(DataKey::Used, now);
            if on(g, p, elf) {
                bounce(g, elf)?;
            }
        }
        _ => {}
    }
    Ok(())
}

// ======================================================== Gryff's Boon: recursion
/// {3}{W}: returns from the graveyard onto a creature
fn gryff_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !can_pay(g, p, 3, "W", false) || !g.player(p).perms.iter().any(|&m| g.is_creature(m)) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.8,
        label: "Gryff's Boon (graveyard)".into(),
        act: Some(Action::Use { how: crate::hooks::CardUse::SorceryAbility, f: gryff_go, arg: c.0 as i64 }),
    }])
}

fn gryff_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) || !can_pay(g, p, 3, "W", false) {
        return Ok(false);
    }
    if !pay(g, p, 3, "W", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} returns Gryff's Boon from the graveyard", pname(g, p));
    crate::engine::stack::ability_run(g, p, None, Some(c), "return to the battlefield", None, None, |g| {
        if remove_card(&mut g.player_mut(p).gy, c) {
            enter(g, p, c, Enter::default())?;
        }
        Ok(())
    })?;
    Ok(true)
}

// ======================================================== Heartless Act
/// destroys a creature with no counters, or removes up to three counters (and kills it if that is lethal)
fn heartless(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    if g.perm(t).plus > 0 {
        if !crate::engine::ward::pay_ward(g, p, t)? {
            return Ok("gy");
        }
        let x = g.perm_mut(t);
        x.plus = (x.plus - 3).max(0);
        crate::glog!(g, "    Heartless Act removes counters from {}", g.perm(t).name);
        if etgh(g, t) <= 0 {
            die(g, t, "sba")?;
        }
    } else {
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
    }
    Ok("gy")
}

// ======================================================== Hero of Iroas: heroic
/// heroic: a +1/+1 counter when an Aura of yours enters attached to it
fn hero_heroic(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    let aura = g.perm(m).cd.is_some_and(|c| g.db.get(c).has_subtype("aura"));
    if aura
        && g.perm(m).owner == o
        && g.perm(m).attached == Some(src)
        && trigger_window(g, o, Some(src), "a +1/+1 counter", Some(2.0))?
    {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

// ======================================================== Jagged-Scar Archers
/// {T}: damage equal to its power to a flier
fn archers_options(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || g.perm(src).tapped || g.perm(src).sick {
        return Ok(vec![]);
    }
    let n = epow(g, src);
    let t = best_opp_creature(g, p, |g, m| (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")) && etgh(g, m) <= n);
    let Some(t) = t.filter(|&t| pval(g, t) >= 2.5) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: pval(g, t) - 1.0,
        label: format!("Jagged-Scar Archers -> {}", g.perm(t).name),
        act: Some(Action::Ability { src, f: archers_go, arg: pack(t.0, n.max(0) as u32) }),
    }])
}

fn archers_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (t, n) = unpack(arg);
    let t = PermId(t);
    if g.perm(src).tapped || !g.perm(t).on_bf {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let label = format!("{n} damage to {}", g.perm(t).name);
    let mut t = t;
    if ability_window(
        g,
        p,
        Some(src),
        &label,
        None,
        crate::engine::stack::aim(&mut t, |g, n| g.is_creature(n) && crate::dsl::has_kw(g, n, "flying")),
    )? && g.perm(t).on_bf
    {
        crate::engine::life::removal_damage(g, p, Some(src), t, n as i32, None)?;
    }
    Ok(true)
}

// ======================================================== Jaxis, the Troublemaker
/// blitz {1}{R}: haste, draw when it dies, sacrificed at end of turn
fn jaxis_blitz(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "R") || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.2,
        label: "blitz Jaxis".into(),
        act: Some(Action::Plan { f: jaxis_blitz_go, arg: c.0 as i64 }),
    }])
}

pub fn jaxis_blitz_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "R") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 1, "R")?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} casts Jaxis for its blitz cost", pname(g, p));
    let Some((p, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 3.0, vec![])? else {
        return Ok(true);
    };
    let m = enter(g, p, c, Enter { was_cast: true, ..Enter::default() })?;
    let x = g.perm_mut(m);
    x.sick = false;
    x.data.set(DataKey::Blitz, Val::Bool(true));
    x.data.set(DataKey::CopySac, Val::Player(p)); // sacrificed at the next end step (`turn::sacrifice_copies`)
    Ok(true)
}

/// blitzed: draw a card when it dies
fn jaxis_draw(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(m).owner;
    if g.perm(m).data.truthy(DataKey::Blitz) && trigger_window(g, o, Some(m), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// partials.etb_val: what entering again is worth for m's card
fn etb_val(g: &Game, m: PermId) -> f64 {
    let Some(c) = g.perm(m).cd else { return 0.0 };
    let d = g.db.get(c);
    if d.has_dsl() {
        crate::dsl::etb_value(g, c) as f64
    } else if d.tag(Tag::Etb) {
        2.0
    } else {
        0.0
    }
}

/// {R}, {T}, discard a card: a hasty token copy of another creature (draw when it dies, sacrificed at end step)
fn jaxis_copy(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p
        || post != Some(false)
        || x.tapped
        || x.sick
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], 0, "R")
    {
        return Ok(vec![]);
    }
    let junk = jaxis_junk(g, p);
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && m != src && g.perm(m).cd.is_some_and(|c| !g.db.get(c).tag(Tag::Leg)))
        .collect();
    if junk.is_empty() || cs.is_empty() {
        return Ok(vec![]);
    }
    let t = max_by(&cs, |m| etb_val(g, m) + epow(g, m) as f64 / 2.0).unwrap();
    Ok(vec![Opt {
        utility: 1.5 + etb_val(g, t) / 2.0,
        label: format!("Jaxis copies {}", g.perm(t).name),
        act: Some(Action::Ability { src, f: jaxis_copy_go, arg: t.0 as i64 }),
    }])
}

fn jaxis_junk(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|&c| card_worth(g, p, c, false) < 30.0).collect()
}

fn jaxis_copy_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    let junk = jaxis_junk(g, p);
    if g.perm(src).tapped || !on(g, p, t) || !can_pay(g, p, 0, "R", false) || junk.is_empty() {
        return Ok(false);
    }
    let x = min_by(&junk, |c| card_worth(g, p, c, false)).unwrap();
    let taps = crate::engine::reserve::Held { perms: vec![src], ..Default::default() }; // {T}: Jaxis pays none of it
    if !crate::engine::reserve::holding(g, p, taps, |g| crate::engine::reserve::pay_keeping_cards(g, p, 0, "R", &[x]))?
    {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::engine::zones::discard_cards(g, p, &[x])?; // the discard is a cost
    let label = format!("copy {}", g.perm(t).name);
    let mut t = t;
    if !ability_window(
        g,
        p,
        Some(src),
        &label,
        None,
        crate::engine::stack::aim(&mut t, move |g: &Game, n| crate::engine::stack::rule::yours(p)(g, n) && n != src),
    )? || !on(g, p, t)
    {
        return Ok(true);
    }
    if let Some(tok) = crate::engine::zones::enter_copy_of(g, p, t, None)? {
        let y = g.perm_mut(tok);
        y.sick = false;
        y.data.set(DataKey::JaxisCopy, Val::Bool(true));
        y.data.set(DataKey::CopySac, Val::Player(p));
    }
    Ok(true)
}

// ======================================================== Kaya's Wrath
/// destroys all creatures; gain life for each of yours destroyed
fn kayas_wrath(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mine: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
    for q in 0..g.players.len() {
        for m in g.players[q].perms.clone() {
            if g.is_creature(m) && !g.perm(m).phased {
                die(g, m, "destroy")?;
            }
        }
    }
    let n = mine.iter().filter(|&&m| !on(g, p, m)).count() as i32;
    gain(g, p, n)?;
    Ok("gy")
}

// ======================================================== Mardu Charm
/// 4 damage to a creature (removal), two first-strike Warriors at end of turn, or a noncreature card discarded
fn mardu_charm(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) {
        apply_removal(g, Some(p), t, "dmg4", Some(c))?;
        return Ok("gy");
    }
    if ctx.mode == Some("discard") {
        mardu_discard(g, p)?;
        return Ok("gy");
    }
    let spec =
        Tokens { warrior: true, color: Some(Colors::from_letters("W")), types: vec!["warrior"], ..Tokens::new(2, 1) };
    for m in make_tokens(g, p, spec)? {
        eot_kw(g, m, "first strike");
    }
    Ok("gy")
}

/// Mardu Charm's third mode: the most threatening opponent reveals their hand; p takes the noncreature, nonland card worth
/// most among the cards really in it (`hand_proper`); one discard event (`zones::discard_cards`)
pub fn mardu_discard(g: &mut Game, p: PlayerId) -> Res {
    let os = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("RWB"));
    if crate::human::is_human(g, p) {
        let Some(q) =
            crate::human::defense::pick_opponent(g, p, "Mardu Charm", crate::cards::Colors::from_letters("RWB"))?
        else {
            return Ok(());
        };
        let cands: Vec<CardId> = crate::engine::values::hand_proper(g, q)
            .into_iter()
            .filter(|&x| !g.db.get(x).creature && !g.db.get(x).land)
            .collect();
        return crate::human::defense::take_from(g, p, q, &cands, "Mardu Charm");
    }
    let Some(q) = max_by(&os, |q| threat(g, p, q)) else { return Ok(()) };
    let cs: Vec<CardId> = crate::engine::values::hand_proper(g, q)
        .into_iter()
        .filter(|&x| !g.db.get(x).creature && !g.db.get(x).land)
        .collect();
    if let Some(x) = max_by(&cs, |x| card_worth(g, q, x, false)) {
        crate::glog!(g, "    {} discards {}", pname(g, q), g.db.get(x).name);
        crate::engine::zones::discard_cards(g, q, &[x])?;
    }
    Ok(())
}

/// Bug fix (phase 6): Python's resolve reads `ctx['mode']` for the discard mode, which nothing sets, so the charm
/// always made Warriors. At end of turn the AI now picks a mode: the Warriors (1.2), or the discard when the most
/// threatening opponent holds enough cards for it to be worth more (0.3 a card: five or more).
fn mardu_eot(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || !crate::engine::mana::can_pay_cast(g, p, c, 0, "RWB") {
        return Ok(vec![]);
    }
    let disc = mardu_discard_value(g, p);
    if disc > 1.2 {
        return Ok(vec![opt_plan(disc, "Mardu Charm (discard)".into(), mardu_go, (c.0 as i64) | (1 << 16))]);
    }
    Ok(vec![opt_plan(1.2, "Mardu Charm (two Warriors)".into(), mardu_go, c.0 as i64)])
}

fn mardu_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId((arg & 0xffff) as u16);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 0, "RWB") {
        return Ok(false);
    }
    let mode = if arg >> 16 == 1 { Some("discard") } else { None };
    let pay = |h: &mut Game| Ok(crate::engine::mana::pay_cast(h, p, c, 0, "RWB")?.ok());
    let ctx = Ctx { mode, ..Ctx::default() };
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, pay)?.was_cast())
}

// ======================================================== Pia Nalaar
/// a 1/1 flying Thopter on entry
fn pia_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "create a 1/1 Thopter", None)? {
        let color = Some(Colors::NONE);
        let spec = Tokens { fly: true, color, types: vec!["thopter", "artifact"], ..Tokens::new(1, 1) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

fn pia_arts(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            of_type(g, m, Types::ARTIFACT) && (x.token || pval(g, m) < 2.0)
        })
        .collect()
}

/// {1}, sacrifice an artifact: target creature can't block (the biggest blocker, before a big attack)
fn pia_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post != Some(false) || !can_pay(g, p, 1, "", false) {
        return Ok(vec![]);
    }
    if pia_arts(g, p).is_empty() && g.player(p).treasures < 1 {
        return Ok(vec![]);
    }
    let ready: i32 = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| g.is_creature(m) && !g.perm(m).sick && !g.perm(m).tapped)
        .map(|&m| epow(g, m))
        .sum();
    let b = best_opp_creature(g, p, |g, m| !g.perm(m).tapped && epow(g, m) >= 3);
    let Some(b) = b.filter(|_| ready >= 6) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 1.0,
        label: "Pia Nalaar (can't block)".into(),
        act: Some(Action::Ability { src, f: pia_go, arg: b.0 as i64 }),
    }])
}

fn pia_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let b = PermId(arg as u32);
    if !can_pay(g, p, 1, "", false) || !g.perm(b).on_bf {
        return Ok(false);
    }
    let arts = pia_arts(g, p);
    let takes: Vec<PermId> = arts.first().copied().filter(|&a| on(g, p, a)).into_iter().collect();
    if !crate::engine::reserve::pay_sparing(g, p, 1, "", &takes)? {
        return Ok(false);
    }
    if let Some(&a) = arts.first().filter(|&&a| on(g, p, a)) {
        die(g, a, "sac")?;
    } else if g.player(p).treasures > 0 {
        g.player_mut(p).treasures -= 1;
    } else {
        return Ok(false);
    }
    let label = format!("{} can't block", g.perm(b).name);
    let mut b = b;
    if !ability_window(
        g,
        p,
        Some(src),
        &label,
        None,
        crate::engine::stack::aim(&mut b, crate::engine::stack::rule::creature),
    )? {
        return Ok(true);
    }
    eot_kw(g, b, "cant_block");
    crate::glog!(g, "  {} uses Pia Nalaar: {} can't block", pname(g, p), g.perm(b).name);
    Ok(true)
}

// ======================================================== Rabble Rousing: hideaway 5
fn rabble_hide(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if g.player(o).library.is_empty() || !trigger_window(g, o, Some(src), "hideaway 5", None)? {
        return Ok(());
    }
    let mut top = vec![];
    for _ in 0..g.player(o).library.len().min(5) {
        top.push(g.player_mut(o).library.pop().unwrap());
    }
    if top.is_empty() {
        return Ok(());
    }
    let c = first_max(&top, |c| {
        let d = g.db.get(c);
        (!d.land, d.cmc, card_worth(g, o, c, false))
    })
    .unwrap();
    remove_card(&mut top, c);
    g.rng.shuffle(&mut top);
    let lib = &mut g.player_mut(o).library;
    lib.splice(0..0, top);
    g.perm_mut(src).data.set(DataKey::Hidden, Val::Card(c));
    Ok(())
}

/// with ten creatures, the hidden card is played for free
fn rabble_play(g: &mut Game, src: Src, p: PlayerId, _atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let hidden = |g: &Game| matches!(g.perm(src).data.get(DataKey::Hidden), Some(Val::Card(_)));
    if g.perm(src).owner != p || !hidden(g) {
        return Ok(vec![]);
    }
    if g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).count() >= 10 {
        if !trigger_window(g, p, Some(src), "play the hidden card", Some(5.0))? || !hidden(g) {
            return Ok(vec![]);
        }
        let Some(&Val::Card(c)) = g.perm(src).data.get(DataKey::Hidden) else { return Ok(vec![]) };
        // playing a land takes a land drop, on p's own turn (CR 305.2, 305.3); without one it stays hidden
        if g.db.get(c).land
            && (g.active != Some(p) || g.player(p).lands_played as i32 >= crate::human::legal::land_drops(g, p))
        {
            return Ok(vec![]);
        }
        if crate::human::is_human(g, p) {
            // "you may play the exiled card": theirs to say; unplayed, it stays hidden
            let played = if g.db.get(c).land {
                let ask = format!("Rabble Rousing: play the hidden {}?", g.db.get(c).name);
                let yes = crate::human::choices::yes_no(g, p, &ask)?;
                if yes {
                    crate::engine::turn::play_land_card(g, p, c, "plays (Rabble Rousing)")?;
                }
                yes
            } else {
                crate::human::defense::may_cast_free(g, p, c, None, "Rabble Rousing")?
            };
            if played {
                g.perm_mut(src).data.remove(DataKey::Hidden);
            }
            return Ok(vec![]);
        }
        let mut ctx = Ctx::default();
        if !g.db.get(c).land && !crate::engine::cast::will_cast(g, p, c, "lib", "exile", &mut ctx)? {
            return Ok(vec![]); // not cast: it stays hidden
        }
        // (a cost increase is still paid, CR 601.2f, 118.9d; unpaid, it stays hidden)
        if !g.db.get(c).land
            && (crate::engine::cast::ai_wastes_free_cast(g, p, c)
                || !crate::engine::cast::pay_free_resolving(g, p, c, "exile")?.ok())
        {
            return Ok(vec![]);
        }
        g.perm_mut(src).data.remove(DataKey::Hidden);
        crate::glog!(g, "    Rabble Rousing plays the hidden {}", g.db.get(c).name);
        if g.db.get(c).land {
            crate::engine::turn::play_land_card(g, p, c, "plays (Rabble Rousing)")?;
        } else {
            cast_card(g, p, c, "lib", ctx)?;
        }
    }
    Ok(vec![])
}

// ======================================================== Rapid Hybridization
/// destroys a creature; its controller gets a 3/3 Frog Lizard
fn hybrid(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    let q = g.perm(t).owner;
    apply_removal(g, Some(p), t, "destroy", Some(c))?;
    if !on(g, q, t) {
        let spec =
            Tokens { color: Some(Colors::from_letters("G")), types: vec!["frog", "lizard"], ..Tokens::new(1, 3) };
        make_tokens(g, q, spec)?;
    }
    Ok("gy")
}

// ======================================================== Reforge the Soul: miracle
/// partials.miracle_options: Reforge the Soul for its miracle cost when it was this turn's first card drawn (the
/// coordinator wires it into `cardcode::pool_card_options`)
pub fn miracle_options(g: &mut Game, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let Some((st, c, _)) = g.player(p).miracle else { return Ok(vec![]) };
    if st != g.turn_stamp()
        || !g.player(p).hand.contains(&c)
        || &*g.db.get(c).name != "Reforge the Soul"
        || !crate::engine::mana::can_pay_cast(g, p, c, 1, "R")
    {
        return Ok(vec![]);
    }
    if g.player(p).hand.len() > 4 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.0,
        label: "Reforge the Soul (miracle)".into(),
        act: Some(Action::Plan { f: miracle_go, arg: c.0 as i64 }),
    }])
}

fn miracle_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "R") {
        return Ok(false);
    }
    let cast = crate::engine::cast::cast_held(g, p, c, "hand", "hand", Ctx::default(), |h| {
        let paid = crate::engine::mana::pay_cast(h, p, c, 1, "R")?.ok();
        if paid {
            h.player_mut(p).miracle = None;
            crate::glog!(h, "  {} casts Reforge the Soul for its miracle cost", pname(h, p));
        }
        Ok(paid)
    })?;
    Ok(cast.was_cast())
}

// ======================================================== Molecule Man: nonland cards in your hand have miracle {0}
// Named limits (JD to accept or fix; Opus build spec /tmp/handoff/opus-molecule-man.md, Opus review /tmp/handoff/opus-review-mm.md):
// - L1 the extra-turn stamp collision (`TurnStamp` is the same for a turn and the extra turn after it, so the extra
//   turn's first draw is not seen as first and last turn's `miracle` stamp stays valid): engine-wide, its own ticket;
//   `tests/adv_molecule_man.rs` carries an ignored probe for it. `draw_st` / `miracle` are NOT reset here.
// - L2 the window opens at the end of the draw call, so the rest of the resolving effect (Top returning to the library,
//   Brainstorm's put-back, later lines of The One Ring / Skullclamp) comes after the free cast, not before it. Seen by a
//   person: `top_finishes_resolving_before_the_human_miracle_prompt` (ignored in tests/adv2_molecule_man.rs).
// - L3 no response window between the reveal and the cast: harmless, the cost is locked in with the reveal.
// - L4 the AI does not time Top, The One Ring, Mazemind Tome or Staff draws onto opponents' turns for extra miracles.
// - L5 the reveal is always taken (no hidden information).
// - L6 Reforge the Soul and Temporal Mastery keep their own main-phase miracle ({1}{R} / {1}{U}) when Molecule Man is
//   absent; with it out they use the single {0} window (a declined window ends both).
// - L7 staging ignores the window's decline rules, so it can stack a card the window then declines (All Is Dust with no
//   good wipe, a held removal artifact) and that miracle is wasted.
// - N1 between the reveal and the end of the same draw call `cost_of` reads {0} for the revealed card, so only AI
//   estimates made inside the draw's own triggers see it.
// - N2 while Molecule Man is out, Brainstorm, scry and Top use mana value as "best card" for the whole turn and lands go
//   lowest (this can cost a land drop late in the game).
// - N3 "normal value above 0" includes the reserve penalty (`main_options`), so the AI can decline a card it would cast
//   only at that penalty (permanent artifacts still fall back to being cast).
// - N4 Duplicant is cast free exactly when the normal AI would cast it; following `main_options`, that is without a target.
// - Human practice only, cards in no deck: Crackle with Power's own X block (human.rs) and the `spec_x` asks (Stargaze,
//   Comet Storm) still ask for X under a miracle {0} cast.
const MOLECULE_MAN: &str = "Molecule Man";

/// the miracle cost a static grant gives card c as p draws it (`Some(0)`: Molecule Man, which p controls on the
/// battlefield, not phased out, abilities on; a land card gets none). Checked at the draw: a card drawn while Molecule
/// Man is not out has no miracle
pub fn miracle_cost(g: &Game, p: PlayerId, c: CardId) -> Option<u32> {
    if g.db.get(c).land {
        return None;
    }
    g.player(p)
        .perms
        .iter()
        .any(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.neutered && x.name == MOLECULE_MAN
        })
        .then_some(0)
}

/// c, p's revealed first card of this turn, may be cast for {0} right now (`engine::mana::cost_of` reads this: the
/// miracle cost is an alternative cost of {0}, taxes and additional costs still apply). Only while the window is open
pub fn miracle_free(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    matches!(pl.miracle, Some((st, mc, Some(0))) if mc == c && st == g.turn_stamp()) && pl.hand.contains(&c)
}

/// is Molecule Man's grant live for p (its Scroll Rack and Top stage the next draw while it is out)
pub fn molecule_man_out(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && !x.neutered && x.name == MOLECULE_MAN
    })
}

/// the reveal trigger of a granted miracle: one cast window, at instant timing, once the draw effect has finished.
/// Declined or missed, the miracle is gone
pub fn miracle_window(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let r = miracle_window_inner(g, p, c);
    if g.player(p).miracle.is_some_and(|(_, mc, _)| mc == c) {
        g.player_mut(p).miracle = None;
    }
    r
}

fn miracle_window_inner(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if g.over || g.trig_probe || !g.player(p).alive || !g.player(p).hand.contains(&c) || !miracle_free(g, p, c) {
        return Ok(());
    }
    // the trigger is resolving: no time a sorcery could be cast (an opponent's Teferi, Time Raveler)
    if !crate::impls::line_check::instant_speed_ok(g, p) {
        return Ok(());
    }
    let name = g.db.get(c).name.to_string();
    if crate::human::is_human(g, p) {
        if !castable(g, p, c, "hand") {
            return Ok(()); // cast locks, split second, Teferi, Time Raveler's sorcery-speed rule on an opponent's turn
        }
        if !crate::engine::stack::trigger_window_card(g, p, c, &format!("miracle {{0}}: {name}"))?
            || !miracle_free(g, p, c)
        {
            return Ok(());
        }
        let prompt = format!("{name} was your first card this turn: cast it for its miracle cost {{0}}?");
        if crate::human::choices::yes_no(g, p, &prompt)?
            && let Some(why) = crate::human::human::cast(g, p, c, "hand")?
        {
            crate::glog!(g, "    {} can't cast {name} for its miracle cost: {why}", pname(g, p));
        }
        return Ok(());
    }
    if miracle_ai_pick(g, p, c)?.is_none() {
        return Ok(());
    }
    // the reveal trigger goes on the stack: the table may respond (the cost is already locked in)
    if !crate::engine::stack::trigger_window_card(g, p, c, &format!("miracle {{0}}: {name}"))?
        || !g.player(p).hand.contains(&c)
    {
        return Ok(());
    }
    if let Some(a) = miracle_ai_pick(g, p, c)? {
        crate::glog!(g, "  {} casts {name} for its miracle cost {{0}} (Molecule Man)", pname(g, p));
        crate::ai::brain::take_offered(g, p, &a)?;
    }
    Ok(())
}

/// what the AI casts the revealed card c with, or None to decline: the card's normal cast value must be above 0
/// (`brain::main_options`, with the cost of the cast read as {0}), or it is a permanent artifact (free, and it raises
/// Karn's upkeep mana and his size). Declined: a land, X spells (they die at X = 0), Mox Diamond with no land to
/// discard, Duplicant and the wipes and removal spells the normal AI would not cast now, anything `castable` forbids
fn miracle_ai_pick(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Action>> {
    let db = g.db.clone();
    let d = db.get(c);
    if d.land || d.xcount > 0 || !castable(g, p, c, "hand") {
        return Ok(None);
    }
    if &*d.name == "Mox Diamond" && !g.player(p).hand.iter().any(|&x| x != c && db.get(x).land) {
        return Ok(None);
    }
    let cast = Action::Cast { card: c, zone: None };
    if &*d.name == "Reforge the Soul" {
        return Ok((g.player(p).hand.len() <= 4).then_some(cast)); // as its main-phase miracle: a nearly empty hand
    }
    let best = crate::ai::brain::main_options(g, p, false)?
        .into_iter()
        .filter(|o| {
            matches!(&o.act, Some(Action::Cast { card, .. } | Action::Removal { card, .. } | Action::Wipe { card, .. }
                | Action::Face { card, .. }) if *card == c)
        })
        .filter(|o| o.utility > 0.0)
        .max_by(|a, b| a.utility.total_cmp(&b.utility));
    if let Some(o) = best {
        return Ok(o.act);
    }
    let permanent_artifact = d.perm && d.types.has(Types::ARTIFACT);
    let held = d.tag(Tag::Wipe) || d.tag(Tag::Rem) || d.tag(Tag::Ctr) || &*d.name == "Duplicant";
    Ok((permanent_artifact && !held).then_some(cast))
}

/// Molecule Man's own cast priority: below Karn (85) and the mana, and worth more the more draw steps are left
fn molecule_man_prio(g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    let left = (12 - g.round as i32).clamp(0, 8);
    48 + 2 * left
}

// ======================================================== Retreat to Coralhelm
/// landfall: untaps a tapped mana creature, else scry 1
fn coralhelm(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if g.perm(src).owner != p {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "untap a creature or scry 1", Some(2.0))? {
        return Ok(());
    }
    // --- casual combos (tatyova): "untap target creature" untaps a tapped Scaled Herbalist first while a land
    // waits in hand: its {T} puts that land onto the battlefield, so each land untaps it again (the landfall chain)
    let herbalist = |m: PermId| g.perm(m).on_bf && g.perm(m).tapped && g.perm(m).name == "Scaled Herbalist";
    if g.player(p).hand.iter().any(|&c| g.db.get(c).land)
        && let Some(h) = g.player(p).perms.iter().copied().find(|&m| herbalist(m) && g.is_creature(m))
    {
        crate::glog!(g, "    Retreat to Coralhelm untaps Scaled Herbalist");
        g.perm_mut(h).tapped = false;
        return Ok(());
    }
    let tapped: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && g.perm(m).tapped && g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Dork)))
        .collect();
    if let Some(m) = max_by(&tapped, |m| cardcode::dyn_mana_perm(g, p, m).unwrap_or(1) as f64) {
        g.perm_mut(m).tapped = false;
    } else {
        cardcode::scry(g, p, 1, false)?;
    }
    Ok(())
}

// ======================================================== Sentinel's Eyes: escape
/// escape {W} and two other graveyard cards
fn eyes_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // the escape cost is the base of the cost pipeline: every tax and reduction applies (601.2f)
    let cost = crate::engine::mana::cost_of_alt(g, p, c, 0, "W");
    if post != Some(false)
        || !can_pay_spell(g, p, c, &cost, false)
        || !g.player(p).perms.iter().any(|&m| g.is_creature(m))
    {
        return Ok(vec![]);
    }
    if g.player(p).gy.iter().filter(|&&x| x != c).count() < 2 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.5,
        label: "escape Sentinel's Eyes".into(),
        act: Some(Action::Plan { f: eyes_go, arg: c.0 as i64 }),
    }])
}

/// exile the n least useful other cards from p's graveyard (escape's cost)
pub(crate) fn exile_fodder(g: &mut Game, p: PlayerId, c: CardId, n: usize) {
    let mut fod: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| x != c).collect();
    let worth: Vec<f64> = fod.iter().map(|&x| card_worth(g, p, x, true)).collect();
    let mut idx: Vec<usize> = (0..fod.len()).collect();
    idx.sort_by(|&a, &b| worth[a].partial_cmp(&worth[b]).unwrap_or(std::cmp::Ordering::Equal)); // stable
    fod = idx.into_iter().map(|i| fod[i]).collect();
    for x in fod.into_iter().take(n) {
        let pl = g.player_mut(p);
        remove_card(&mut pl.gy, x);
        pl.exile.push(x);
    }
}

fn eyes_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let cost = crate::engine::mana::cost_of_alt(g, p, c, 0, "W");
    if !g.player(p).gy.contains(&c) || !can_pay_spell(g, p, c, &cost, false) {
        return Ok(false);
    }
    // an Aura spell: its target is chosen as it is cast
    let Some(host) = common::own_host(g, p, &common::AURA, None) else { return Ok(false) };
    if !crate::engine::mana::pay_alternative(g, p, c, 0, "W", 0)? {
        return Ok(false);
    }
    exile_fodder(g, p, c, 2);
    remove_card(&mut g.player_mut(p).gy, c);
    crate::glog!(g, "  {} escapes Sentinel's Eyes", pname(g, p));
    // Sentinel's Eyes: a noncreature permanent, so it can be taken (and then enters for its new controller)
    let aimed = Ctx { target: Some(host), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "escape", aimed, 3.0, vec![])? else { return Ok(true) };
    let Some(host) = crate::engine::stack::still_aimed(g, who, p, c, &now).filter(|&m| g.perm(m).on_bf) else {
        g.player_mut(p).gy.push(c); // its target is gone or no longer legal: it does not resolve
        return Ok(true);
    };
    g.attach_to = Some(host);
    let r = enter(g, who, c, Enter { orig: (who != p).then_some(p), was_cast: true, ..Enter::default() });
    g.attach_to = None;
    r?;
    Ok(true)
}

// ======================================================== Sigarda's Aid
/// Equipment entering under your control attaches to your best creature
fn aid_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    let equip = g.perm(m).cd.is_some_and(|c| g.db.get(c).has_subtype("equipment"));
    if g.perm(m).owner != o || !equip || m == src {
        return Ok(());
    }
    let creatures = |g: &Game| -> Vec<PermId> {
        g.player(o).perms.iter().copied().filter(|&x| g.is_creature(x) && !g.perm(x).phased).collect()
    };
    if creatures(g).is_empty() {
        return Ok(());
    }
    let label = format!("attach {}", g.perm(m).name);
    if !trigger_window(g, o, Some(src), &label, Some(2.0))? || !g.perm(m).on_bf {
        return Ok(());
    }
    if crate::human::is_human(g, o) {
        // a person chooses the creature, or none ("you may attach it")
        if let Some(x) = crate::human::urdragon::pick_attach_target(g, o, "Sigarda's Aid", m)? {
            g.perm_mut(m).attached = Some(x);
        }
        return Ok(());
    }
    let cr = creatures(g);
    if let Some(x) = first_max(&cr, |x| (g.perm(x).is_cmd, pval(g, x))) {
        g.perm_mut(m).attached = Some(x);
    }
    Ok(())
}

/// partials.aid_active: Sigarda's Aid lets p cast Auras at instant speed
pub fn aid_active(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| !g.perm(m).phased && name_of(g, m) == "Sigarda's Aid")
}

// ======================================================== Starfield Mystic
/// a +1/+1 counter when one of your enchantments goes to the graveyard
fn mystic_grow(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(src).owner;
    if m != src
        && g.perm(m).owner == o
        && of_type(g, m, Types::ENCHANTMENT)
        && trigger_window(g, o, Some(src), "a +1/+1 counter", Some(2.0))?
    {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

// ======================================================== Sunfall
/// exiles all creatures; an Incubator with that many counters
fn sunfall(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mut n = 0;
    for q in 0..g.players.len() {
        for m in g.players[q].perms.clone() {
            if g.is_creature(m) && !g.perm(m).phased {
                exile_perm(g, m)?;
                n += 1;
            }
        }
    }
    if n > 0 {
        g.player_mut(p).incubator += n;
        crate::glog!(g, "    {} incubates {}", pname(g, p), n);
    }
    Ok("gy")
}

/// partials.incubator_options: {2}: the Incubator transforms into an X/X Phyrexian artifact creature (the
/// coordinator wires it into `cardcode::pool_card_options`)
pub fn incubator_options(g: &mut Game, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let n = g.player(p).incubator;
    if n == 0 || !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0 + n as f64 / 2.0,
        label: "transform Incubator".into(),
        act: Some(Action::Plan { f: incubate_go, arg: 0 }),
    }])
}

fn incubate_go(g: &mut Game, p: PlayerId, _arg: i64) -> Res<bool> {
    let n = g.player(p).incubator;
    if !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)?.ok() {
        return Ok(false);
    }
    g.player_mut(p).incubator = 0;
    let color = Some(Colors::NONE);
    make_tokens(g, p, Tokens { color, types: vec!["phyrexian", "artifact"], ..Tokens::new(1, n) })?;
    crate::glog!(g, "  {} transforms the Incubator ({}/{})", pname(g, p), n, n);
    Ok(true)
}

// ======================================================== Tajic, Legion's Edge
/// {R}{W}: first strike when it attacks (with the mana to spare)
fn tajic_fs(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    // (a person activates it themself: `human::defense`)
    if g.perm(src).owner == p
        && !crate::human::is_human(g, p)
        && atk.contains(&src)
        && crate::engine::mana::for_ability(g, src, |g| could_pay(g, p, 0, "RW"))
        && total_mana(g, p, false) >= 4
        && may_pay_own_cost(g, src, p, &[(0, "RW")], "Tajic, first strike")?.is_some()
    {
        eot_kw(g, src, "first strike");
    }
    Ok(vec![])
}

// ======================================================== Tishana's Tidebinder
/// partials.tidebinder_response: an opponent's creature with a strong enters trigger enters: an outside deck holding
/// Tidebinder counters the trigger (the creature loses its abilities while Tidebinder stays)
pub fn tidebinder_response(g: &mut Game, p: PlayerId, m: PermId) -> Res<bool> {
    let v = if g.perm(m).cd.is_some() { etb_val(g, m) } else { 0.0 };
    if v < 3.0 && !g.perm(m).cd.is_some_and(|c| g.db.get(c).bomb >= 7) {
        return Ok(false);
    }
    for q in g.after(p).collect::<Vec<_>>() {
        if g.humans.get(q).is_some() {
            continue; // a person casts their own Tidebinder (tide_etb_you)
        }
        if q == p || !g.player(q).alive || crate::ai::is_main(crate::ai::hand_key(g, q)) {
            continue;
        }
        let Some(c) = g.player(q).hand.iter().copied().find(|&x| &*g.db.get(x).name == "Tishana's Tidebinder") else {
            continue;
        };
        if !castable(g, q, c, "hand") || !can_pay_cost(g, q, c) {
            continue;
        }
        if !pay_cost(g, q, c)? {
            continue;
        }
        remove_card(&mut g.player_mut(q).hand, c);
        crate::glog!(
            g,
            "    {} flashes in Tishana's Tidebinder: {}'s trigger is countered",
            pname(g, q),
            g.perm(m).name
        );
        let Some((q, _)) = crate::engine::stack::cast_window(g, q, c, "hand", Ctx::default(), 4.0, vec![])? else {
            return Ok(false);
        };
        let tb = enter(g, q, c, Enter { was_cast: true, ..Enter::default() })?;
        bind(g, tb, m);
        g.last_counter = Some(c); // the combo report names the card that stopped a line
        crate::t6stats::counter_hit(g, q, c, p);
        return Ok(true);
    }
    Ok(false)
}

/// stack item `item` (controlled by `owner`) is countered by q's `card`: marked countered, and named for the combo
/// report (`Game::last_counter`, `t6stats::counter_hit`), as Louisoix's Sacrifice and the counterspells do
fn countered_by(g: &mut Game, q: PlayerId, item: u32, owner: PlayerId, card: Option<CardId>) {
    if let Some(x) = g.stack.iter_mut().find(|x| x.id == item) {
        x.countered = true;
    }
    if let Some(c) = card {
        g.last_counter = Some(c);
        crate::t6stats::counter_hit(g, q, c, owner);
    }
}

/// partials.answer_ability: the AI q with priority and an opponent's important ability (or trigger) on top of the
/// stack: counter it with Azorius Guildmage ({2}{U}) or by flashing in Tishana's Tidebinder (its source then loses its
/// abilities). `item` is the stack item's id.
pub fn answer_ability(g: &mut Game, q: PlayerId, item: u32) -> Res {
    let Some(it) = g.stack.iter().find(|x| x.id == item).cloned() else { return Ok(()) };
    let gm = g.player(q).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        !x.phased && !x.neutered && name_of(g, m) == "Azorius Guildmage"
    });
    if let Some(gm) = gm
        && it.kind == StackKind::Ability
        && can_pay(g, q, 2, "U", false)
    {
        if !pay(g, q, 2, "U", false)?.ok() {
            return Ok(());
        }
        crate::glog!(g, "  {} activates Azorius Guildmage: counters {}", pname(g, q), it.name);
        let worth = crate::engine::stack::value_seen_by(g, q, &it);
        if ability_window(g, q, Some(gm), "counter target activated ability", Some(worth), None)?
            && g.stack.iter().any(|x| x.id == item)
        {
            countered_by(g, q, item, it.controller, g.perm(gm).cd);
        }
        return Ok(());
    }
    let Some(c) = g.player(q).hand.iter().copied().find(|&x| &*g.db.get(x).name == "Tishana's Tidebinder") else {
        return Ok(());
    };
    if g.humans.get(q).is_some() || !castable(g, q, c, "hand") || !can_pay_cost(g, q, c) {
        return Ok(());
    }
    if !pay_cost(g, q, c)? {
        return Ok(());
    }
    remove_card(&mut g.player_mut(q).hand, c);
    crate::glog!(g, "    {} flashes in Tishana's Tidebinder: {} is countered", pname(g, q), it.name);
    let Some((q, _)) = crate::engine::stack::cast_window(g, q, c, "hand", Ctx::default(), 4.0, vec![])? else {
        return Ok(());
    };
    let tb = enter(g, q, c, Enter { was_cast: true, ..Enter::default() })?;
    if g.stack.iter().any(|x| x.id == item) {
        countered_by(g, q, item, it.controller, Some(c));
        if let Some(src) = it.ctx.source
            && g.perm(src).on_bf
            && (g.is_creature(src)
                || crate::engine::values::ptypes(g, src).has(Types::union(Types::ARTIFACT, Types::PLANESWALKER)))
        {
            bind(g, tb, src);
        }
    }
    Ok(())
}

/// Tidebinder `tb` takes m's abilities for as long as it stays on the battlefield
fn bind(g: &mut Game, tb: PermId, m: PermId) {
    crate::engine::chars::remove_abilities(g, m);
    let at = g.perm(m).loss_time;
    g.perm_mut(tb).data.set(DataKey::Bound, Val::List(vec![Val::Perm(m), Val::Int(at)]));
}

/// the permanent whose abilities `tb` has taken, and when it took them
pub(crate) fn binding(g: &Game, tb: PermId) -> Option<(PermId, i64)> {
    match g.perm(tb).data.get(DataKey::Bound) {
        Some(Val::List(v)) => match (v.first(), v.get(1)) {
            (Some(&Val::Perm(m)), Some(&Val::Int(at))) => Some((m, at)),
            _ => None,
        },
        _ => None,
    }
}

/// the bound permanent gets its abilities back when Tidebinder leaves, unless something else still takes them
fn tide_free(g: &mut Game, _src: Src, m: PermId) -> Res {
    if let Some((b, _)) = binding(g, m) {
        crate::engine::chars::abilities_return(g, b, m);
    }
    Ok(())
}

// ======================================================== Tyvar the Bellicose: counters on mana creatures
/// creatures that tap for mana get that many +1/+1 counters (once each turn)
fn tyvar(g: &mut Game, src: Src, p: PlayerId, m: PermId, amt: u32) -> Res {
    if g.perm(src).owner == p && g.is_creature(m) && once_per_turn(g, p, intern(&format!("tyvar{}", m.0))) {
        repl::put_plus(g, m, amt as i32);
    }
    Ok(())
}

// ======================================================== phase 6: the rest of partials.py
fn opt_ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

fn opt_plan(utility: f64, label: String, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Plan { f, arg }) }
}

/// cardimpl.count_type: p's permanents (not phased out) of subtype t
fn count_type(g: &Game, p: PlayerId, t: &str) -> usize {
    g.player(p).perms.iter().filter(|&&m| !g.perm(m).phased && has_type(g, m, t)).count()
}

fn creatures_of(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect()
}

fn opp_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.opps(p).flat_map(|q| g.player(q).perms.iter().copied()).filter(|&m| g.is_creature(m)).collect()
}

fn data_val(g: &Game, m: PermId, k: DataKey) -> Option<&Val> {
    g.perm(m).data.get(k)
}

// ======================================================== Archangel Avacyn
/// Full: transforms at the next upkeep after a non-Angel creature of yours dies
fn avacyn_flag(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(src).owner;
    if m != src
        && g.perm(m).owner == o
        && g.is_creature(m)
        && !has_type(g, m, "angel")
        && !g.perm(src).data.truthy(DataKey::Flipped)
    {
        if !trigger_window(g, o, Some(src), "transform at the next upkeep", Some(2.0))? {
            return Ok(());
        }
        g.perm_mut(src).data.set(DataKey::Flip, Val::Bool(true));
    }
    Ok(())
}

/// 3 damage to each other creature and each opponent; 6/5
fn avacyn_flip(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let d = &g.perm(src).data;
    if !d.truthy(DataKey::Flip) || d.truthy(DataKey::Flipped) {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "transform: 3 damage to each other creature and each opponent", Some(6.0))? {
        g.perm_mut(src).data.set(DataKey::Flip, Val::Bool(false));
        return Ok(());
    }
    if !on(g, o, src) {
        return Ok(());
    }
    let x = g.perm_mut(src);
    x.data.set(DataKey::Flip, Val::Bool(false));
    x.data.set(DataKey::Flipped, Val::Bool(true));
    x.pow = 6;
    x.tgh = 5;
    crate::glog!(g, "    Archangel Avacyn transforms: 3 damage to each other creature and each opponent");
    let hits: Vec<(PermId, i32)> =
        g.players.iter().flat_map(|q| q.perms.iter().filter(|&&m| m != src).map(|&m| (m, 3))).collect();
    let ll = crate::engine::life::has_lifelink(g, src);
    let mut dealt = 0;
    crate::engine::removal::at_once(g, |g| {
        dealt = crate::engine::life::damage_creatures(g, o, Some(src), &hits)?;
        let prev = g.damage_src.replace(src);
        for q in g.opps(o).collect::<Vec<_>>() {
            dealt = dealt.saturating_add(crate::engine::life::lose_life_dealt(g, q, 3, Some(o), "burn", Some(true))?);
        }
        g.damage_src = prev;
        Ok(())
    })?;
    crate::engine::life::lifelink(g, src, ll, dealt)?;
    check_state(g)
}

// ======================================================== Archfiend of Sorrows: unearth
/// unearth {3}{B}{B} when it would wipe small creatures (hasty, exiled at end of turn)
fn archfiend_unearth(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !can_pay(g, p, 3, "BB", false) {
        return Ok(vec![]);
    }
    let small = opp_creatures(g, p).into_iter().filter(|&m| etgh(g, m) <= 2).map(|m| pval(g, m)).psum();
    if small < 5.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt::uses(
        small / 3.0,
        "unearth Archfiend of Sorrows".into(),
        crate::hooks::CardUse::SorceryAbility,
        archfiend_go,
        c.0 as i64,
    )])
}

pub(crate) fn archfiend_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) || !can_pay(g, p, 3, "BB", false) {
        return Ok(false);
    }
    if !pay(g, p, 3, "BB", false)?.ok() {
        return Ok(false);
    }
    crate::engine::stack::ability_run(g, p, None, Some(c), "unearth", None, None, |g| {
        if !remove_card(&mut g.player_mut(p).gy, c) {
            return Ok(());
        }
        let m = enter(g, p, c, Enter::default())?;
        let x = g.perm_mut(m);
        x.sick = false;
        x.data.set(DataKey::Unearth, Val::Bool(true));
        crate::glog!(g, "  {} unearths Archfiend of Sorrows", pname(g, p));
        Ok(())
    })?;
    Ok(true)
}

fn archfiend_exile(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if g.perm(src).data.truthy(DataKey::Unearth) && on(g, o, src) {
        if !trigger_window(g, o, Some(src), "exile it (unearth)", Some(2.0))? || !on(g, o, src) {
            return Ok(());
        }
        leave(g, src)?;
        let cd = g.perm(src).cd.unwrap();
        let pl = g.player_mut(o);
        remove_card(&mut pl.gy, cd);
        pl.exile.push(cd);
        crate::engine::zones::exiled_from_bf(g, src, None)?;
    }
    Ok(())
}

// ======================================================== Aven Mindcensor: searches see the top four
/// Full: opponents searching their library search only the top four cards
fn mindcensor(g: &Game, src: Src, searcher: PlayerId) -> Option<u32> {
    if searcher != g.perm(src).owner { Some(4) } else { None }
}

// ======================================================== Bloodline Keeper // Lord of Lineage
const KEEPER: &str = "Bloodline Keeper // Lord of Lineage";

/// Full: {T}: 2/2 flying Vampire; {B}: transform with five Vampires (Lord of Lineage: other Vampires +2/+2, still
/// makes Vampires)
fn keeper(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post.is_none() {
        return Ok(vec![]);
    }
    let mut o = vec![];
    if !g.perm(src).tapped && !g.perm(src).sick {
        o.push(opt_ability(2.0, "Bloodline Keeper token".into(), src, keeper_tok, 0));
    }
    if !g.perm(src).data.truthy(DataKey::Lord) && count_type(g, p, "vampire") >= 5 && can_pay(g, p, 0, "B", false) {
        o.push(opt_ability(4.0, "transform Bloodline Keeper".into(), src, keeper_flip, 0));
    }
    Ok(o)
}

fn keeper_tok(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if ability_window(g, p, Some(src), "a 2/2 flying Vampire", None, None)? {
        let spec =
            Tokens { fly: true, color: Some(Colors::from_letters("B")), types: vec!["vampire"], ..Tokens::new(1, 2) };
        make_tokens(g, p, spec)?;
    }
    Ok(true)
}

fn keeper_flip(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 0, "B", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "B", false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "transform", None, None)? || !on(g, p, src) {
        return Ok(true);
    }
    let x = g.perm_mut(src);
    x.data.set(DataKey::Lord, Val::Bool(true));
    x.pow = 5;
    x.tgh = 5;
    crate::glog!(g, "  {} transforms Bloodline Keeper into Lord of Lineage", pname(g, p));
    Ok(true)
}

/// common.SELF_PT['Bloodline Keeper // Lord of Lineage']: (0, 0)
fn keeper_pt(_g: &Game, _p: PlayerId, _m: PermId) -> (i32, i32) {
    (0, 0)
}

fn keeper_on(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.selfpt = true;
        g.lineage = true;
    }
    Ok(())
}

/// partials.lineage_bonus: Lord of Lineage: other Vampires its controller controls get +2/+2
pub fn lineage_bonus(g: &Game, m: PermId) -> i32 {
    if !g.lineage || !g.is_creature(m) {
        return 0;
    }
    let o = g.perm(m).owner;
    let n = g
        .player(o)
        .perms
        .iter()
        .filter(|&&x| x != m && name_of(g, x) == KEEPER && g.perm(x).data.truthy(DataKey::Lord) && !g.perm(x).phased)
        .count() as i32;
    if n != 0 && has_type(g, m, "vampire") { 2 * n } else { 0 }
}

// ======================================================== Chain of Vapor
fn prio_0(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

/// who controls permanent m now (the player whose list holds it)
fn controller_of(g: &Game, m: PermId) -> PlayerId {
    g.players.iter().find(|pl| pl.perms.contains(&m)).map_or(g.perm(m).owner, |pl| pl.id)
}

/// Full: bounces a nonland permanent; its controller may sacrifice a land to copy it, and so may the controller of
/// the copy's target, and so on down the chain
fn chain(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    let ctrl = controller_of(g, t);
    let mv = g.perm(t).cd.map(|_| crate::engine::values::mv_of(g, t));
    apply_removal(g, Some(p), t, "bounce", None)?;
    // an AI that bounced its own permanent on its own turn is re-casting it: the copy may re-cast another
    let recast = if ctrl == p && g.active == Some(p) { mv } else { None };
    chain_links(g, ctrl, recast)?;
    Ok("gy")
}

/// "that permanent's controller may sacrifice a land of their choice. If the player does, they may copy this spell and
/// may choose a new target for that copy." Each copy's new target's controller gets the same offer in turn. Every link
/// costs a land, so the chain ends (the cap is only a guard).
fn chain_links(g: &mut Game, first: PlayerId, recast: Option<u32>) -> Res {
    let (mut who, mut recast) = (first, recast);
    for _ in 0..40 {
        let next = if crate::human::is_human(g, who) { chain_person(g, who)? } else { chain_ai(g, who, recast)? };
        let Some(r) = next else { break };
        (who, recast) = (r, None);
    }
    Ok(())
}

/// an AI's copy of Chain of Vapor: it sacrifices a land only with lands to spare (five or more) and a worthwhile new
/// target: an opponent's key permanent (value 5 or more, the highest), else, when it just bounced its own permanent on
/// its own turn to re-cast it, another of its own permanents with an enter effect that it can afford to re-cast too.
/// Returns the controller of the copy's target (who is offered a copy next), None if it didn't copy.
fn chain_ai(g: &mut Game, c: PlayerId, recast: Option<u32>) -> Res<Option<PlayerId>> {
    if g.player(c).lands.len() < 5 {
        return Ok(None);
    }
    let mut back = best_opp_nonland(g, c, |_, _| true).filter(|&b| pval(g, b) >= 5.0);
    if back.is_none()
        && let Some(mv) = recast
    {
        let room = total_mana(g, c, false);
        let own: Vec<PermId> = g
            .player(c)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                let x = g.perm(m);
                x.on_bf
                    && !x.phased
                    && x.cd.is_some_and(|cd| {
                        g.db.get(cd).cmc + mv <= room && g.registry.get(cd).is_some_and(|i| i.etb.is_some())
                    })
            })
            .collect();
        back = max_by(&own, |m| pval(g, m));
    }
    let Some(back) = back else { return Ok(None) };
    let lands = g.player(c).lands.clone();
    let l = first_min(&lands, |l| {
        let x = g.perm(l);
        (g.db.get(x.card()).tags.str(Tag::C).map_or(0, |s| s.chars().count()), !x.tapped)
    })
    .unwrap();
    crate::glog!(g, "    {} copies Chain of Vapor, targeting {}", pname(g, c), g.perm(back).name);
    super::t3_korvold::sac_given_land(g, c, l)?;
    let r = controller_of(g, back);
    apply_removal(g, Some(c), back, "bounce", None)?;
    Ok(Some(r))
}

/// Chain of Vapor for a person: "that permanent's controller may sacrifice a land of their choice. If the player does, they
/// may copy this spell and may choose a new target for that copy." The copy bounces another nonland permanent; its
/// controller is returned (they are offered a copy next).
fn chain_person(g: &mut Game, q: PlayerId) -> Res<Option<PlayerId>> {
    if crate::impls::lands::present(g, q).is_empty() {
        return Ok(None);
    }
    if !crate::human::choices::yes_no(g, q, "Chain of Vapor: sacrifice a land to copy it?")? {
        return Ok(None);
    }
    let lands = crate::impls::lands::present(g, q);
    let Some(l) =
        crate::human::cards::pick_perm(g, q, "choose", "Chain of Vapor: sacrifice which land?", &lands, None)?
    else {
        return Ok(None);
    };
    let cd = g.perm(l).card();
    crate::glog!(g, "    {} sacrifices {} to copy Chain of Vapor", pname(g, q), g.db.get(cd).name);
    super::lands::sac_land(g, q, l)?;
    let cands: Vec<PermId> = g
        .players
        .iter()
        .filter(|pl| pl.alive)
        .flat_map(|pl| pl.perms.iter().copied())
        .filter(|&m| g.perm(m).on_bf && g.perm(m).cd.is_some() && !(g.perm(m).owner != q && untargetable(g, m)))
        .collect();
    if cands.is_empty() {
        return Ok(None);
    }
    let Some(back) = crate::human::cards::pick_perm(
        g,
        q,
        "target",
        "Chain of Vapor: the copy returns which nonland permanent to its owner's hand?",
        &cands,
        Some("don't copy it"),
    )?
    else {
        return Ok(None);
    };
    crate::glog!(g, "    {} copies Chain of Vapor, targeting {}", pname(g, q), g.perm(back).name);
    let r = controller_of(g, back);
    apply_removal(g, Some(q), back, "bounce", None)?;
    Ok(Some(r))
}

// ======================================================== Coat of Arms
fn coat_on(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.coat = true;
        g.selfpt = true;
    }
    Ok(())
}

/// partials._ctypes: a creature's creature types
fn ctypes(g: &Game, m: PermId) -> Vec<Sym> {
    let card_type = |t: &Sym| matches!(*t, "aura" | "equipment" | "land" | "artifact" | "enchantment");
    crate::engine::chars::subtypes(g, m).into_iter().filter(|t| !card_type(t)).collect()
}

/// partials.coat_bonus: Coat of Arms: +1/+1 per other creature sharing a creature type (cached per battlefield
/// version, as Python's `g.coat_cache`)
pub fn coat_bonus(g: &Game, m: PermId) -> i32 {
    if !g.coat || !g.is_creature(m) {
        return 0;
    }
    let ver = g.bf_ver;
    let fresh = matches!(&*g.coat_cache.borrow(), Some((v, _)) if *v == ver);
    if !fresh {
        let coats = g
            .players
            .iter()
            .flat_map(|q| q.perms.iter())
            .filter(|&&x| name_of(g, x) == "Coat of Arms" && !g.perm(x).phased)
            .count() as i32;
        let cs: Vec<PermId> = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().copied())
            .filter(|&x| g.is_creature(x) && !g.perm(x).phased)
            .collect();
        let types: Vec<Vec<Sym>> = cs.iter().map(|&x| ctypes(g, x)).collect();
        let mut bonus = vec![];
        if coats != 0 {
            for (i, &x) in cs.iter().enumerate() {
                let tx = &types[i];
                let n = if tx.is_empty() {
                    0
                } else {
                    coats * (0..cs.len()).filter(|&j| j != i && types[j].iter().any(|t| tx.contains(t))).count() as i32
                };
                bonus.push((x, n));
            }
        }
        *g.coat_cache.borrow_mut() = Some((ver, bonus));
    }
    let cache = g.coat_cache.borrow();
    cache.as_ref().unwrap().1.iter().find(|x| x.0 == m).map_or(0, |x| x.1)
}

// ======================================================== Conduit of Worlds
/// {T}: cast a nonland permanent card from your graveyard if you haven't cast a spell this turn (sorcery)
fn conduit(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post != Some(false) || g.perm(src).tapped || casts_this_turn(g, p) != 0 {
        return Ok(vec![]);
    }
    let cs: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).perm && !g.db.get(c).land && castable(g, p, c, "gy") && can_pay_cost(g, p, c))
        .collect();
    let Some(c) = first_max(&cs, |c| (card_worth(g, p, c, false), g.db.get(c).cmc)) else { return Ok(vec![]) };
    let label = format!("Conduit of Worlds ({})", g.db.get(c).name);
    Ok(vec![opt_ability(1.0 + card_worth(g, p, c, false) / 20.0, label, src, conduit_go, c.0 as i64)])
}

fn conduit_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    // (the activation costs {T} only: whether the card can be paid for and cast is asked as the ability resolves)
    if g.perm(src).tapped || !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    if !crate::impls::line_check::instant_speed_ok(g, p) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let label = format!("cast {} from the graveyard", g.db.get(c).name);
    if !ability_window(g, p, Some(src), &label, None, None)? || !g.player(p).gy.contains(&c) {
        return Ok(true);
    }
    let cast = crate::engine::cast::cast_held(g, p, c, "gy", "gy", Ctx::default(), |h| {
        let paid = pay_cost(h, p, c)?;
        if paid {
            crate::glog!(h, "  {} casts {} from the graveyard with Conduit of Worlds", pname(h, p), h.db.get(c).name);
        }
        Ok(paid)
    })?;
    // (activated and resolved: the Conduit stays tapped whether or not the card could be cast)
    if cast.was_cast() {
        g.player_mut(p).conduit_lock = Some(g.turn_stamp()); // "if you do"
    }
    Ok(true)
}

fn conduit_lock(g: &Game, src: Src, caster: PlayerId, _c: CardId, _zone: Sym) -> bool {
    !(caster == g.perm(src).owner && g.player(caster).conduit_lock == Some(g.turn_stamp()))
}

// ======================================================== Conspicuous Snoop
/// Full: casts Goblins from the top of the library; gains the activated abilities of a Goblin on top
fn snoop(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || g.player(p).library.is_empty() {
        return Ok(vec![]);
    }
    let top = *g.player(p).library.last().unwrap();
    let d = g.db.get(top);
    let goblin = d.has_subtype("goblin");
    let mut o = vec![];
    if post == Some(false) && goblin && d.creature && can_pay_cost(g, p, top) && castable(g, p, top, "lib") {
        let label = format!("Snoop: cast {}", d.name);
        o.push(opt_ability(2.0 + card_worth(g, p, top, false) / 20.0, label, src, snoop_go, top.0 as i64));
    }
    // a Snoop on top has no other abilities than this one (borrowing it would call snoop on itself forever)
    if goblin
        && &*d.name != "Conspicuous Snoop"
        && let Some(f) = g.registry.get(top).and_then(|i| i.options)
    {
        o.extend(f(g, src, p, post)?);
    }
    Ok(o)
}

fn snoop_go(g: &mut Game, _src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let top = CardId(arg as u16);
    if g.player(p).library.last() != Some(&top) || !can_pay_cost(g, p, top) || !castable(g, p, top, "lib") {
        return Ok(false);
    }
    let cast = crate::engine::cast::cast_held(g, p, top, "lib", "lib", Ctx::default(), |h| {
        h.player_mut(p).library.pop();
        if !pay_cost(h, p, top)? {
            h.player_mut(p).library.push(top); // unpaid: it stays on top
            return Ok(false);
        }
        crate::glog!(h, "  {} casts {} from the top of the library (Snoop)", pname(h, p), h.db.get(top).name);
        Ok(true)
    })?;
    Ok(cast.was_cast())
}

// ======================================================== Crypt Ghast: extort
/// partials.extort: whenever you cast a spell, pay {B} (with spare mana): each opponent loses 1, you gain that much
fn extort(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    if caster != g.perm(src).owner || g.perm(src).phased {
        return Ok(());
    }
    // ({W/B}; the AI only with mana to spare)
    let ok = |g: &Game| {
        (crate::human::is_human(g, caster) || total_mana(g, caster, false) >= 3)
            && (could_pay(g, caster, 0, "B") || could_pay(g, caster, 0, "W"))
    };
    if ok(g) {
        if !trigger_window(g, caster, Some(src), "extort", None)? {
            return Ok(());
        }
        if !ok(g) || may_pay(g, caster, &[(0, "B"), (0, "W")], "extort")?.is_none() {
            return Ok(());
        }
        let mut n = 0;
        for q in g.opps(caster).collect::<Vec<_>>() {
            lose_life(g, q, 1, Some(caster), "drain", None)?;
            n += 1;
        }
        gain(g, caster, n)?;
    }
    Ok(())
}

// ======================================================== delve: Dig Through Time, Treasure Cruise; Draco
thread_local! {
    /// the (player, card) pairs whose delve count is being worked out on this thread
    static DELVING: std::cell::RefCell<Vec<(PlayerId, CardId)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// partials.delve_count: the generic mana delve pays (the graveyard cards not worth keeping). A delve card in the
/// graveyard of a deck whose priority asks cost_of (Jodah's) prices itself (card_worth -> deck prio -> cost_of ->
/// delve_count -> card_worth of the same card), which recursed until the stack overflowed (Jodah vs T4, seed 500501,
/// a Treasure Cruise Jodah cast with Yuriko's Dauthi Voidwalker in a search playout): a card already being priced on
/// this thread counts no delve. Only that endless case changes; every count that finished before is the same.
pub fn delve_count(g: &Game, p: PlayerId, c: CardId) -> i32 {
    if DELVING.with(|s| s.borrow().contains(&(p, c))) {
        return 0;
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            DELVING.with(|s| s.borrow_mut().pop());
        }
    }
    DELVING.with(|s| s.borrow_mut().push((p, c)));
    let _done = Done; // pops on return and on a caught panic
    let fodder = g
        .player(p)
        .gy
        .iter()
        .filter(|&&x| x != c && (crate::human::is_human(g, p) || card_worth(g, p, x, true) < 20.0))
        .count();
    // it pays the generic part of the total cost, a tax or a minimum included (CR 702.66a): read with no delve
    let total = crate::engine::mana::cost_of(g, p, c).generic();
    (total as usize).min(fodder) as i32
}

/// the cards whose `self_cost` is delve: a way of paying the total cost that comes after the Trinisphere minimum, not a cost
/// reduction that comes before it (702.66a)
pub(crate) fn is_delve_card(name: &str) -> bool {
    matches!(name, "Treasure Cruise" | "Dig Through Time" | "Temporal Trespass")
}

pub(crate) fn delve_cost(g: &Game, p: PlayerId, c: CardId) -> i32 {
    -delve_count(g, p, c)
}

/// Full: delve (exiles the least useful graveyard cards); draw three
fn cruise(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    draw(g, p, 3, false)?;
    Ok("gy")
}

fn prio_48(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    48
}

/// Full: delve; look at the top seven, keep the best two, the rest on the bottom
fn dig(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let top = crate::ai::topdeck::look(g, p, 7);
    let w: Vec<f64> = top.iter().map(|&x| -crate::ai::topdeck::desire(g, p, x)).collect();
    let mut idx: Vec<usize> = (0..top.len()).collect();
    idx.sort_by(|&a, &b| w[a].partial_cmp(&w[b]).unwrap_or(std::cmp::Ordering::Equal)); // stable
    let top: Vec<CardId> = idx.into_iter().map(|i| top[i]).collect();
    let pl = g.player_mut(p);
    for &x in top.iter().take(2) {
        pl.hand.push(x);
        pl.seen.insert(x);
    }
    pl.library.splice(0..0, top.iter().skip(2).copied());
    Ok("gy")
}

fn prio_50(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    50
}

/// partials.domain: the basic land types among p's lands
pub fn domain(g: &Game, p: PlayerId) -> i32 {
    const BASIC: [(&str, &str); 5] = [
        ("plains", "Plains"),
        ("island", "Island"),
        ("swamp", "Swamp"),
        ("mountain", "Mountain"),
        ("forest", "Forest"),
    ];
    BASIC
        .iter()
        .filter(|(t, n)| {
            crate::impls::lands::controlled(g, p).any(|l| {
                let d = g.db.get(g.perm(l).card());
                &*d.name == *n || d.has_subtype(t)
            })
        })
        .count() as i32
}

fn draco_cost(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    -2 * domain(g, p)
}

/// Full: upkeep: pay {10} minus {2} per basic land type or sacrifice it
fn draco_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "sacrifice Draco unless you pay", None)? || !on(g, p, src) {
        return Ok(());
    }
    let n = (10 - 2 * domain(g, p)).max(0) as u32;
    let paid = if crate::human::is_human(g, p) {
        crate::human::choices::pay_tax(g, p, n, "Draco (or sacrifice it)")?
    } else {
        can_pay(g, p, n, "", false) && pay(g, p, n, "", false)?.ok()
    };
    if !paid && on(g, p, src) {
        crate::glog!(g, "    {} sacrifices Draco", pname(g, p));
        die(g, src, "sac")?;
    }
    Ok(())
}

/// a Yuriko deck keeps Draco for the reveal
fn draco_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if crate::ai::topdeck::mv_mode(g, p) { 0 } else { 50 }
}

// ======================================================== Enter the Infinite
/// Full: draws the library, puts the best card for next turn on top, no maximum hand size until your next turn
fn eti(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = g.player(p).library.len() as u32;
    draw(g, p, n, false)?;
    let hand = g.player(p).hand.clone();
    if let Some(x) = max_by(&hand, |x| card_worth(g, p, x, false)) {
        let pl = g.player_mut(p);
        remove_card(&mut pl.hand, x);
        pl.library.push(x);
    }
    let pl = g.player_mut(p);
    pl.nomax_turn = Some(pl.turns);
    Ok("gy")
}

fn prio_70(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    70
}

// ======================================================== Faerie Mastermind
/// Full: draws when an opponent draws their second card each turn
fn mastermind(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if p == o || !g.player(p).alive || g.player(p).draw_n != 2 {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "draw a card", None)? {
        return Ok(());
    }
    let key = intern(&format!("mastermind{}{}", src.0, g.player(p).key));
    if once_per_turn(g, o, key) {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

// ======================================================== Gitaxian Probe: Phyrexian mana
/// Full: {U} or 2 life; draw a card (looking at a hand has no effect in the sim). The {U/P} is part of the cost, paid
/// with mana or life as the spell is cast (`cardcode::cast_option`, `human::specs`)
fn probe(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    draw(g, p, 1, false)?;
    Ok("gy")
}

/// Gitaxian Probe: cast for value (40) unless a Doomsday pile is being played (the pile line casts it itself)
fn prio_40(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if crate::impls::doomsday::active(g, p) { 0 } else { 40 }
}

// ======================================================== Gix, Yawgmoth Praetor
fn gix_target(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let black = crate::cards::Colors::from_letters("B");
    first_max(&crate::engine::values::target_opponents(g, p, black), |q| g.player(q).library.len())
}

/// Full: {4}{B}{B}{B}, discard X cards: plays the top X of an opponent's library free. The AI discards the cards of little
/// use and the cards a discard payoff pays for (`gix_outlets::gix_discards`): ONE discard event, whose payoffs resolve
/// before the ability. The spells stay that opponent's (their graveyard afterwards); a land played this way counts as
/// yours when it leaves (lands have one owner field, which is also their controller).
fn gix(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post != Some(false) || !can_pay(g, p, 4, "BBB", false) {
        return Ok(vec![]);
    }
    let junk = super::gix_outlets::gix_discards(g, p);
    if junk.len() < 2 {
        return Ok(vec![]);
    }
    let Some(q) = gix_target(g, p).filter(|&q| g.player(q).library.len() >= junk.len()) else { return Ok(vec![]) };
    let _ = q;
    Ok(vec![opt_ability(1.0 + 0.8 * junk.len() as f64, "Gix (discard X)".into(), src, gix_go, 0)])
}

fn gix_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let junk = super::gix_outlets::gix_discards(g, p);
    let Some(q) = gix_target(g, p) else { return Ok(false) };
    if !can_pay(g, p, 4, "BBB", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_keeping_cards(g, p, 4, "BBB", &junk)? {
        return Ok(false);
    }
    discard_cards(g, p, &junk)?; // one discard event: the payoffs resolve here, before the ability
    let label = format!("exile the top {} of a library", junk.len());
    if !ability_window(g, p, Some(src), &label, Some(6.0), None)? {
        return Ok(true);
    }
    let mut top = vec![];
    for _ in 0..junk.len().min(g.player(q).library.len()) {
        top.push(g.player_mut(q).library.pop().unwrap());
    }
    crate::glog!(g, "  {} activates Gix: exiles {} cards of {}", pname(g, p), top.len(), pname(g, q));
    for c in top {
        let is_land = g.db.get(c).land;
        // a land: played only in its controller's own turn with the land drop unused (the other lands stay exiled);
        // a spell: cast with X = 0
        let land_ok = g.active == Some(p)
            && g.player(p).lands_played < 1 + cardcode::extra_lands(g, p) + g.player(p).extra_land_now;
        if is_land && land_ok {
            crate::engine::turn::play_land_card(g, p, c, "plays (Gix)")?;
        } else {
            let ctx = Ctx { owner: Some(q), ..Ctx::default() };
            // a land that cannot be played, and a spell that is not cast, stay exiled
            let cast =
                !is_land
                    && !crate::engine::cast::ai_wastes_free_cast(g, p, c)
                    && crate::engine::cast::cast_held(g, p, c, "lib", "exile", ctx, |h| {
                        // (a cost increase is still paid, CR 601.2f, 118.9d)
                        Ok(crate::engine::cast::pay_free_resolving(h, p, c, "exile")?.ok())
                    })?
                    .was_cast();
            if !cast {
                g.player_mut(q).exile.push(c);
            }
        }
    }
    Ok(true)
}

// ======================================================== Goblin Cratermaker
/// Full: {1}, sacrifice: 2 damage to a creature or destroy a colorless nonland permanent
fn cratermaker(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || !can_pay(g, p, 1, "", false) {
        return Ok(vec![]);
    }
    let t1 = best_opp_creature(g, p, |g, m| etgh(g, m) <= 2);
    let t2 = best_opp_nonland(g, p, |g, m| g.perm(m).cd.is_some() && crate::engine::chars::colors(g, m).is_empty());
    let ts: Vec<PermId> = [t1, t2].into_iter().flatten().collect();
    let Some(t) = max_by(&ts, |m| pval(g, m)).filter(|&t| pval(g, t) >= 3.0) else { return Ok(vec![]) };
    let dmg = Some(t) == t1;
    let label = format!("Goblin Cratermaker -> {}", g.perm(t).name);
    Ok(vec![opt_ability(pval(g, t) - 2.0, label, src, cratermaker_go, pack(t.0, dmg as u32))])
}

fn cratermaker_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (t, dmg) = unpack(arg);
    let t = PermId(t);
    if !on(g, p, src) || !g.perm(t).on_bf || !can_pay(g, p, 1, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "", false)?.ok() {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    let label = g.perm(t).name.to_string();
    let mut t = t;
    if crate::engine::stack::ability_window_card(
        g,
        p,
        cd,
        &label,
        None,
        crate::engine::stack::aim(&mut t, move |g: &Game, n| {
            if dmg != 0 {
                g.is_creature(n)
            } else {
                crate::engine::stack::rule::nonland(g, n)
                    && crate::engine::values::colors_of(g, n) == crate::cards::Colors::NONE
            }
        }),
    )? && g.perm(t).on_bf
    {
        if dmg != 0 {
            crate::engine::life::removal_damage(g, p, Some(src), t, 2, None)?;
        } else {
            apply_removal(g, Some(p), t, "destroy", None)?;
        }
    }
    Ok(true)
}

// ======================================================== Golgari Charm
/// Full: modes: -1/-1 to all creatures (against tokens), destroy an enchantment, or regenerate your creatures in
/// response to a destroy wipe
fn golgari_charm(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    match ctx.modes.as_deref() {
        Some(&[2]) => {
            g.player_mut(p).regen_turn = Some(g.turn_stamp());
        }
        Some(&[0]) => {
            let hits: Vec<(PermId, i32)> = g.players.iter().flat_map(|q| q.perms.iter().map(|&m| (m, 1))).collect();
            crate::engine::life::shrink_creatures(g, &hits, false)?;
        }
        _ => {
            if let Some(t) = ctx.slots.iter().find_map(|x| x.0).filter(|&t| g.perm(t).on_bf) {
                apply_removal(g, Some(p), t, "destroy", Some(c))?;
            }
        }
    }
    Ok("gy")
}

/// the AI's mode as it casts Golgari Charm (`cast_mode` names it: `Ctx::mode`), and the enchantment it destroys
pub(crate) fn golgari_picks(
    g: &Game,
    p: PlayerId,
    _c: CardId,
    ctx: &Ctx,
) -> (Vec<usize>, Vec<crate::impls::slotted::Pick>) {
    match ctx.mode {
        Some("shrink") => (vec![0], vec![]),
        Some("regen") => (vec![2], vec![]),
        _ => {
            let t = best_opp_nonland(g, p, |g, m| of_type(g, m, Types::ENCHANTMENT));
            (vec![1], vec![(t, None)])
        }
    }
}

fn golgari_opts(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if !crate::engine::mana::can_pay_cast(g, p, c, 0, "BG") {
        return Ok(vec![]);
    }
    let mut o = vec![];
    let toks = opp_creatures(g, p).into_iter().filter(|&m| etgh(g, m) <= 1).map(|m| pval(g, m)).psum();
    let mine = creatures_of(g, p).into_iter().filter(|&m| etgh(g, m) <= 1).map(|m| pval(g, m)).psum();
    if toks - mine >= 5.0 {
        o.push(opt_plan(toks - mine - 2.0, "Golgari Charm (-1/-1)".into(), golgari_shrink, c.0 as i64));
    }
    if let Some(t) = best_opp_nonland(g, p, |g, m| of_type(g, m, Types::ENCHANTMENT)).filter(|&t| pval(g, t) >= 4.0) {
        o.push(opt_plan(pval(g, t) - 2.5, "Golgari Charm (enchantment)".into(), golgari_ench, c.0 as i64));
    }
    Ok(o)
}

fn golgari_shrink(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    cast_mode(g, p, CardId(arg as u16), "shrink")
}

fn golgari_ench(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    cast_mode(g, p, CardId(arg as u16), "ench")
}

/// partials._cast_mode: Golgari Charm cast for this mode
fn cast_mode(g: &mut Game, p: PlayerId, c: CardId, mode: Sym) -> Res<bool> {
    if !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") || !crate::engine::mana::can_pay_cast(g, p, c, 0, "BG") {
        return Ok(false);
    }
    let pay = |h: &mut Game| Ok(crate::engine::mana::pay_cast(h, p, c, 0, "BG")?.ok());
    let ctx = Ctx { mode: Some(mode), ..Ctx::default() };
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, pay)?.was_cast())
}

/// partials.regen_wipe: a destroy wipe is coming: Golgari Charm regenerates p's creatures
pub fn regen_wipe(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = g.player(p).hand.iter().copied().find(|&x| &*g.db.get(x).name == "Golgari Charm") else {
        return Ok(false);
    };
    if !crate::engine::mana::can_pay_cast(g, p, c, 0, "BG") || !castable(g, p, c, "hand") {
        return Ok(false);
    }
    if creatures_of(g, p).into_iter().map(|m| pval(g, m)).psum() < 8.0 {
        return Ok(false);
    }
    cast_mode(g, p, c, "regen")
}

// ======================================================== Grim Hireling: -X/-X for Treasures
/// Full: {B}, sacrifice X Treasures: -X/-X to a creature
fn hireling(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let tr = g.player(p).treasures as i32;
    if g.perm(src).owner != p || post != Some(false) || !can_pay(g, p, 0, "B", false) || tr < 1 {
        return Ok(vec![]);
    }
    let Some(t) = best_opp_creature(g, p, |g, m| etgh(g, m) <= tr).filter(|&t| pval(g, t) >= 4.0) else {
        return Ok(vec![]);
    };
    let x = etgh(g, t);
    let label = format!("Grim Hireling -> {}", g.perm(t).name);
    Ok(vec![opt_ability(pval(g, t) - 1.0 - 0.6 * x as f64, label, src, hireling_go, pack(t.0, x as u32))])
}

fn hireling_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (t, x) = unpack(arg);
    let (t, x) = (PermId(t), x as i32);
    if !g.perm(t).on_bf || (g.player(p).treasures as i32) < x || !can_pay(g, p, 0, "B", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "B", false)?.ok() {
        return Ok(false);
    }
    let pl = g.player_mut(p);
    pl.treasures = (pl.treasures as i32 - x).max(0) as u32;
    for _ in 0..x {
        if !g.hooks.is_empty() {
            fire_trigger(g, Event::Sacrifice, Call::Sacrifice { p, what: Sacrificed::Token("Treasure") })?;
        }
    }
    crate::glog!(g, "  {} sacrifices {} Treasures: {} gets -{}/-{}", pname(g, p), x, g.perm(t).name, x, x);
    let label = format!("-{x}/-{x} to {}", g.perm(t).name);
    let mut t = t;
    if !ability_window(
        g,
        p,
        Some(src),
        &label,
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::creature),
    )? || !g.perm(t).on_bf
    {
        return Ok(true);
    }
    if !untargetable(g, t) && crate::engine::ward::pay_ward(g, p, t)? {
        super::common::eot(g, t, -x, -x);
        if etgh(g, t) <= 0 {
            die(g, t, "sba")?;
        }
    }
    Ok(true)
}

// ======================================================== Hope of Ghirapur
pub(crate) fn hope_hit(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a == src {
        let now = turn_now(g);
        g.perm_mut(src).data.set(DataKey::Hit, Val::List(vec![now, Val::Player(d)]));
    }
    Ok(())
}

/// Full: after it connects, sacrificed to stop that player casting noncreature spells until your next turn
fn hope_sac(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post != Some(true) {
        return Ok(vec![]);
    }
    let Some(Val::List(hit)) = data_val(g, src, DataKey::Hit) else { return Ok(vec![]) };
    let (Val::Stamp(st), Val::Player(d)) = (&hit[0], &hit[1]) else { return Ok(vec![]) };
    let (st, d) = (*st, *d);
    if st != g.turn_stamp() || !g.player(d).alive || g.player(d).hand.len() < 3 {
        return Ok(vec![]);
    }
    let u = 1.0 + 0.2 * g.player(d).hand.len() as f64;
    Ok(vec![opt_ability(u, "Hope of Ghirapur".into(), src, hope_go, d.0 as i64)])
}

fn hope_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let d = PlayerId(arg as u8);
    if !on(g, p, src) {
        return Ok(false);
    }
    die(g, src, "sac")?;
    crate::glog!(g, "  {} sacrifices Hope of Ghirapur: {} can't cast noncreature spells", pname(g, p), pname(g, d));
    let cd = g.perm(src).cd.unwrap();
    let label = format!("{} can't cast noncreature spells", pname(g, d));
    if crate::engine::stack::ability_window_card(g, p, cd, &label, None, None)? {
        let t = g.player(p).turns;
        crate::engine::cast::add_cast_lock(
            g,
            d,
            crate::state::LockKind::Noncreature,
            crate::state::LockEnd::TurnOf(p, t), // until Hope's controller's next turn
        );
    }
    Ok(true)
}

// ======================================================== Hunter's Insight
/// Full: cast before combat on the creature most likely to connect: its combat damage to a player draws that many
fn insight(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.host {
        g.player_mut(p).insight = Some((g.turn_stamp(), t));
    }
    Ok("gy")
}

fn insight_opt(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !crate::engine::mana::can_pay_cast(g, p, c, 2, "G") {
        return Ok(vec![]);
    }
    let good: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.sick && !x.tapped && !x.noatk
        })
        .filter(|&m| super::lands::open_attack(g, p, epow(g, m), g.perm(m).fly))
        .collect();
    let Some(t) = max_by(&good, |m| epow(g, m) as f64).filter(|&t| epow(g, t) >= 3) else { return Ok(vec![]) };
    let label = format!("Hunter's Insight on {}", g.perm(t).name);
    Ok(vec![opt_plan(1.0 + 0.5 * epow(g, t) as f64, label, insight_go, pack(c.0 as u32, t.0))])
}

fn insight_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = unpack(arg);
    let (c, t) = (CardId(c as u16), PermId(t));
    if !g.player(p).hand.contains(&c)
        || !on(g, p, t)
        || !castable(g, p, c, "hand")
        || !crate::engine::mana::can_pay_cast(g, p, c, 2, "G")
    {
        return Ok(false);
    }
    let pay = |h: &mut Game| Ok(crate::engine::mana::pay_cast(h, p, c, 2, "G")?.ok());
    let ctx = Ctx { host: Some(t), ..Ctx::default() };
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, pay)?.was_cast())
}

/// partials.insight_draw: the creature Hunter's Insight was cast on deals combat damage to a player: draw that many
pub fn insight_draw(g: &mut Game, p: PlayerId, a: PermId, dmg: i32) -> Res {
    if let Some((st, m)) = g.player(p).insight
        && st == g.turn_stamp()
        && m == a
        && dmg > 0
    {
        draw(g, p, dmg as u32, false)?;
        crate::glog!(g, "    Hunter's Insight: {} draws {}", pname(g, p), dmg);
    }
    Ok(())
}

// ======================================================== Lim-Dûl's Vault
fn vault_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if crate::ai::plans::wish_list(g, p).is_empty() { 0 } else { 45 }
}

/// Full: digs five at a time for 1 life each until a wanted card turns up, then stacks it on top
fn vault(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let person = crate::human::is_human(g, p);
    let wish = crate::ai::plans::wish_list(g, p);
    let mut digs = 0;
    loop {
        g.tick()?;
        let top = crate::ai::topdeck::look(g, p, 5);
        if top.is_empty() {
            return Ok("gy");
        }
        let repeat = crate::engine::mana::can_pay_life(g, p, 1)
            && if person {
                let names = top.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ");
                crate::human::choices::yes_no(
                    g,
                    p,
                    &format!(
                        "Lim-Dûl's Vault: {names}. Would you pay 1 life to put these on the bottom and look again?"
                    ),
                )?
            } else {
                digs < 5
                    && !top.iter().any(|x| wish.contains(x))
                    && g.player(p).life > 15
                    && g.player(p).library.len() >= 5
            };
        let mut left = top;
        let mut order = vec![];
        if person {
            while left.len() >= 2 {
                let labels = left.iter().map(|&c| crate::human::choices::card_label(g, c)).collect::<Vec<_>>();
                let place = if repeat { "bottom" } else { "top" };
                let k = crate::human::choices::choose_one(
                    g,
                    p,
                    "choose",
                    &format!("Lim-Dûl's Vault: which card goes on the {place} next ({} cards left)?", left.len()),
                    &labels,
                )?;
                order.push(left.remove(k));
            }
        }
        order.extend(left);
        if repeat {
            // The cost and the bottom order are chosen before anything is paid.
            lose_life(g, p, 1, Some(p), "other", Some(false))?;
            g.player_mut(p).library.splice(0..0, order);
            digs += 1;
        } else {
            shuffle_only(g, p);
            if person {
                g.player_mut(p).library.extend(order.into_iter().rev());
            } else {
                crate::ai::topdeck::arrange(g, p, &order);
            }
            return Ok("gy");
        }
    }
}

// ======================================================== Loran of the Third Path
/// how much one more card is worth to x: most with an empty hand and the mana to cast it, little with a full hand
/// (it will be discarded) or few lands, and negative for a library about to run out
fn card_use(g: &Game, x: PlayerId) -> f64 {
    let pl = g.player(x);
    if !crate::ai::guards::may_draw_keeping(g, x, 1, 7) {
        return -2.0;
    }
    let base = match pl.hand.len() {
        0..=2 => 1.0,
        3..=4 => 0.8,
        5..=6 => 0.5,
        _ => 0.1,
    };
    base * (pl.lands.len().min(6) as f64 / 6.0).max(0.3)
}

/// Full: {T}: you and target opponent each draw. The AI uses it only in the end-of-turn window before its own turn, an
/// opponent's end step: Loran untaps at once in its own untap step, so the draw costs nothing (a use in its own turn
/// would leave it tapped through every opponent's turn, no blocker, and still untap at the same time). The target is
/// the opponent (not hexproof) an extra card helps least (`card_use`: the fullest hand, the fewest lands, a library
/// nearly out) with a little weight on how threatening it is; it needs a library of 8 or more of its own and a hand
/// below 7, and an extra card worth at least as much to it as to the opponent.
fn loran(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post.is_some() || g.perm(src).tapped || g.perm(src).sick {
        return Ok(vec![]);
    }
    if !crate::ai::guards::may_draw_keeping(g, p, 1, 8) || g.player(p).hand.len() >= 7 {
        return Ok(vec![]);
    }
    let os = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("W"));
    let Some(q) = min_by(&os, |q| card_use(g, q) + 0.02 * threat(g, p, q)) else { return Ok(vec![]) };
    let gain = card_use(g, p) - card_use(g, q);
    if gain < 0.0 {
        return Ok(vec![]);
    }
    Ok(vec![opt_ability(0.6 + 0.2 * gain.min(2.0), "Loran draw".into(), src, loran_go, q.0 as i64)])
}

fn loran_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let q = PlayerId(arg as u8);
    if g.perm(src).tapped || !g.player(q).alive {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if ability_window(g, p, Some(src), "you and an opponent draw", None, None)? {
        draw(g, p, 1, false)?;
        draw(g, q, 1, false)?;
    }
    Ok(true)
}

// ======================================================== Massacre Girl
/// Full: menace; -1/-1 to every other creature on entry, repeated for each creature that dies
fn massacre(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "each other creature gets -1/-1, repeated", Some(6.0))? {
        return Ok(());
    }
    crate::glog!(g, "    Massacre Girl: each other creature gets -1/-1, again for every creature that dies");
    let count = |g: &Game| g.players.iter().flat_map(|q| q.perms.iter()).filter(|&&x| g.is_creature(x)).count() as i32;
    let mut shrink = 1;
    while shrink != 0 {
        let before = count(g);
        let hits: Vec<(PermId, i32)> =
            g.players.iter().flat_map(|q| q.perms.iter().filter(|&&x| x != src).map(|&x| (x, shrink))).collect();
        crate::engine::life::shrink_creatures(g, &hits, false)?;
        let after = count(g);
        shrink = before - after;
        if shrink <= 0 || after <= 1 {
            break;
        }
    }
    Ok(())
}

fn massacre_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let theirs = opp_creatures(g, p).into_iter().filter(|&m| etgh(g, m) <= 2).map(|m| pval(g, m)).psum();
    let mine = creatures_of(g, p).into_iter().map(|m| pval(g, m)).psum();
    if theirs >= 8.0 + mine { 60 } else { 0 }
}

// ======================================================== Mishra's Bauble / Urza's Bauble
/// Full: {T}, sacrifice: draw at the beginning of the next upkeep (kept as an artifact for Urza)
fn bauble(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || g.perm(src).tapped || post.is_some() {
        return Ok(vec![]);
    }
    if g.player(p).perms.iter().any(|&m| name_of(g, m) == "Urza, Lord High Artificer") {
        return Ok(vec![]);
    }
    let name = name_of(g, src).to_string();
    if bauble_target(g, p, &name).is_none() {
        return Ok(vec![]); // nobody may be targeted: it can't be activated
    }
    Ok(vec![opt_ability(0.8, name, src, bauble_go, 0)])
}

/// "target player's library / hand": the AI looks at its own top card (Mishra's) or at the fullest hand of an opponent
/// (Urza's), else at whatever it may target
fn bauble_target(g: &Game, p: PlayerId, name: &str) -> Option<PlayerId> {
    let opps = crate::engine::values::target_opponents(g, p, crate::cards::Colors::NONE);
    let me = crate::engine::values::may_target_player(g, p, p, crate::cards::Colors::NONE).then_some(p);
    if name == "Urza's Bauble" {
        max_by(&opps, |q| g.player(q).hand.len() as f64).or(me)
    } else {
        me.or(opps.first().copied())
    }
}

fn bauble_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !on(g, p, src) {
        return Ok(false);
    }
    let cd = g.perm(src).cd.unwrap();
    let Some(q) = bauble_target(g, p, &g.db.get(cd).name) else { return Ok(false) };
    die(g, src, "sac")?;
    let urza = &*g.db.get(cd).name == "Urza's Bauble";
    let zone = if urza { "a random card in the hand" } else { "the top card of the library" };
    crate::glog!(g, "  {} sacrifices {} (draws at the next upkeep)", pname(g, p), g.db.get(cd).name);
    crate::glog!(g, "    {} looks at {zone} of {}", pname(g, p), pname(g, q));
    if crate::engine::stack::ability_window_card(g, p, cd, "draw at the next upkeep", None, None)? {
        g.player_mut(p).delayed_draws += 1;
    }
    Ok(true)
}

// ======================================================== Mogg Fanatic
/// Full: sacrifice: 1 damage to a valuable X/1 or a player at 1 life
fn fanatic(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p {
        return Ok(vec![]);
    }
    let t = best_opp_creature(g, p, |g, m| etgh(g, m) <= 1);
    if let Some(q) = crate::engine::choice::target_opps(g, p)
        .into_iter()
        .find(|&q| crate::engine::life::damage_kills(g, Some(p), Some(src), q, 1))
    {
        return Ok(vec![opt_ability(9.0, "Mogg Fanatic (lethal)".into(), src, fanatic_kill, q.0 as i64)]);
    }
    let Some(t) = t.filter(|&t| pval(g, t) >= 3.0) else { return Ok(vec![]) };
    let label = format!("Mogg Fanatic -> {}", g.perm(t).name);
    Ok(vec![opt_ability(pval(g, t) - 1.5, label, src, fanatic_ping, t.0 as i64)])
}

fn fanatic_kill(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let q = PlayerId(arg as u8);
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    if crate::engine::stack::ability_window_card(g, p, cd, "1 damage", Some(9.0), None)? {
        lose_life(g, q, 1, Some(p), "burn", None)?;
    }
    Ok(true)
}

fn fanatic_ping(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    let label = format!("1 damage to {}", g.perm(t).name);
    let mut t = t;
    if crate::engine::stack::ability_window_card(
        g,
        p,
        cd,
        &label,
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::creature_or_walker),
    )? && g.perm(t).on_bf
    {
        crate::engine::life::removal_damage(g, p, Some(src), t, 1, None)?;
    }
    Ok(true)
}

// ======================================================== Multani: return from the graveyard
/// Full: {1}{G}, return two lands: back to hand from the graveyard
fn multani(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !can_pay(g, p, 1, "G", false) || g.player(p).lands.len() < 7 {
        return Ok(vec![]);
    }
    let pl = g.player(p);
    if pl.land_turn == pl.turns as i32 && !pl.hand.iter().any(|&x| g.db.get(x).land) {
        return Ok(vec![]);
    }
    Ok(vec![Opt::uses(1.5, "Multani (graveyard)".into(), crate::hooks::CardUse::Ability, multani_go, c.0 as i64)])
}

pub(crate) fn multani_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) || !can_pay(g, p, 1, "G", false) || g.player(p).lands.len() < 2 {
        return Ok(false);
    }
    if !pay(g, p, 1, "G", false)?.ok() {
        return Ok(false);
    }
    let mut lands = g.player(p).lands.clone();
    let key = |g: &Game, l: PermId| {
        let x = g.perm(l);
        (!x.tapped, g.db.get(x.card()).tags.str(Tag::C).map_or(0, |s| s.chars().count()))
    };
    lands.sort_by_key(|&l| key(g, l)); // stable, as Python's sorted
    if crate::human::is_human(g, p) {
        // which two lands go back is theirs
        let mut left = std::mem::take(&mut lands);
        for i in 1..=2 {
            let prompt = format!("Multani: return which land to your hand? ({i} of 2)");
            let Some(l) = crate::human::cards::pick_perm(g, p, "choose", &prompt, &left, None)? else { break };
            left.retain(|&x| x != l);
            lands.push(l);
        }
    }
    for l in lands.into_iter().take(2) {
        crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Hand));
    }
    crate::engine::stack::ability_run(g, p, None, Some(c), "return to hand", None, None, |g| {
        let pl = g.player_mut(p);
        if !remove_card(&mut pl.gy, c) {
            return Ok(());
        }
        pl.hand.push(c);
        crate::glog!(g, "  {} returns Multani to hand", pname(g, p));
        Ok(())
    })?;
    Ok(true)
}

// ======================================================== Muxus: attack pump
/// Full: attacks with +1/+1 per other Goblin
fn muxus_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p == g.perm(src).owner && atk.contains(&src) {
        if !trigger_window(g, p, Some(src), "+1/+1 for each other Goblin", None)? || !on(g, p, src) {
            return Ok(vec![]);
        }
        let n = g.player(p).perms.iter().filter(|&&m| m != src && g.is_creature(m) && has_type(g, m, "goblin")).count()
            as i32;
        super::common::eot(g, src, n, n);
    }
    Ok(vec![])
}

// ======================================================== Oath of Teferi
fn oath_cands(g: &Game, o: PlayerId, src: PermId) -> Vec<PermId> {
    g.player(o)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            let y = g.perm(x);
            x != src
                && !y.token
                && y.cd.is_some_and(|c| {
                    let d = g.db.get(c);
                    etb_val(g, x) > 0.0 || matches!((d.start_loyalty, y.loyalty), (Some(s), Some(l)) if l < s)
                })
        })
        .collect()
}

/// Full: blinks a permanent with an ETB or a used planeswalker until the end step (planeswalkers activate twice
/// each turn: common._allowed)
fn oath(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if crate::human::is_human(g, o) {
        return oath_person(g, src, o);
    }
    if oath_cands(g, o, src).is_empty()
        || !trigger_window(g, o, Some(src), "exile a permanent you control until the end step", None)?
    {
        return Ok(());
    }
    let cs = oath_cands(g, o, src);
    if let Some(t) = max_by(&cs, |x| {
        let walker = g.perm(x).cd.is_some_and(|c| g.db.get(c).start_loyalty.is_some());
        etb_val(g, x) + if walker { 3.0 } else { 0.0 }
    }) {
        leave(g, t)?;
        crate::engine::zones::exiled_from_bf(g, t, None)?;
        let cd = g.perm(t).cd.unwrap();
        g.player_mut(o).oath_return.push(cd);
        crate::glog!(g, "    Oath of Teferi exiles {} until the end step", g.perm(t).name);
    }
    Ok(())
}

/// a person's Oath: "exile another target permanent you control"; a token does not come back
fn oath_person(g: &mut Game, src: Src, o: PlayerId) -> Res {
    let cols = crate::engine::values::colors_of(g, src);
    let cands = crate::human::cards::any_target(g, o, cols, &|m| m != src && g.perm(m).owner == o);
    let prompt = "Oath of Teferi: exile which permanent until the end step?";
    let Some(t) = crate::human::cards::pick_perm(g, o, "target", prompt, &cands, None)? else { return Ok(()) };
    if !trigger_window(g, o, Some(src), "exile a permanent you control until the end step", None)?
        || !g.perm(t).on_bf
        || g.perm(t).owner != o
    {
        return Ok(());
    }
    let (card, token) = (g.perm(t).cd, g.perm(t).token);
    crate::glog!(g, "    Oath of Teferi exiles {} until the end step", g.perm(t).name);
    leave(g, t)?;
    crate::engine::zones::exiled_from_bf(g, t, None)?;
    if let Some(cd) = card.filter(|_| !token) {
        g.player_mut(o).oath_return.push(cd);
    }
    Ok(())
}

fn oath_back(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if g.player(o).oath_return.is_empty() {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "return the exiled permanent", None)? {
        g.player_mut(o).oath_return.clear();
        return Ok(());
    }
    for cd in g.player(o).oath_return.clone() {
        enter(g, o, cd, Enter::default())?;
    }
    g.player_mut(o).oath_return.clear();
    Ok(())
}

/// partials.walker_uses: Oath of Teferi lets planeswalkers activate twice each turn
pub fn walker_uses(g: &Game, p: PlayerId) -> i64 {
    super::common::allowed(g, p)
}

// ======================================================== Paradise Druid
/// Full: hexproof while untapped; taps for any color
fn pdruid(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "hexproof" && m == src && !g.perm(src).tapped
}

// ======================================================== Pashalik Mons: Goblin tokens
fn mons_fodder(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    let ps = &g.player(p).perms;
    ps.iter().copied().find(|&m| g.is_creature(m) && g.perm(m).token && has_type(g, m, "goblin")).or_else(|| {
        ps.iter().copied().find(|&m| g.is_creature(m) && has_type(g, m, "goblin") && m != src && pval(g, m) < 2.0)
    })
}

/// Full: {3}{R}, sacrifice a Goblin: two Goblin tokens
fn mons(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || !can_pay(g, p, 3, "R", false) {
        return Ok(vec![]);
    }
    let Some(f) = mons_fodder(g, p, src) else { return Ok(vec![]) };
    let u = if post.is_none() { 1.2 } else { 0.8 };
    Ok(vec![opt_ability(u, "Pashalik Mons tokens".into(), src, mons_go, f.0 as i64)])
}

fn mons_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let f = PermId(arg as u32);
    if !can_pay(g, p, 3, "R", false) || !on(g, p, f) {
        return Ok(false);
    }
    if !pay(g, p, 3, "R", false)?.ok() {
        return Ok(false);
    }
    die(g, f, "sac")?;
    if ability_window(g, p, Some(src), "two Goblins", None, None)? {
        let spec = Tokens { color: Some(Colors::from_letters("R")), types: vec!["goblin"], ..Tokens::new(2, 1) };
        make_tokens(g, p, spec)?;
    }
    Ok(true)
}

// ======================================================== Quirion Ranger / Wirewood Symbiote
fn best_dork(g: &Game, p: PlayerId) -> Option<(PermId, u32)> {
    let dorks: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && x.tapped && x.cd.is_some_and(|c| g.db.get(c).tag(Tag::Dork)) && !x.sick
        })
        .collect();
    let amt = |m: PermId| cardcode::dyn_mana_perm(g, p, m).unwrap_or(1);
    let d = max_by(&dorks, |m| amt(m) as f64)?;
    Some((d, amt(d)))
}

/// Full: returns a Forest (replayed as the land drop) to untap the best mana creature, once a turn
fn quirion(g: &Game, src: Src, p: PlayerId, _u: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p || data_val(g, src, DataKey::Used) == Some(&turn_now(g)) {
        return vec![];
    }
    let pl = g.player(p);
    if !pl.lands.iter().any(|&l| &*g.db.get(g.perm(l).card()).name == "Forest") || pl.land_turn == pl.turns as i32 {
        return vec![];
    }
    let Some((d, amt)) = best_dork(g, p) else { return vec![] };
    if amt < 2 {
        return vec![];
    }
    vec![Unit::free(Source::Quirion(src, d), Colors::from_letters("G"), amt)]
}

/// Full: returns a cheap Elf to untap the best mana creature, once a turn
fn symbiote(g: &Game, src: Src, p: PlayerId, _u: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p || data_val(g, src, DataKey::Used) == Some(&turn_now(g)) {
        return vec![];
    }
    let cheap = g.player(p).perms.iter().copied().find(|&m| {
        g.is_creature(m)
            && m != src
            && has_type(g, m, "elf")
            && crate::engine::values::mv_of(g, m) <= 2
            && g.perm(m).cd.is_some_and(|c| !g.db.get(c).tag(Tag::Dork))
    });
    let Some(elf) = cheap else { return vec![] };
    let Some((d, amt)) = best_dork(g, p) else { return vec![] };
    if amt < 3 {
        return vec![];
    }
    vec![Unit::free(Source::Symbiote(src, d, elf), Colors::from_letters("G"), amt)]
}

// ======================================================== Ranger-Captain of Eos: silence for a combo turn
/// the AI sacrifices Ranger-Captain before a win it is about to attempt, while an opponent holds cards to answer it
/// with (a person has the practice ability, `human::gaps_a`)
fn ranger_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let exposed = post.is_some()
        && !crate::human::is_human(g, p)
        && g.perm(src).owner == p
        && !g.perm(src).phased
        && g.silence.is_none_or(|(st, q)| st != g.turn_stamp() || q != p)
        && g.opps(p).any(|q| !g.player(q).hand.is_empty())
        && ready_once_silenced(g, p);
    if !exposed {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 16.0, // above the line itself (14 less its counter risk)
        label: "sacrifice Ranger-Captain of Eos before the combo (no noncreature spells)".into(),
        act: Some(Action::Ability { src, f: ranger_go, arg: 0 }),
    }])
}

/// is a line ready once opponents are silenced: the answers the sacrifice switches off are no reason to hold the line
fn ready_once_silenced(g: &mut Game, p: PlayerId) -> bool {
    let before = g.silence;
    g.silence = Some((g.turn_stamp(), p));
    let ready = crate::impls::combos::ready_line(g, p).is_some();
    g.silence = before;
    ready
}

/// partials.ranger_silence: sacrifice it so opponents can't cast noncreature spells this turn (`src` is the creature
/// with the ability: Ranger-Captain, or one that borrowed it)
fn ranger_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !g.perm(src).on_bf || g.perm(src).phased || g.perm(src).owner != p {
        return Ok(false);
    }
    die(g, src, "sac")?;
    g.silence = Some((g.turn_stamp(), p));
    g.locks_used = true; // `castable` must ask from now on (`Game::cast_checks`)
    crate::glog!(
        g,
        "  {} sacrifices {}: opponents can't cast noncreature spells this turn",
        pname(g, p),
        g.perm(src).name
    );
    Ok(true)
}

/// partials.silence_active (engine.castable reads `g.silence` itself)
pub fn silence_active(g: &Game, q: PlayerId) -> bool {
    g.silence.is_some_and(|(st, p)| st == g.turn_stamp() && p != q)
}

// ======================================================== wheels: Wheel of Fortune, Reforge the Soul
/// partials.wheel: each player discards their hand and draws seven
fn wheel(g: &mut Game) -> Res {
    let alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    for q in alive {
        let pl = g.player_mut(q);
        let hand = std::mem::take(&mut pl.hand);
        pl.gy.extend(hand);
        draw(g, q, 7, false)?;
    }
    Ok(())
}

/// partials.wheel_prio: cast when your hand is nearly empty, never wheeling away a combo piece
/// --- c1b-engines: and (Tier 6) when the rest of the hand is dead weight, `t6_refill`
pub fn wheel_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let hand = &g.player(p).hand;
    if hand.iter().any(|&x| x != c && cardcode::is_combo_piece(g, x)) {
        return 0; // don't wheel away a combo piece
    }
    let mine = hand.len() as i64 - 1;
    let theirs = g.opps(p).map(|q| g.player(q).hand.len()).max().unwrap_or(0);
    if (mine <= 2 && theirs <= 5) || t6_refill(g, p, c) { 55 } else { 0 }
}

/// --- c1b-engines: a Tier 6 wheel (Wheel of Fortune, Windfall, Timetwister) is also worth casting when the hand is
/// stuck: at most one nonland card besides the wheel can be paid for now, the mana left after the wheel can cast some
/// of the seven new cards (two or more), and no opponent holds more than five cards (the wheel refills them too). The
/// old rule needed two cards or fewer in hand, which a mana-light turbo deck holding Pacts, Swan Songs and a dead
/// Rhystic never reaches (Rograkh/Silas: Wheel of Fortune seen 18% of games by turn 8, cast 1%).
pub fn t6_refill(g: &Game, p: PlayerId, c: CardId) -> bool {
    if !crate::impls::t6_plans::is_t6(g, p) {
        return false;
    }
    let hand = &g.player(p).hand;
    let live = hand
        .iter()
        .filter(|&&x| x != c && !g.db.get(x).land)
        .filter(|&&x| {
            let (xg, xp) = cost_of(g, p, x).parts();
            can_pay_price(g, p, x, xg, &xp, false)
        })
        .count();
    let cost = cost_of(g, p, c);
    let spare = total_mana(g, p, false) as i64 - (cost.generic() as i64 + cost.pips().chars().count() as i64);
    let theirs = g.opps(p).map(|q| g.player(q).hand.len()).max().unwrap_or(0);
    live <= 1 && spare >= 2 && theirs <= 5
}

/// Wheel of Fortune (Full): each player discards their hand and draws seven (cast when your hand is nearly empty);
/// Reforge the Soul (Full): wheel; miracle {1}{R} when it is the first card drawn in a turn
fn wheel_spell(g: &mut Game, _p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    wheel(g)?;
    Ok("gy")
}

// ======================================================== Sai, Master Thopterist
fn sai_thopters(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.token && (x.ttypes.contains(&"thopter") || of_type(g, m, Types::ARTIFACT))
        })
        .collect()
}

/// Full: {1}{U}, sacrifice two artifacts: draw (spare Thopters)
fn sai(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post.is_some() || !can_pay(g, p, 1, "U", false) {
        return Ok(vec![]);
    }
    let urza = g.player(p).perms.iter().any(|&m| name_of(g, m) == "Urza, Lord High Artificer");
    if sai_thopters(g, p).len() < if urza { 4 } else { 3 } {
        return Ok(vec![]);
    }
    Ok(vec![opt_ability(1.0, "Sai: sacrifice two for a card".into(), src, sai_go, 0)])
}

fn sai_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let thop = sai_thopters(g, p);
    if !can_pay(g, p, 1, "U", false) || thop.len() < 2 {
        return Ok(false);
    }
    if !pay(g, p, 1, "U", false)?.ok() {
        return Ok(false);
    }
    for m in thop.into_iter().take(2) {
        die(g, m, "sac")?;
    }
    if ability_window(g, p, Some(src), "draw a card", None, None)? {
        draw(g, p, 1, false)?;
    }
    Ok(true)
}

// ======================================================== Sakashima's Protege
/// Full: flash; cascade; enters as a copy of the best permanent that entered this turn (the copy is made as a token
/// copy)
fn protege(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if g.last_cast_etb {
        protege_cascade(g, o, src)?; // the spell was cast (entering as a copy: a replacement)
    }
    let st = g.turn_stamp();
    let ent: Vec<PermId> = g
        .entered
        .iter()
        .filter(|x| x.0 == st && x.1 != src && g.perm(x.1).cd.is_some() && g.perm(x.1).on_bf)
        .map(|x| x.1)
        .collect();
    if let Some(t) = max_by(&ent, |x| pval(g, x))
        && pval(g, t) >= 4.0
    {
        crate::glog!(g, "    Sakashima's Protege enters as a copy of {}", g.perm(t).name);
        leave(g, src)?;
        let cd = g.perm(src).cd.unwrap();
        remove_card(&mut g.player_mut(o).gy, cd);
        // the copy is the card itself: it goes to the graveyard when the permanent leaves
        if let Some(m) = crate::engine::zones::enter_copy_of(g, o, t, None)? {
            let x = g.perm_mut(m);
            (x.phys, x.token) = (Some(cd), false);
        }
    }
    Ok(())
}

/// cascade: a cast trigger
fn protege_cascade(g: &mut Game, o: PlayerId, src: PermId) -> Res {
    if !trigger_window(g, o, Some(src), "cascade", None)? {
        return Ok(());
    }
    let mut cs = vec![];
    while let Some(c) = g.player_mut(o).library.pop() {
        let d = g.db.get(c);
        if !d.land && d.cmc < 6 {
            crate::glog!(g, "    cascade: {}", d.name);
            cs.push(c);
            if crate::human::is_human(g, o) {
                if crate::human::defense::may_cast_free(g, o, c, None, "cascade")? {
                    cs.pop(); // it lies where the cast put it; another card of its name is not it
                }
            } else {
                let mut ctx = Ctx::default();
                // (a cost increase is still paid, CR 601.2f, 118.9d)
                if crate::engine::cast::will_cast(g, o, c, "lib", "exile", &mut ctx)?
                    && !crate::engine::cast::ai_wastes_free_cast(g, o, c)
                    && crate::engine::cast::pay_free_resolving(g, o, c, "exile")?.ok()
                {
                    cast_card(g, o, c, "lib", ctx)?;
                    cs.pop();
                }
            }
            break;
        }
        cs.push(c);
    }
    g.player_mut(o).library.splice(0..0, cs);
    Ok(())
}

// ======================================================== Skyclave Apparition
/// engine.apply_removal for Skyclave Apparition: it remembers what it exiled (`src.data['exiled'] = (m.cd, owner)`)
pub fn apparition_note(g: &mut Game, src: PermId, cd: Option<CardId>, owner: PlayerId) {
    let c = cd.map_or(Val::None, Val::Card);
    g.perm_mut(src).data.set(DataKey::Exiled, Val::List(vec![c, Val::Player(owner)]));
}

/// Full: its owner gets an X/X Illusion when the Apparition leaves
fn skyclave_leave(g: &mut Game, _src: Src, m: PermId) -> Res {
    let Some(Val::List(ex)) = data_val(g, m, DataKey::Exiled).cloned() else { return Ok(()) };
    let (Val::Card(cd), Val::Player(owner)) = (&ex[0], &ex[1]) else { return Ok(()) };
    let (cd, owner) = (*cd, *owner);
    if !g.player(owner).alive {
        return Ok(());
    }
    let o = g.perm(m).owner;
    if !trigger_window(g, o, Some(m), "the exiled card's owner creates an X/X Illusion", None)? {
        return Ok(());
    }
    let n = g.db.get(cd).cmc as i32;
    let spec = Tokens { color: Some(Colors::from_letters("U")), types: vec!["illusion"], ..Tokens::new(1, n) };
    make_tokens(g, owner, spec)?;
    crate::glog!(g, "    {} gets a {}/{} Illusion", pname(g, owner), n, n);
    Ok(())
}

// ======================================================== Starfield of Nyx: enchantments become creatures
/// partials.starfield_update: with five enchantments the other non-Aura enchantments are creatures with power and
/// toughness equal to their mana value
pub fn starfield_update(g: &mut Game, p: PlayerId) {
    let ps = g.player(p).perms.clone();
    let on_ = ps.iter().any(|&m| name_of(g, m) == "Starfield of Nyx" && !g.perm(m).phased)
        && ps.iter().filter(|&&m| of_type(g, m, Types::ENCHANTMENT) && !g.perm(m).phased).count() >= 5;
    for m in ps {
        let Some(c) = g.perm(m).cd else { continue };
        let d = g.db.get(c);
        if !d.types.has(Types::ENCHANTMENT) || d.creature || d.has_subtype("aura") || &*d.name == "Starfield of Nyx" {
            continue;
        }
        let cmc = d.cmc as i32;
        let was = g.perm(m).data.truthy(DataKey::Anim);
        let x = g.perm_mut(m);
        if on_ && !was {
            x.data.set(DataKey::Anim, Val::Bool(true));
            x.pow = cmc;
            x.tgh = cmc;
        } else if !on_ && was {
            x.data.set(DataKey::Anim, Val::Bool(false));
            x.pow = 0;
            x.tgh = 0;
        }
    }
    g.bf_ver += 1;
}

/// Full: returns an enchantment each upkeep (its compiled ability); the animation follows the enchantment count
fn starfield_etb(g: &mut Game, src: Src, _p: PlayerId, _m: PermId) -> Res {
    starfield_update(g, g.perm(src).owner);
    Ok(())
}

fn starfield_upkeep(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    starfield_update(g, g.perm(src).owner);
    Ok(())
}

fn starfield_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if g.perm(m).owner == g.perm(src).owner && of_type(g, m, Types::ENCHANTMENT) {
        starfield_update(g, g.perm(src).owner);
    }
    Ok(())
}

fn starfield_gone(g: &mut Game, _src: Src, m: PermId) -> Res {
    let o = g.perm(m).owner;
    for x in g.player(o).perms.clone() {
        if g.perm(x).data.truthy(DataKey::Anim) {
            let y = g.perm_mut(x);
            y.data.set(DataKey::Anim, Val::Bool(false));
            y.pow = 0;
            y.tgh = 0;
        }
    }
    Ok(())
}

// ======================================================== Tekuthal: indestructible counter
pub(crate) fn tekuthal_pool(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| m != src && (g.perm(m).plus > 0 || g.perm(m).loyalty.unwrap_or(0) > 3))
        .collect()
}

/// Full: removes three counters for an indestructible counter
fn tekuthal(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || g.perm(src).data.truthy(DataKey::Indestr) || post.is_none() {
        return Ok(vec![]);
    }
    let pool = tekuthal_pool(g, p, src);
    let have: i32 = pool.iter().map(|&m| g.perm(m).plus).ssum()
        + pool.iter().map(|&m| (g.perm(m).loyalty.unwrap_or(0) - 3).max(0)).ssum();
    if have < 3 || !can_pay(g, p, 1, "", false) || (!can_pay(g, p, 1, "UU", false) && g.player(p).life < 20) {
        return Ok(vec![]);
    }
    Ok(vec![opt_ability(1.5 + 0.2 * pval(g, src), "Tekuthal indestructible".into(), src, tekuthal_go, 0)])
}

fn tekuthal_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    tekuthal_do(g, src, p)
}

/// the indestructible counter goes on the source (rule 201.5: "Tekuthal" in the text means the permanent that has the ability, Marvin when it borrows it)
fn tekuthal_do(g: &mut Game, src: PermId, p: PlayerId) -> Res<bool> {
    let pool = tekuthal_pool(g, p, src);
    if !can_pay(g, p, 1, "", false) {
        return Ok(false);
    }
    if can_pay(g, p, 1, "UU", false) {
        if !pay(g, p, 1, "UU", false)?.ok() {
            return Ok(false);
        }
    } else {
        if !pay(g, p, 1, "", false)?.ok() {
            return Ok(false);
        }
        lose_life(g, p, 4, Some(p), "other", None)?;
    }
    if !ability_window(g, p, Some(src), "an indestructible counter", None, None)? {
        return Ok(true);
    }
    let mut left = 3;
    let w: Vec<f64> = pool.iter().map(|&m| pval(g, m)).collect();
    let mut idx: Vec<usize> = (0..pool.len()).collect();
    idx.sort_by(|&a, &b| w[a].partial_cmp(&w[b]).unwrap_or(std::cmp::Ordering::Equal)); // stable
    for i in idx {
        let m = pool[i];
        while left > 0 && g.perm(m).plus > 0 {
            g.perm_mut(m).plus -= 1;
            left -= 1;
        }
        while left > 0 && g.perm(m).loyalty.unwrap_or(0) > 3 {
            let x = g.perm_mut(m);
            x.loyalty = x.loyalty.map(|l| l - 1);
            left -= 1;
        }
    }
    g.perm_mut(src).data.set(DataKey::Indestr, Val::Bool(true));
    crate::glog!(g, "  {} puts an indestructible counter on {}", pname(g, p), &*g.perm(src).name);
    Ok(true)
}

pub(crate) fn tekuthal_kw(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "indestructible" && m == src && g.perm(src).data.truthy(DataKey::Indestr)
}

// ======================================================== Temur Sabertooth
/// {1}{G}: return another creature to hand (and gain indestructible): rebuys an ETB creature when there is mana to
/// recast it this turn (with Chulane: another draw and land)
fn sabertooth(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post != Some(false) || !can_pay(g, p, 1, "G", false) {
        return Ok(vec![]);
    }
    let chulane = g.player(p).perms.iter().any(|&m| name_of(g, m) == "Chulane, Teller of Tales");
    let mut cs: Vec<(f64, PermId)> = vec![];
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        if !g.is_creature(m) || m == src || x.token || x.cd.is_none() || x.is_cmd {
            continue;
        }
        let v = etb_val(g, m) + if chulane { 2.0 } else { 0.0 };
        if v <= 0.0 {
            continue;
        }
        let cost = cost_of(g, p, x.cd.unwrap());
        if !can_pay(g, p, 2 + cost.generic(), &format!("G{}", cost.pips()), false) {
            continue;
        }
        cs.push((v, m));
    }
    let Some((v, m)) = first_max(&cs, |x| x.0) else { return Ok(vec![]) };
    let label = format!("Temur Sabertooth rebuys {}", g.perm(m).name);
    Ok(vec![opt_ability(1.0 + v, label, src, sabertooth_go, m.0 as i64)])
}

fn sabertooth_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !on(g, p, m) || !can_pay(g, p, 1, "G", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "G", false)?.ok() {
        return Ok(false);
    }
    let label = format!("return {} to hand", g.perm(m).name);
    // ("you may return another creature you control": not a target, so nothing changes it on the stack)
    if !ability_window(g, p, Some(src), &label, None, None)? {
        return Ok(true);
    }
    if on(g, p, m) {
        bounce(g, m)?;
    }
    eot_kw(g, src, "indestructible");
    crate::glog!(g, "  {} returns {} with Temur Sabertooth", pname(g, p), g.perm(m).name);
    Ok(true)
}

// ======================================================== The One Ring
/// Full: protection from everything until your next turn when cast
fn ring(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src && g.last_cast_etb {
        let o = g.perm(src).owner;
        if !trigger_window(g, o, Some(src), "protection from everything", Some(5.0))? {
            return Ok(());
        }
        g.player_mut(o).ring_prot = true;
        crate::glog!(
            g,
            "    The One Ring cast in {:?} step of {}'s turn (life {})",
            g.step,
            g.active.map_or("nobody", |a| &*g.player(a).name),
            g.player(o).life
        );
        crate::glog!(g, "    {} gains protection from everything until their next turn", pname(g, o));
    }
    Ok(())
}

pub(crate) fn burden(g: &Game, src: PermId) -> i64 {
    g.perm(src).data.get(DataKey::Burden).map_or(0, Val::int)
}

/// upkeep: lose 1 life per burden counter
fn ring_burden(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == g.perm(src).owner
        && burden(g, src) != 0
        && trigger_window(g, p, Some(src), "lose 1 life per burden counter", None)?
        && burden(g, src) != 0
    {
        let n = burden(g, src) as i32;
        crate::glog!(g, "  {} loses {n} life to The One Ring's burden (life {})", pname(g, p), g.player(p).life);
        lose_life(g, p, n, Some(p), "other", None)?;
    }
    Ok(())
}

/// Tier 6 AI: may The One Ring be tapped with `b` burden counters on it? Three upkeeps of the larger burden plus 10
/// life must remain. Other tiers and humans: always.
pub fn ring_life_ok(g: &Game, p: PlayerId, b: i32) -> bool {
    !(super::t6_plans::is_t6(g, p) && !crate::human::is_human(g, p) && g.player(p).life <= 3 * (b + 1) + 10)
}

/// {T}: a burden counter, draw that many
fn ring_draw(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.player(p).novel_outlets
        && !crate::human::is_human(g, p)
        && g.player(p).library.is_empty()
        && !crate::engine::repl::labman(g, p)
    {
        return Ok(vec![]);
    }
    if g.perm(src).owner != p || g.perm(src).tapped {
        return Ok(vec![]);
    }
    let b = burden(g, src) as i32;
    if g.player(p).life - (b + 1) * 2 < 12 && b >= 2 {
        return Ok(vec![]);
    }
    // Tier 6: each tap adds a burden counter, so the upkeep loss grows by one a turn; keep three turns of it plus 10
    // life in hand (a Dack at 3 life tapped the Ring until it died)
    if !ring_life_ok(g, p, b) {
        return Ok(vec![]);
    }
    Ok(vec![opt_ability(2.0 + b as f64, "The One Ring".into(), src, ring_go, 0)])
}

pub(crate) fn ring_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    // the burden counter is put on once (the first run: a Rings of Brighthearth / Peter Parker's Camera copy, or the
    // ability itself); every run draws a card for each counter
    let mut placed = false;
    crate::engine::stack::ability_run(g, p, Some(src), None, "a burden counter, then draw", None, None, |g| {
        if !placed {
            placed = true;
            let b = burden(g, src) + 1;
            g.perm_mut(src).data.set(DataKey::Burden, Val::Int(b));
            crate::glog!(
                g,
                "  {} taps The One Ring: burden {b}, life {}, {:?} step of {}'s turn",
                pname(g, p),
                g.player(p).life,
                g.step,
                g.active.map_or("nobody", |a| &*g.player(a).name)
            );
        }
        draw(g, p, burden(g, src) as u32, false)
    })?;
    Ok(true)
}

/// gc_prio.one_ring_prio
fn ring_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    crate::ai::plans::one_ring_prio(g, p, c)
}

// ======================================================== Tishana's Tidebinder (practice mode's own enters)
/// practice mode: when your Tidebinder enters, you may counter an activated or triggered ability on the stack. The
/// AI's own Tidebinder plays are in answer_ability and tidebinder_response, so for the AI it does nothing.
fn tide_etb_you(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if g.humans.get(o).is_none() {
        return Ok(());
    }
    if !g.stack.iter().any(|it| it.kind != StackKind::Spell) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "counter an ability", Some(5.0))? {
        return Ok(());
    }
    let abil: Vec<u32> = g.stack.iter().rev().filter(|it| it.kind != StackKind::Spell).map(|it| it.id).collect();
    if abil.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = abil
        .iter()
        .map(|&id| {
            let it = g.stack.iter().find(|x| x.id == id).unwrap();
            format!("{} ({})", it.name, g.player(it.controller).name)
        })
        .collect();
    let Some(k) = crate::human::choices::choose(
        g,
        o,
        "target",
        "Tishana's Tidebinder: counter which ability?",
        &labels,
        Some("none"),
        None,
    )?
    else {
        return Ok(());
    };
    let id = abil[k];
    let (name, source) = {
        let it = g.stack.iter_mut().find(|x| x.id == id).unwrap();
        it.countered = true;
        (it.name.clone(), it.ctx.source)
    };
    if let Some(s) = source
        && g.perm(s).on_bf
    {
        bind(g, src, s);
    }
    crate::glog!(g, "    Tishana's Tidebinder counters {}", name);
    Ok(())
}

// ======================================================== Voltaic Key
/// Full: {1},{T}: untap an artifact (the best mana rock: net mana), also used in the Monolith loops
fn voltaic_key(g: &Game, src: Src, p: PlayerId, _u: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p || g.perm(src).tapped {
        return vec![];
    }
    let best = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| m != src)
        .filter_map(|&m| {
            let d = g.db.get(g.perm(m).cd?);
            if !crate::engine::values::ptypes(g, m).has(Types::ARTIFACT) {
                return None;
            }
            d.tags.str(Tag::Rock).and_then(|r| r.split(':').next()).and_then(|x| x.parse::<u32>().ok())
        })
        .max()
        .unwrap_or(0);
    if best < 2 {
        return vec![];
    }
    vec![Unit::free(Source::Perm(src), Colors::NONE, best - 1)]
}

// ======================================================== Whirler Rogue
/// taps two artifacts to make an attacker (a Ninja first) unblockable
fn whirler(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    if p != g.perm(src).owner {
        return Ok(vec![]);
    }
    let arts: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.tapped && !atk.contains(&m) && of_type(g, m, Types::ARTIFACT)
        })
        .collect();
    if arts.len() < 2 {
        return Ok(vec![]);
    }
    if !g.player(d).perms.iter().any(|&b| g.is_creature(b) && !g.perm(b).tapped) {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> =
        atk.iter().copied().filter(|&a| on(g, p, a) && !crate::dsl::has_kw(g, a, "unblockable")).collect();
    // t4._ninja(a) or a.is_cmd, then power
    let Some(a) = first_max(&cands, |a| (has_type(g, a, "ninja") || g.perm(a).is_cmd, epow(g, a))) else {
        return Ok(vec![]);
    };
    for &m in arts.iter().take(2) {
        g.perm_mut(m).tapped = true;
    }
    eot_kw(g, a, "unblockable");
    crate::glog!(g, "    Whirler Rogue: {} can't be blocked", g.perm(a).name);
    Ok(vec![])
}

/// Full: two flying Thopters
fn whirler_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "create two 1/1 Thopters", None)? {
        let color = Some(Colors::NONE);
        let spec = Tokens { fly: true, color, types: vec!["thopter", "artifact"], ..Tokens::new(2, 1) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

// ======================================================== Druid Class level 2 (the fix)
fn druid2_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 2, "G", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "G", false)?.ok() {
        return Ok(false);
    }
    if ability_window(g, p, Some(src), "level 2", None, None)? && on(g, p, src) {
        let mut d = crate::state::PermData::default(); // t1: `src.data = {'level': 2}`
        d.set(DataKey::Level, Val::Int(2));
        g.perm_mut(src).data = d;
    }
    Ok(true)
}

// ======================================================== Mardu Charm's mode (the fix)
/// what Mardu Charm's discard mode is worth: the most threatening opponent's hand (its size is public), the card it
/// would take being a noncreature, nonland one (a counterspell, a combo piece, a wipe)
fn mardu_discard_value(g: &Game, p: PlayerId) -> f64 {
    let os = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("RWB"));
    let Some(q) = max_by(&os, |q| threat(g, p, q)) else { return 0.0 };
    0.3 * g.player(q).hand.len() as f64
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Brutal Hordechief")?;
    c.options = Some(hordechief_options);
    c.blocks = Some(hordechief_blocks);
    r.card(db, "Chaos Warp")?.resolve = Some(chaos_warp);
    let c = r.card(db, "Druid Class")?;
    c.options = Some(druid3_options);
    c.upkeep = Some(druid_size);
    at_once(c, Event::Upkeep, true);
    r.card(db, "Eidolon of Countless Battles")?.hand_options = Some(bestow_options);
    r.card(db, "Gryff's Boon")?.gy_options = Some(gryff_options);
    r.card(db, "Heartless Act")?.resolve = Some(heartless);
    let c = r.card(db, "Hero of Iroas")?;
    c.etb = Some(hero_heroic);
    *c = c.enter_setup(crate::hooks::Event::Etb); // heroic is caused by a cast, not by an entering
    at_once(c, Event::Etb, false);
    r.card(db, "Jagged-Scar Archers")?.options = Some(archers_options);
    let c = r.card(db, "Jaxis, the Troublemaker")?;
    c.hand_options = Some(jaxis_blitz);
    c.self_dies = Some(jaxis_draw);
    at_once(c, Event::SelfDies, false);
    c.options = Some(jaxis_copy);
    r.card(db, "Kaya's Wrath")?.resolve = Some(kayas_wrath);
    let c = r.card(db, "Mardu Charm")?;
    c.resolve = Some(mardu_charm);
    c.hand_options = Some(mardu_eot);
    let c = r.card(db, "Pia Nalaar")?;
    c.etb = Some(pia_etb);
    at_once(c, Event::Etb, false);
    c.options = Some(pia_options);
    let c = r.card(db, "Rabble Rousing")?;
    c.etb = Some(rabble_hide);
    at_once(c, Event::Etb, false);
    c.attack = Some(rabble_play);
    at_once(c, Event::Attack, false);
    r.card(db, "Rapid Hybridization")?.resolve = Some(hybrid);
    let c = r.card(db, "Retreat to Coralhelm")?;
    c.landfall = Some(coralhelm);
    at_once(c, Event::Landfall, false);
    r.card(db, "Sentinel's Eyes")?.gy_options = Some(eyes_options);
    let c = r.card(db, "Sigarda's Aid")?;
    c.etb = Some(aid_etb);
    at_once(c, Event::Etb, false);
    let c = r.card(db, "Starfield Mystic")?;
    c.dies = Some(mystic_grow);
    at_once(c, Event::Dies, false);
    r.card(db, "Sunfall")?.resolve = Some(sunfall);
    let c = r.card(db, "Tajic, Legion's Edge")?;
    c.attack = Some(tajic_fs);
    at_once(c, Event::Attack, true);
    let c = r.card(db, "Tishana's Tidebinder")?;
    c.leaves = Some(tide_free);
    at_once(c, Event::Leaves, true);
    r.card(db, "Tyvar the Bellicose")?.mana_tapped = Some(tyvar);
    register_phase6(r, db)
}

/// the rest of partials.py (phase 6), in the Python's order
fn register_phase6(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Archangel Avacyn // Avacyn, the Purifier")?;
    c.dies = Some(avacyn_flag);
    at_once(c, Event::Dies, false);
    c.upkeep = Some(avacyn_flip);
    at_once(c, Event::Upkeep, false);
    let c = r.card(db, "Archfiend of Sorrows")?;
    c.gy_options = Some(archfiend_unearth);
    c.end_step = Some(archfiend_exile);
    at_once(c, Event::EndStep, false);
    r.card(db, "Aven Mindcensor")?.search_limit = Some(mindcensor);
    let c = r.card(db, KEEPER)?;
    c.options = Some(keeper);
    c.self_pt = Some(keeper_pt);
    c.etb = Some(keeper_on);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "Chain of Vapor")?;
    c.resolve = Some(chain);
    c.prio = Some(prio_0);
    let c = r.card(db, "Coat of Arms")?;
    c.etb = Some(coat_on);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "Conduit of Worlds")?;
    c.options = Some(conduit);
    c.can_cast = Some(conduit_lock);
    r.card(db, "Conspicuous Snoop")?.options = Some(snoop);
    let c = r.card(db, "Crypt Ghast")?;
    c.cast = Some(extort);
    at_once(c, Event::Cast, false);
    let c = r.card(db, "Treasure Cruise")?;
    c.resolve = Some(cruise);
    c.prio = Some(prio_48);
    c.self_cost = Some(delve_cost);
    let c = r.card(db, "Dig Through Time")?;
    c.resolve = Some(dig);
    c.prio = Some(prio_50);
    c.self_cost = Some(delve_cost);
    let c = r.card(db, "Draco")?;
    c.self_cost = Some(draco_cost);
    c.upkeep = Some(draco_upkeep);
    at_once(c, Event::Upkeep, false);
    c.prio = Some(draco_prio);
    r.card(db, "Elvish Spirit Guide")?.prio = Some(prio_0);
    r.card(db, "Simian Spirit Guide")?.prio = Some(prio_0);
    let c = r.card(db, "Enter the Infinite")?;
    c.resolve = Some(eti);
    c.prio = Some(prio_70);
    let c = r.card(db, "Faerie Mastermind")?;
    c.draw = Some(mastermind);
    at_once(c, Event::Draw, false);
    let c = r.card(db, "Gitaxian Probe")?;
    c.resolve = Some(probe);
    c.prio = Some(prio_40);
    r.card(db, "Gix, Yawgmoth Praetor")?.options = Some(gix);
    r.card(db, "Goblin Cratermaker")?.options = Some(cratermaker);
    let c = r.card(db, "Golgari Charm")?;
    c.resolve = Some(golgari_charm);
    c.hand_options = Some(golgari_opts);
    c.prio = Some(prio_0);
    r.card(db, "Grim Hireling")?.options = Some(hireling);
    let c = r.card(db, "Hope of Ghirapur")?;
    c.combat_damage = Some(hope_hit);
    at_once(c, Event::CombatDamage, true);
    c.options = Some(hope_sac);
    let c = r.card(db, "Hunter's Insight")?;
    c.resolve = Some(insight);
    c.hand_options = Some(insight_opt);
    c.prio = Some(prio_0);
    let c = r.card(db, "Lim-Dûl's Vault")?;
    c.resolve = Some(vault);
    c.prio = Some(vault_prio);
    r.card(db, "Loran of the Third Path")?.options = Some(loran);
    let c = r.card(db, "Massacre Girl")?;
    c.etb = Some(massacre);
    at_once(c, Event::Etb, false);
    c.prio = Some(massacre_prio);
    for name in ["Mishra's Bauble", "Urza's Bauble"] {
        r.card(db, name)?.options = Some(bauble);
    }
    r.card(db, "Mogg Fanatic")?.options = Some(fanatic);
    r.card(db, "Multani, Yavimaya's Avatar")?.gy_options = Some(multani);
    let c = r.card(db, "Muxus, Goblin Grandee")?;
    c.attack = Some(muxus_attack);
    at_once(c, Event::Attack, false);
    let c = r.card(db, "Oath of Teferi")?;
    c.etb = Some(oath);
    at_once(c, Event::Etb, false);
    c.end_step = Some(oath_back);
    at_once(c, Event::EndStep, false);
    r.card(db, "Paradise Druid")?.grant_kw = Some(pdruid);
    r.card(db, "Pashalik Mons")?.options = Some(mons);
    r.card(db, "Quirion Ranger")?.extra_mana = Some(quirion);
    r.card(db, "Ranger-Captain of Eos")?.options = Some(ranger_options);
    r.card(db, "Wirewood Symbiote")?.extra_mana = Some(symbiote);
    for name in ["Wheel of Fortune", "Reforge the Soul"] {
        let c = r.card(db, name)?;
        c.resolve = Some(wheel_spell);
        c.prio = Some(wheel_prio);
    }
    if db.id(MOLECULE_MAN).is_some() {
        r.card(db, MOLECULE_MAN)?.prio = Some(molecule_man_prio);
    }
    r.card(db, "Sai, Master Thopterist")?.options = Some(sai);
    let c = r.card(db, "Sakashima's Protege")?;
    c.etb = Some(protege);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "Skyclave Apparition")?;
    c.leaves = Some(skyclave_leave);
    at_once(c, Event::Leaves, false);
    let c = r.card(db, "Starfield of Nyx")?;
    c.etb = Some(starfield_etb);
    at_once(c, Event::Etb, true);
    c.upkeep = Some(starfield_upkeep);
    at_once(c, Event::Upkeep, true);
    c.dies = Some(starfield_dies);
    at_once(c, Event::Dies, true);
    c.leaves = Some(starfield_gone);
    at_once(c, Event::Leaves, true);
    let c = r.card(db, "Tekuthal, Inquiry Dominus")?;
    c.options = Some(tekuthal);
    c.grant_kw = Some(tekuthal_kw);
    r.card(db, "Temur Sabertooth")?.options = Some(sabertooth);
    let c = r.card(db, "The One Ring")?;
    c.etb = Some(ring);
    at_once(c, Event::Etb, false);
    c.upkeep = Some(ring_burden);
    at_once(c, Event::Upkeep, false);
    c.options = Some(ring_draw);
    c.prio = Some(ring_prio);
    let c = r.card(db, "Tishana's Tidebinder")?;
    c.etb = Some(tide_etb_you);
    at_once(c, Event::Etb, false);
    r.card(db, "Voltaic Key")?.extra_mana = Some(voltaic_key);
    let c = r.card(db, "Whirler Rogue")?;
    c.attack = Some(whirler);
    at_once(c, Event::Attack, true);
    c.etb = Some(whirler_etb);
    at_once(c, Event::Etb, false);
    Ok(())
}

/// --- model-gaps-a4: the player Hope of Ghirapur (or Marvin using its ability) dealt combat damage this turn
pub(crate) fn hit_players(g: &Game, src: PermId) -> Vec<PlayerId> {
    let Some(Val::List(hit)) = data_val(g, src, DataKey::Hit) else { return vec![] };
    match (&hit[0], &hit[1]) {
        (Val::Stamp(st), Val::Player(d)) if *st == g.turn_stamp() && g.player(*d).alive => vec![*d],
        _ => vec![],
    }
}
