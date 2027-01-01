//! The cheap spells of the Vivi Ornitier cEDH benchmark list (part A): pumps, free spells and their alternative costs,
//! tutors. Each works for the AI and for a person; the AI's uses are the plain ones (a kill, a lethal attack, a fight
//! it wins), not a deck plan.
//!
//! - Alternative costs (`Registry` `alt_cost`, a person chooses the card or land): **Cave-In**, **Mogg Salvage**,
//!   **Submerge**, **Thunderclap**; **Pyrokinesis** (its slot is in `t6_redirects`) also asks a person its targets and
//!   split.
//! - Pumps: **Blazing Shoal**, **Wild Ride** (harmonize), **Crowd's Favor** (convoke), **Secret Identity**.
//! - **Boomerang Basics**, **Merchant Scroll**, **Warrior's Oath**.

use super::partials::{eot_kw, remove_card};
use super::vivi_cards::{Asked, Pay, Way, creature_targets, set_tapped};
use crate::ai::lethal::{self, Blow};
use crate::ai::{brain, guards, search};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::altcost;
use crate::engine::cast::{cast_card, castable};
use crate::engine::chars::{colors, land_types};
use crate::engine::mana::{can_pay_price, cost_of, pay_price};
use crate::engine::stack::settle_stack;
use crate::engine::turn;
use crate::engine::values::{
    epow, etgh, hand_proper, protected_from, pval, untargetable, untargetable_by_its_controller,
};
use crate::engine::zones::{bounce, draw, max_by, min_by};
use crate::engine::cost::Paid;
use crate::flow::Res;
use crate::hooks::{Action, AltCost, Assign, Opt, Registry};
use crate::human::{Target, choices, is_human, legal, mana};
use crate::ids::{CardId, PermId, PlayerId};
use crate::rng::Rng;
use crate::state::{Ctx, Game, Step};
use crate::sym::Sym;

const SHOAL: &str = "Blazing Shoal";
const FAVOR: &str = "Crowd's Favor";
const IDENTITY: &str = "Secret Identity";
const BOOMERANG: &str = "Boomerang Basics";
pub const OATH: &str = "Warrior's Oath";
const PYRO: &str = "Pyrokinesis";
pub const RIDE: &str = "Wild Ride";
const CAVE: &str = "Cave-In";

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn red() -> Colors {
    Colors::from_letters("R")
}

fn blue() -> Colors {
    Colors::from_letters("U")
}

fn action(utility: f64, label: &str, f: crate::hooks::PlanFn, c: CardId) -> Opt {
    Opt { utility, label: label.into(), act: Some(Action::Plan { f, arg: c.0 as i64 }) }
}

// ================================================================== cards and lands given up as a cost
/// the red cards in p's hand other than `card` (a card exiled "for this turn" is not in the hand)
pub fn red_cards(g: &Game, p: PlayerId, card: CardId) -> Vec<CardId> {
    hand_proper(g, p).into_iter().filter(|&x| x != card && g.db.get(x).colors.has('R')).collect()
}

/// p exiles one of `cands` from hand: a person picks, the AI gives up the least useful. None: cancelled or none
fn choose_pitch(g: &Game, p: PlayerId, cands: &[CardId], what: &str) -> Res<Option<CardId>> {
    if !is_human(g, p) {
        return Ok(min_by(cands, |c| crate::engine::tutors::card_worth(g, p, c, false)));
    }
    let labels: Vec<String> = cands.iter().map(|&c| cname(g, c).to_string()).collect();
    let prompt = format!("{what}: exile which red card from your hand?");
    Ok(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?.map(|k| cands[k]))
}

pub fn exile_from_hand(g: &mut Game, p: PlayerId, x: CardId, what: &str) {
    let pl = g.player_mut(p);
    remove_card(&mut pl.hand, x);
    pl.exile.push(x);
    crate::glog!(g, "    {} exiles {} ({what})", pname(g, p), cname(g, x));
}

/// exile a red card instead of the mana cost: the alternative cost of Cave-In and Pyrokinesis
pub fn pitch_red(g: &mut Game, p: PlayerId, card: CardId) -> Res<bool> {
    let cands = red_cards(g, p, card);
    let what = cname(g, card).to_string();
    let Some(x) = choose_pitch(g, p, &cands, &what)? else { return Ok(false) };
    exile_from_hand(g, p, x, &what);
    Ok(true)
}

fn cave_ok(g: &Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> bool {
    !red_cards(g, p, card).is_empty()
}

fn cave_pay(g: &mut Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> Res<Paid> {
    pitch_red(g, p, card).map(Paid)
}

fn one_card(_g: &Game, _p: PlayerId, _c: CardId, _spell: Option<CardId>) -> f64 {
    1.0
}

/// p's lands of the basic type with colour letter `t` ('R' a Mountain, 'U' an Island, 'G' a Forest)
fn lands_of(g: &Game, p: PlayerId, t: char) -> Vec<PermId> {
    g.player(p)
        .lands
        .iter()
        .copied()
        .filter(|&l| g.perm(l).on_bf && !g.perm(l).phased && land_types(g, l).has(t))
        .collect()
}

fn free_if(g: &Game, p: PlayerId, theirs: char, mine: char) -> bool {
    !lands_of(g, p, mine).is_empty() && g.opps(p).any(|q| !lands_of(g, q, theirs).is_empty())
}

fn salvage_ok(g: &Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> bool {
    free_if(g, p, 'U', 'R')
}

fn submerge_ok(g: &Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> bool {
    free_if(g, p, 'G', 'U')
}

fn free_pay(_g: &mut Game, _p: PlayerId, _c: CardId, _spell: Option<CardId>) -> Res<Paid> {
    Ok(Paid(true))
}

fn nothing(_g: &Game, _p: PlayerId, _c: CardId, _spell: Option<CardId>) -> f64 {
    0.0
}

fn clap_ok(g: &Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> bool {
    !lands_of(g, p, 'R').is_empty()
}

/// Thunderclap: sacrifice a Mountain (a person picks which; the AI a tapped one, then a basic one)
fn clap_pay(g: &mut Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> Res<Paid> {
    let mountains = lands_of(g, p, 'R');
    let pick = if is_human(g, p) {
        crate::human::cards::pick_perm(
            g,
            p,
            "choose",
            "Thunderclap: sacrifice which Mountain?",
            &mountains,
            Some("cancel"),
        )?
    } else {
        max_by(&mountains, |l| {
            let basic = g.perm(l).cd.is_some_and(|c| g.db.get(c).basic);
            (if g.perm(l).tapped { 2.0 } else { 0.0 }) + (if basic { 1.0 } else { 0.0 })
        })
    };
    let Some(l) = pick else { return Ok(Paid(false)) };
    crate::impls::lands::sac_land(g, p, l)?;
    Ok(Paid(true))
}

fn land_lost(_g: &Game, _p: PlayerId, _c: CardId, _spell: Option<CardId>) -> f64 {
    2.0
}

/// what a person's "how do you pay?" offers for these cards
pub fn alt_label(name: &str) -> Option<&'static str> {
    Some(match name {
        CAVE => "exile a red card from your hand instead",
        "Mogg Salvage" | "Submerge" => "cast it without paying its mana cost",
        "Thunderclap" => "sacrifice a Mountain instead",
        _ => return None,
    })
}

// ================================================================== Cave-In (the AI's cast)
/// the AI sweeps when it finishes every opponent, or when the 2 damage takes clearly more from them than from it
fn cave_value(g: &Game, p: PlayerId, c: CardId) -> Option<f64> {
    let two = |q: PlayerId| lethal::finishes(g, q, &[Blow::spell(p, 2 - lethal::cast_gain(g, q, p, c))]);
    if lethal::finishes(g, p, &[Blow::spell(p, 2)]) {
        return None;
    }
    if g.opps(p).all(two) {
        return Some(60.0);
    }
    let dies = |q: PlayerId| -> f64 {
        let hit = |m: &PermId| g.is_creature(*m) && etgh(g, *m) <= 2 && !g.perm(*m).phased;
        g.player(q).perms.iter().filter(|m| hit(m)).map(|&m| pval(g, m)).sum()
    };
    let net = g.opps(p).map(dies).sum::<f64>() - 1.2 * dies(p);
    (net >= 4.0).then(|| net / 2.0)
}

fn cave_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some(utility) = cave_value(g, p, c) else { return Ok(vec![]) };
    let (gn, pips) = cost_of(g, p, c).parts();
    let payable = altcost::available(g, p, c, None) || can_pay_price(g, p, c, gn, &pips, false);
    if post.is_none() || g.active != Some(p) || !payable || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    Ok(vec![action(utility, CAVE, cave_go, c)])
}

fn cave_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let cost = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) {
        return Ok(false);
    }
    let paid = if altcost::use_alt(g, p, c, None, &cost) {
        altcost::pay_alt(g, p, c, None)?.ok()
    } else {
        pay_price(g, p, c, cost.generic(), cost.pips(), false)?
    };
    if !paid {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default())
}

// ================================================================== a person's payment and target
/// choose a creature for `what`; None: backed out
fn pick_creature(g: &Game, p: PlayerId, what: &str, cands: &[PermId]) -> Res<Option<PermId>> {
    let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    Ok(choices::choose(g, p, "target", what, &labels, Some("cancel"), None)?.map(|k| cands[k]))
}

// ================================================================== Blazing Shoal
/// "Target creature gets +X/+0 until end of turn."
fn shoal_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|t| creature_targets(g, p, red()).contains(t)) {
        super::common::eot(g, t, ctx.x, 0);
        crate::glog!(g, "    {} gets +{}/+0", g.perm(t).name, ctx.x);
    }
    Ok("gy")
}

fn pitches(g: &Game, p: PlayerId, c: CardId) -> Vec<CardId> {
    red_cards(g, p, c)
}

fn ask_shoal(g: &mut Game, p: PlayerId, c: CardId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    let targets = creature_targets(g, p, red());
    if targets.is_empty() {
        return Ok(Asked::Refused(format!("{SHOAL} needs a creature to target.")));
    }
    let mut pay = way.pay(); // `pips` {R}{R} and the taxes; X comes on top
    let mut x = 0;
    if !way.free {
        let tax = altcost::tax(g, p, c);
        let cands = pitches(g, p, c);
        let can_pay = mana::card_cost_problem(g, p, c, pay.gn, &pay.pips);
        let can_pitch = way.alt_ok && !cands.is_empty() && mana::card_cost_problem(g, p, c, tax, "").is_none();
        let mut labels = vec![];
        if can_pay.is_none() {
            labels.push("pay {X}{R}{R}".to_string());
        }
        if can_pitch {
            labels.push("exile a red card with mana value X from your hand instead".to_string());
        }
        if labels.is_empty() {
            return Ok(Asked::Refused(format!("Can't cast {SHOAL}. {}", can_pay.unwrap_or_default())));
        }
        let prompt = format!("{SHOAL}: how do you pay?");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Asked::Backed);
        };
        if can_pitch && k + 1 == labels.len() {
            let names: Vec<String> =
                cands.iter().map(|&x| format!("{} (X = {})", cname(g, x), g.db.get(x).cmc)).collect();
            let prompt = format!("{SHOAL}: exile which red card?");
            let Some(k) = choices::choose(g, p, "choose", &prompt, &names, Some("cancel"), None)? else {
                return Ok(Asked::Backed);
            };
            x = g.db.get(cands[k]).cmc;
            pay = Pay { gn: tax, pips: String::new(), pitch: Some(cands[k]), ..Pay::default() };
        } else {
            // what X adds to the price once every reduction and Trinisphere's minimum have their say (601.2f)
            let at = |g: &Game, x: u32| crate::engine::mana::cost_of_x(g, p, c, x as i32).generic();
            let more = |g: &Game, x: u32| at(g, x).saturating_sub(at(g, 0));
            let mut top = 0;
            while top < 40 && mana::card_cost_problem(g, p, c, pay.gn + more(g, top + 1), &pay.pips).is_none() {
                top += 1;
            }
            let xs: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
            let prompt = format!("{SHOAL}: choose X");
            let Some(k) = choices::choose(g, p, "choose", &prompt, &xs, Some("cancel"), None)? else {
                return Ok(Asked::Backed);
            };
            x = k as u32;
            pay.gn += more(g, x);
        }
    }
    let Some(t) = pick_creature(g, p, &format!("{SHOAL}: which creature gets +{x}/+0?"), &targets)? else {
        return Ok(Asked::Backed);
    };
    (ctx.target, ctx.x) = (Some(t), x as i32);
    Ok(Asked::Go(pay))
}

// ------------------------------------------------------------------ the AI's combat tricks
/// p's attackers nothing blocks, and what one of them must gain to finish d when `c` pumps it (`ai::lethal`)
fn lethal_need(g: &Game, p: PlayerId, c: CardId, atk: &[PermId], d: PlayerId, assign: &Assign) -> Vec<(PermId, i32)> {
    let open: Vec<PermId> =
        atk.iter().copied().filter(|&m| g.perm(m).on_bf && !assign.iter().any(|x| x.0 == m)).collect();
    lethal::boost_needed(g, p, d, &open, lethal::cast_gain(g, d, p, c))
}

fn shoal_blocks(g: &mut Game, c: CardId, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    if is_human(g, p) || !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(());
    }
    let targets = creature_targets(g, p, red());
    let needs = lethal_need(g, p, c, atk, d, assign);
    let Some((t, need)) = needs.into_iter().filter(|n| targets.contains(&n.0)).min_by_key(|n| n.1) else {
        return Ok(());
    };
    let tax = altcost::tax(g, p, c);
    // the cheapest red card that reaches, else X from mana
    let card =
        min_by(&pitches(g, p, c).into_iter().filter(|&x| g.db.get(x).cmc as i32 >= need).collect::<Vec<_>>(), |x| {
            g.db.get(x).cmc as f64
        });
    let pitch = card.filter(|_| can_pay_price(g, p, c, tax, "", false));
    let x = pitch.map_or(need, |y| g.db.get(y).cmc as i32);
    let ctx = Ctx { target: Some(t), x, ..Ctx::default() };
    let _ = crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, |h| match pitch {
        Some(y) => {
            if !pay_price(h, p, c, tax, "", false)? {
                return Ok(false);
            }
            exile_from_hand(h, p, y, SHOAL);
            Ok(true)
        }
        None => {
            let (gn, pips) = crate::engine::mana::cost_of_x(h, p, c, need).parts(); // {X}{R}{R}: X is in the total (601.2f)
            pay_price(h, p, c, gn, &pips, false)
        }
    })?;
    Ok(())
}

// ================================================================== Crowd's Favor
/// "Target creature gets +1/+0 and gains first strike until end of turn."
fn favor_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|t| creature_targets(g, p, red()).contains(t)) {
        super::common::eot(g, t, 1, 0);
        eot_kw(g, t, "first strike");
    }
    Ok("gy")
}

/// p's untapped creatures, which convoke may tap (summoning-sick ones too)
fn untapped(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).tapped && !g.perm(m).phased).collect()
}

/// what one convoking creature m pays of (generic left, {R} left): a red creature the {R}, any creature {1} (702.51a)
fn convoke_one(g: &Game, m: PermId, generic: &mut u32, red_left: &mut u32) -> bool {
    if *red_left > 0 && colors(g, m).has('R') {
        *red_left -= 1;
    } else if *generic > 0 {
        *generic -= 1;
    } else {
        return false;
    }
    true
}

/// how the AI would pay {R} (and taxes): the creatures it taps (none when its mana pays) and the mana left to pay
fn favor_plan(g: &mut Game, p: PlayerId, c: CardId, keep: &[PermId]) -> Option<(Vec<PermId>, u32, String)> {
    let (gn, pips) = cost_of(g, p, c).parts();
    if can_pay_price(g, p, c, gn, &pips, false) {
        return Some((vec![], gn, pips));
    }
    // all that can convoke; if that leaves the rest unpayable, hold back one creature at a time (a mana creature that
    // convokes makes no mana)
    let creatures = untapped(g, p);
    for held in std::iter::once(None).chain(creatures.iter().copied().map(Some)) {
        let (mut gen_left, mut red_left) = (gn, pips.len() as u32);
        let mut tapped = vec![];
        for &m in &creatures {
            if Some(m) != held && !keep.contains(&m) && convoke_one(g, m, &mut gen_left, &mut red_left) {
                tapped.push(m);
            }
        }
        let rest = "R".repeat(red_left as usize);
        set_tapped(g, &tapped, true);
        let ok = can_pay_price(g, p, c, gen_left, &rest, false);
        set_tapped(g, &tapped, false);
        if ok {
            return Some((tapped, gen_left, rest));
        }
    }
    None
}

fn favor_blocks(g: &mut Game, c: CardId, p: PlayerId, atk: &[PermId], _d: PlayerId, assign: &mut Assign) -> Res {
    if is_human(g, p) || !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(());
    }
    let targets = creature_targets(g, p, red());
    // a blocked attacker that dies as it stands and kills its blocker first with +1/+0 and first strike
    let pick = atk.iter().copied().find(|&a| {
        let blockers: Vec<PermId> = assign.iter().filter(|x| x.0 == a).map(|x| x.1).collect();
        let [b] = blockers[..] else { return false };
        g.perm(a).on_bf && targets.contains(&a) && epow(g, b) >= etgh(g, a) && epow(g, a) + 1 >= etgh(g, b)
    });
    let Some(t) = pick else { return Ok(()) };
    let Some((tap, gn, pips)) = favor_plan(g, p, c, atk) else { return Ok(()) };
    let ctx = Ctx { target: Some(t), ..Ctx::default() };
    let _ = crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, |h| {
        set_tapped(h, &tap, true); // convoke
        let paid = pay_price(h, p, c, gn, &pips, false)?;
        if !paid {
            set_tapped(h, &tap, false);
        }
        Ok(paid)
    })?;
    Ok(())
}

fn ask_favor(g: &mut Game, p: PlayerId, c: CardId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    let targets = creature_targets(g, p, red());
    if targets.is_empty() {
        return Ok(Asked::Refused(format!("{FAVOR} needs a creature to target.")));
    }
    let Some(t) = pick_creature(g, p, &format!("{FAVOR}: +1/+0 and first strike on which creature?"), &targets)? else {
        return Ok(Asked::Backed);
    };
    ctx.target = Some(t);
    let mut pay = way.pay();
    let (mut gen_left, mut red_left) = (pay.gn, pay.pips.len() as u32);
    let mut tap: Vec<PermId> = vec![];
    while gen_left + red_left > 0 {
        let cands: Vec<PermId> = untapped(g, p)
            .into_iter()
            .filter(|m| !tap.contains(m) && (gen_left > 0 || (red_left > 0 && colors(g, *m).has('R'))))
            .collect();
        if cands.is_empty() {
            break;
        }
        let mut labels: Vec<String> =
            cands.iter().map(|&m| format!("tap {}", legal::describe_target(g, p, Target::Perm(m)))).collect();
        labels.push("pay the rest with mana".into());
        let prompt = format!("{FAVOR}: convoke with which creature?");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Asked::Backed);
        };
        let Some(&m) = cands.get(k) else { break };
        if convoke_one(g, m, &mut gen_left, &mut red_left) {
            tap.push(m);
        }
    }
    let rest = "R".repeat(red_left as usize);
    set_tapped(g, &tap, true);
    let why = mana::card_cost_problem(g, p, c, gen_left, &rest);
    set_tapped(g, &tap, false);
    if let Some(why) = why {
        return Ok(Asked::Refused(format!("Can't cast {FAVOR}. {why}")));
    }
    (pay.gn, pay.pips, pay.tap) = (gen_left, rest, tap);
    Ok(Asked::Go(pay))
}

// ================================================================== Secret Identity
/// Conceal or Reveal on a creature you control, until end of turn
fn identity_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| identity_targets(g, p).contains(&t)) else { return Ok("gy") };
    let reveal = ctx.mode == Some("reveal");
    let x = g.perm_mut(t);
    x.eot_base = Some(if reveal { (3, 4) } else { (1, 1) });
    x.eot_type = Some(if reveal { "hero" } else { "citizen" });
    for kw in if reveal { &["flying", "vigilance"][..] } else { &["hexproof"][..] } {
        eot_kw(g, t, kw);
    }
    crate::glog!(g, "    {} is {}", g.perm(t).name, if reveal { "revealed: a 3/4 Hero" } else { "concealed" });
    Ok("gy")
}

fn identity_targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    creature_targets(g, p, blue()).into_iter().filter(|&m| owner(g, m) == p).collect()
}

fn ask_identity(g: &mut Game, p: PlayerId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    let targets = identity_targets(g, p);
    if targets.is_empty() {
        return Ok(Asked::Refused(format!("{IDENTITY} needs a creature you control to target.")));
    }
    let modes = [
        "Conceal: a Citizen, base 1/1, with hexproof".to_string(),
        "Reveal: a Hero, base 3/4, with flying and vigilance".to_string(),
    ];
    let prompt = format!("{IDENTITY}: choose one");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &modes, Some("cancel"), None)? else {
        return Ok(Asked::Backed);
    };
    let Some(t) = pick_creature(g, p, &format!("{IDENTITY}: which creature of yours?"), &targets)? else {
        return Ok(Asked::Backed);
    };
    ctx.target = Some(t);
    ctx.mode = Some(if k == 1 { "reveal" } else { "conceal" });
    Ok(Asked::Go(way.pay()))
}

/// the AI reveals an unblocked attacker when 3 power finishes the defender
fn identity_blocks(g: &mut Game, c: CardId, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    if is_human(g, p) || !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(());
    }
    let targets = identity_targets(g, p);
    // what changes: base power becomes 3
    let needs = lethal_need(g, p, c, atk, d, assign);
    let pick = needs.into_iter().find(|n| targets.contains(&n.0) && 3 - g.perm(n.0).pow >= n.1);
    let Some((t, _)) = pick else { return Ok(()) };
    let (gn, pips) = cost_of(g, p, c).parts();
    let ctx = Ctx { target: Some(t), mode: Some("reveal"), ..Ctx::default() };
    let pay = |h: &mut Game| pay_price(h, p, c, gn, &pips, false);
    let _ = crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, pay)?;
    Ok(())
}

// ================================================================== Wild Ride
/// "Target creature gets +3/+0 and gains haste until end of turn." Cast with harmonize, it is exiled.
fn ride_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|t| creature_targets(g, p, red()).contains(t)) {
        super::common::eot(g, t, 3, 0);
        eot_kw(g, t, "haste");
    }
    Ok(if ctx.from_gy { "exile" } else { "gy" })
}

/// the AI's Ride: a creature that could not attack without haste, or any attacker when +3 finishes an opponent
fn ride_pick(g: &Game, p: PlayerId, c: CardId) -> Option<(PermId, f64)> {
    let mine: Vec<PermId> = creature_targets(g, p, red())
        .into_iter()
        .filter(|&m| owner(g, m) == p && !g.perm(m).noatk && !g.perm(m).tapped)
        .collect();
    let ready = |m: PermId| !g.perm(m).sick || crate::engine::combat::has_haste(g, m);
    let swing: Vec<PermId> = mine.iter().copied().filter(|&m| ready(m)).collect();
    // does +3 (and haste) on `m` let the attack finish q, who blocks what they can?
    let finishing = |m: PermId| {
        let with: Vec<PermId> = swing.iter().copied().chain((!ready(m)).then_some(m)).collect();
        g.opps(p).any(|q| {
            let gain = lethal::cast_gain(g, q, p, c);
            !lethal::finishes_through(g, p, q, &swing, None)
                && lethal::finishes_through_after(g, p, q, &with, Some((m, 3)), gain)
        })
    };
    let best = max_by(&mine, |m| (if ready(m) { 0.0 } else { 100.0 }) + epow(g, m) as f64)?;
    if let Some(m) = std::iter::once(best).chain(mine.iter().copied()).find(|&m| finishing(m)) {
        return Some((m, FINISHING));
    }
    (!ready(best)).then_some((best, 1.5 + epow(g, best) as f64 / 4.0))
}

fn main_phase_one(g: &Game, p: PlayerId, post: Option<bool>) -> bool {
    post == Some(false) && g.active == Some(p) && g.step == Step::Main1
}

fn ride_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !main_phase_one(g, p, post) || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    let (gn, pips) = cost_of(g, p, c).parts();
    let Some((_, utility)) = ride_pick(g, p, c) else { return Ok(vec![]) };
    if !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(vec![]);
    }
    Ok(vec![action(utility, RIDE, ride_go, c)])
}

fn ride_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let (gn, pips) = cost_of(g, p, c).parts();
    let Some((t, _)) = ride_pick(g, p, c) else { return Ok(false) };
    if !g.player(p).hand.contains(&c) || !pay_price(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })
}

/// harmonize {4}{R}: the generic part left after tapping a creature of power `power` (and after taxes)
fn harmonize_generic(g: &Game, p: PlayerId, c: CardId, power: i32) -> u32 {
    (4 + altcost::tax(g, p, c)).saturating_sub(power.max(0) as u32)
}

fn ride_gy_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let human = is_human(g, p);
    if (!human && !main_phase_one(g, p, post)) || !g.player(p).gy.contains(&c) || !castable(g, p, c, "gy") {
        return Ok(vec![]);
    }
    if creature_targets(g, p, red()).is_empty() {
        return Ok(vec![]);
    }
    let payable = if human {
        untapped(g, p).into_iter().map(Some).chain([None]).any(|m| payable_tapping(g, p, c, m))
    } else {
        harmonize_plan(g, p, c).is_some()
    };
    if !payable {
        return Ok(vec![]);
    }
    let utility = ride_pick(g, p, c).map_or(1.0, |(_, u)| u - 0.5);
    Ok(vec![action(utility, "harmonize Wild Ride ({4}{R}, tap a creature to reduce)", harmonize_go, c)])
}

/// can p pay the harmonize cost with `tapper` tapped for it? (a mana creature tapped that way makes no mana)
fn payable_tapping(g: &mut Game, p: PlayerId, c: CardId, tapper: Option<PermId>) -> bool {
    let generic = harmonize_generic(g, p, c, tapper.map_or(0, |m| epow(g, m)));
    if let Some(m) = tapper {
        g.perm_mut(m).tapped = true;
    }
    let ok = can_pay_price(g, p, c, generic, "R", false);
    if let Some(m) = tapper {
        g.perm_mut(m).tapped = false;
    }
    ok
}

/// the AI's harmonize: its target, and the creature it taps (the most power that leaves the cost payable). When the ride
/// is to finish an opponent, the payment is tried on a copy first: the attack must still finish after it.
fn harmonize_plan(g: &mut Game, p: PlayerId, c: CardId) -> Option<(PermId, Option<PermId>)> {
    let (t, utility) = ride_pick(g, p, c)?;
    let mut tappers: Vec<PermId> = untapped(g, p).into_iter().filter(|&m| m != t).collect();
    tappers.sort_by_key(|&m| std::cmp::Reverse(epow(g, m)));
    for m in tappers.into_iter().map(Some).chain([None]) {
        if !payable_tapping(g, p, c, m) {
            continue;
        }
        if utility >= FINISHING {
            let mut after = crate::ai::search::clone(g);
            let generic = harmonize_generic(&after, p, c, m.map_or(0, |m| epow(&after, m)));
            if let Some(m) = m {
                after.perm_mut(m).tapped = true;
            }
            if !matches!(pay_price(&mut after, p, c, generic, "R", false), Ok(true))
                || ride_pick(&after, p, c).is_none_or(|(_, u)| u < FINISHING)
            {
                continue;
            }
        }
        return Some((t, m));
    }
    None
}

/// `ride_pick`'s utility for a ride that finishes an opponent
const FINISHING: f64 = 8.0;

fn harmonize_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    let human = is_human(g, p);
    let (target, tapper) = if human {
        let targets = creature_targets(g, p, red());
        let Some(t) = pick_creature(g, p, "Wild Ride: +3/+0 and haste on which creature?", &targets)? else {
            return Ok(true);
        };
        let cands = untapped(g, p);
        let mut labels: Vec<String> = cands
            .iter()
            .map(|&m| format!("tap {} (power {})", legal::describe_target(g, p, Target::Perm(m)), epow(g, m)))
            .collect();
        labels.push("tap no creature".into());
        let prompt = "Harmonize: tap which creature to reduce the cost?";
        let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("cancel"), None)? else {
            return Ok(true);
        };
        (t, cands.get(k).copied())
    } else {
        let Some(plan) = harmonize_plan(g, p, c) else { return Ok(false) };
        (plan.0, plan.1)
    };
    let generic = harmonize_generic(g, p, c, tapper.map_or(0, |m| epow(g, m)));
    if !payable_tapping(g, p, c, tapper) {
        return Ok(false);
    }
    if let Some(m) = tapper {
        g.perm_mut(m).tapped = true;
    }
    if !pay_price(g, p, c, generic, "R", false)? {
        if let Some(m) = tapper {
            g.perm_mut(m).tapped = false;
        }
        return Ok(false);
    }
    cast_card(g, p, c, "gy", Ctx { target: Some(target), ..Ctx::default() })?;
    Ok(true)
}

// ================================================================== Boomerang Basics
/// "Return target nonland permanent to its owner's hand. If you controlled that permanent, draw a card."
fn boomerang_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| nonland_targets(g, p).contains(&t)) else {
        crate::glog!(g, "    {BOOMERANG} fizzles (no legal target)");
        return Ok("gy");
    };
    let yours = owner(g, t) == p;
    bounce(g, t)?;
    if yours {
        draw(g, p, 1, false)?;
    }
    Ok("gy")
}

fn nonland_targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            let land = crate::engine::values::ptypes(g, m).has(Types::LAND);
            let hidden = if x.owner == p { untargetable_by_its_controller(g, m, blue()) } else { untargetable(g, m) };
            !x.phased && !land && !hidden && !protected_from(g, m, blue())
        })
        .collect()
}

fn ask_boomerang(g: &mut Game, p: PlayerId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    if way.zone == "hand"
        && !way.free
        && let Some(why) = legal::sorcery_timing(g, p)
    {
        return Ok(Asked::Refused(why));
    }
    let targets = nonland_targets(g, p);
    if targets.is_empty() {
        return Ok(Asked::Refused(format!("{BOOMERANG} needs a nonland permanent to target.")));
    }
    let prompt = format!("{BOOMERANG}: return which nonland permanent?");
    let Some(t) = pick_creature(g, p, &prompt, &targets)? else { return Ok(Asked::Backed) };
    ctx.target = Some(t);
    Ok(Asked::Go(way.pay()))
}

// ================================================================== Pyrokinesis (a person's)
/// the person's division of the 4 damage (`ctx.perms`: one entry for each point) as it resolves
pub fn pyro_person_split(g: &mut Game, p: PlayerId, ctx: &Ctx) -> Res {
    let legal_now = creature_targets(g, p, red());
    let mut shares: Vec<(PermId, i32)> = vec![];
    for &m in &ctx.perms {
        match shares.iter_mut().find(|s| s.0 == m) {
            Some(s) => s.1 += 1,
            None => shares.push((m, 1)),
        }
    }
    for (m, n) in shares {
        if legal_now.contains(&m) && g.perm(m).on_bf && !untargetable(g, m) {
            choices::apply_damage(g, p, Target::Perm(m), n, PYRO, "burn")?;
        }
    }
    Ok(())
}

fn ask_pyro(g: &mut Game, p: PlayerId, c: CardId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    let targets = creature_targets(g, p, red());
    // (a free cast an effect offers may still be made with no target, CR 115.6: "any number of target creatures")
    if targets.is_empty() && !way.free {
        return Ok(Asked::Refused(format!("{PYRO} needs a creature to damage.")));
    }
    let mut pay = way.pay();
    if !way.free {
        let can_pay = mana::card_cost_problem(g, p, c, pay.gn, &pay.pips);
        let can_pitch = way.alt_ok && altcost::available(g, p, c, None);
        let mut labels = vec![];
        if can_pay.is_none() {
            labels.push(format!("pay {}", mana::cost_text(pay.gn, &pay.pips)));
        }
        if can_pitch {
            labels.push("exile a red card from your hand instead".to_string());
        }
        if labels.is_empty() {
            return Ok(Asked::Refused(format!("Can't cast {PYRO}. {}", can_pay.unwrap_or_default())));
        }
        let mut k = 0;
        if labels.len() > 1 {
            let prompt = format!("{PYRO}: how do you pay?");
            let Some(i) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
                return Ok(Asked::Backed);
            };
            k = i;
        }
        if can_pitch && k + 1 == labels.len() {
            pay = Pay { alt: true, ..Pay::default() };
        }
    }
    let names: Vec<String> = targets.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    let mut points: Vec<PermId> = vec![];
    for i in 1..=if targets.is_empty() { 0 } else { 4 } {
        let prompt = format!("{PYRO}: point {i} of 4 of the damage goes to which creature?");
        let Some(k) = choices::choose(g, p, "target", &prompt, &names, Some("cancel"), None)? else {
            return Ok(Asked::Backed);
        };
        points.push(targets[k]);
    }
    (ctx.perms, ctx.mode) = (points, Some("split"));
    Ok(Asked::Go(pay))
}

fn scroll_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let blue_instant = |g: &Game, c: CardId| g.db.get(c).instant && g.db.get(c).colors.has('U');
    crate::impls::t1::tutor_named(g, p, &blue_instant, 1, "hand", "Merchant Scroll")?;
    Ok("gy")
}

/// the copies the Oath is tried on: every one of them must be won
const OATH_TRIES: u64 = 3;

/// the AI takes the extra turn (and loses at its end) only when it has won by then (`oath_wins`)
fn oath_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    if g.doomed_turn.is_some() || g.extra_turns.iter().any(|&(q, _)| q == p) {
        return 0;
    }
    if oath_wins(g, p, c, false) { 85 } else { 0 }
}

/// would p win, casting the Oath now (`free`: without paying for it)? The rest of this turn and the extra turn are
/// played out on copies of the game by the AI's own main phases, attacks and blocks. A copy hides what p cannot know
/// (`search::determinize`: the opponents' hands re-dealt, p's library shuffled) and draws its own random numbers, so
/// nothing in this game changes; inside a copy no further play-out is tried
fn oath_wins(g: &Game, p: PlayerId, c: CardId, free: bool) -> bool {
    if g.in_search || g.active != Some(p) || !matches!(g.step, Step::Main1 | Step::Main2) {
        return false;
    }
    if !free {
        let (gn, pips) = cost_of(g, p, c).parts();
        if !can_pay_price(g, p, c, gn, &pips, false) {
            return false;
        }
    }
    let seed = g.rng.clone().next_u64(); // a copy's draw: the game's own generator stays where it is
    (0..OATH_TRIES).all(|k| {
        let mut rng = Rng::named(&format!("oath:{}:{}:{k}:{seed}", g.round, p.index()));
        let mut after = search::copy_of(g);
        after.in_search = true;
        (after.work_cap, after.board_cap) = (after.work + g.settings.search.playout_work, None);
        guards::hide(&mut after, p, &mut rng);
        after.rng = Rng::from_u64(rng.next_u64());
        // a defender that chumps keeps fewer blockers for the extra turn, one that holds back keeps more: both are tried
        after.chump_policy = [Some(true), Some(false), None][(k % 3) as usize];
        oath_played(&mut after, p, c, free).unwrap_or(false) // cut short by its budget: not shown to win
    })
}

/// casts the Oath in the copy, then plays this turn out from the step in progress, and the extra turn
fn oath_played(g: &mut Game, p: PlayerId, c: CardId, free: bool) -> Res<bool> {
    // (a card p does not hold: a tutor weighing it, or a free cast from where it lies)
    let pl = g.player_mut(p);
    if !pl.hand.contains(&c) {
        if let Some(i) = pl.library.iter().position(|&x| x == c) {
            pl.library.remove(i);
        }
        pl.hand.push(c);
    }
    let ctx = Ctx { mode: Some("planned"), ..Ctx::default() }; // (the question is not asked again)
    let cast = if free { cast_card(g, p, c, "hand", ctx)? } else { brain::do_cast_with(g, p, c, None, ctx)? };
    if !cast {
        return Ok(false);
    }
    if !g.stack.is_empty() || !g.trig_queue.is_empty() {
        settle_stack(g)?;
    }
    if !g.over && g.player(p).alive {
        let step = g.step;
        turn::continue_turn(g, p, step)?;
        turn::run_extra_turns(g)?;
    }
    Ok(g.winner == Some(p))
}

/// the Oath resolving: an AI that cast it plays the turns that are left as its play-out did (`search::enabled`)
fn oath_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    // (only the Oath its caster's own play-out chose: one copied or stolen leaves the extra turn as any other)
    if ctx.mode == Some("planned") && !is_human(g, p) {
        g.player_mut(p).played_out = true;
    }
    super::t6_godo::extra_turn_spell(g, p, c, ctx)
}

// ================================================================== a person's casting
pub fn has_person_hand(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), SHOAL | FAVOR | IDENTITY | BOOMERANG | PYRO)
}

/// the person's answers for one of this module's cards (`vivi_cards::ask`)
pub fn ask(g: &mut Game, p: PlayerId, c: CardId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    match cname(g, c) {
        SHOAL => ask_shoal(g, p, c, way, ctx),
        FAVOR => ask_favor(g, p, c, way, ctx),
        IDENTITY => ask_identity(g, p, way, ctx),
        BOOMERANG => ask_boomerang(g, p, way, ctx),
        PYRO => ask_pyro(g, p, c, way, ctx),
        // (a cast by a card's effect: a hand or graveyard cast asks these through `human::specs`)
        "Twisted Image" | RIDE => {
            let blue = cname(g, c) == "Twisted Image";
            let colors = if blue { Colors::from_letters("U") } else { red() };
            let targets = creature_targets(g, p, colors);
            let prompt = format!("{}: which creature?", cname(g, c));
            let Some(t) = pick_creature(g, p, &prompt, &targets)? else { return Ok(Asked::Backed) };
            ctx.target = Some(t);
            Ok(Asked::Go(way.pay()))
        }
        _ => Ok(Asked::Go(way.pay())),
    }
}

/// cards of this module whose free cast needs choices from the AI
pub fn ai_free_asks(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), SHOAL | FAVOR | IDENTITY | RIDE | BOOMERANG | OATH)
}

/// the AI's choices for one of them cast by a card's effect; false: not worth casting
pub fn ai_free(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> bool {
    match cname(g, c) {
        SHOAL | FAVOR => false, // a combat trick: X = 0 does nothing, and first strike outside combat neither
        OATH => {
            let wins = oath_wins(g, p, c, true);
            ctx.mode = wins.then_some("planned"); // decided before anything is paid: not asked again
            wins
        }
        IDENTITY => {
            let own = identity_targets(g, p);
            let weak = own.into_iter().filter(|&m| epow(g, m) < 3).min_by_key(|&m| epow(g, m));
            (ctx.target, ctx.mode) = (weak, Some("reveal"));
            weak.is_some()
        }
        RIDE => {
            ctx.target = ride_pick(g, p, c).map(|(t, _)| t);
            ctx.target.is_some()
        }
        BOOMERANG => {
            ctx.target = crate::ai::guards::removal_target(g, p, c);
            ctx.target.is_some()
        }
        _ => true,
    }
}

/// cards whose AI casts are this module's own options and combat tricks, never the generic cast
pub fn ai_own_options(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), SHOAL | FAVOR | IDENTITY | RIDE | CAVE | BOOMERANG)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, CAVE)?;
    c.alt_cost = Some(AltCost { mana: None, ok: cave_ok, pay: cave_pay, lost: one_card });
    c.hand_options = Some(cave_options);
    r.card(db, "Mogg Salvage")?.alt_cost = Some(AltCost { mana: None, ok: salvage_ok, pay: free_pay, lost: nothing });
    r.card(db, "Submerge")?.alt_cost = Some(AltCost { mana: None, ok: submerge_ok, pay: free_pay, lost: nothing });
    r.card(db, "Thunderclap")?.alt_cost = Some(AltCost { mana: None, ok: clap_ok, pay: clap_pay, lost: land_lost });
    let c = r.card(db, SHOAL)?;
    c.resolve = Some(shoal_resolve);
    c.hand_blocks = Some(shoal_blocks);
    let c = r.card(db, FAVOR)?;
    c.resolve = Some(favor_resolve);
    c.hand_blocks = Some(favor_blocks);
    let c = r.card(db, IDENTITY)?;
    c.resolve = Some(identity_resolve);
    c.hand_blocks = Some(identity_blocks);
    let c = r.card(db, RIDE)?;
    c.resolve = Some(ride_resolve);
    c.hand_options = Some(ride_options);
    c.gy_options = Some(ride_gy_options);
    r.card(db, BOOMERANG)?.resolve = Some(boomerang_resolve);
    r.card(db, "Merchant Scroll")?.resolve = Some(scroll_resolve);
    let c = r.card(db, OATH)?;
    c.resolve = Some(oath_resolve);
    c.prio = Some(oath_prio);
    Ok(())
}
