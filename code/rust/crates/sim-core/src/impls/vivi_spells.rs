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
use super::vivi_cards::creature_targets;
use crate::ai::lethal::{self, Blow};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::altcost;
use crate::engine::cast::{cast_card, castable};
use crate::engine::chars::{colors, land_types};
use crate::engine::life::check_state;
use crate::engine::mana::{can_pay_spell, cost_of, pay_spell};
use crate::engine::values::{
    epow, etgh, hand_proper, protected_from, pval, untargetable, untargetable_by_its_controller,
};
use crate::engine::zones::{bounce, draw, max_by, min_by};
use crate::flow::Res;
use crate::hooks::{Action, AltCost, Assign, Opt, Registry};
use crate::human::abilities::Why;
use crate::human::{Target, choices, is_human, legal, mana};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, Step};
use crate::sym::Sym;

const SHOAL: &str = "Blazing Shoal";
const FAVOR: &str = "Crowd's Favor";
const IDENTITY: &str = "Secret Identity";
const BOOMERANG: &str = "Boomerang Basics";
const PYRO: &str = "Pyrokinesis";
const RIDE: &str = "Wild Ride";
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

fn exile_from_hand(g: &mut Game, p: PlayerId, x: CardId, what: &str) {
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

fn cave_pay(g: &mut Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> Res<bool> {
    pitch_red(g, p, card)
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

fn free_pay(_g: &mut Game, _p: PlayerId, _c: CardId, _spell: Option<CardId>) -> Res<bool> {
    Ok(true)
}

fn nothing(_g: &Game, _p: PlayerId, _c: CardId, _spell: Option<CardId>) -> f64 {
    0.0
}

fn clap_ok(g: &Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> bool {
    !lands_of(g, p, 'R').is_empty()
}

/// Thunderclap: sacrifice a Mountain (a person picks which; the AI a tapped one, then a basic one)
fn clap_pay(g: &mut Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> Res<bool> {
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
    let Some(l) = pick else { return Ok(false) };
    crate::impls::lands::sac_land(g, p, l)?;
    Ok(true)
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
fn cave_value(g: &Game, p: PlayerId) -> Option<f64> {
    let two = |q: PlayerId| lethal::finishes(g, q, &[Blow::spell(p, 2)]);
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
    let Some(utility) = cave_value(g, p) else { return Ok(vec![]) };
    let (gn, pips) = cost_of(g, p, c);
    let payable = altcost::available(g, p, c, None) || can_pay_spell(g, p, c, gn, &pips, false);
    if post.is_none() || g.active != Some(p) || !payable || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    Ok(vec![action(utility, CAVE, cave_go, c)])
}

fn cave_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let (gn, pips) = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) {
        return Ok(false);
    }
    let paid = if altcost::use_alt(g, p, c, None, gn, &pips) {
        altcost::pay_alt(g, p, c, None)?
    } else {
        pay_spell(g, p, c, gn, &pips, false)?
    };
    if !paid {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default())
}

// ================================================================== a person's payment and target
/// a person's way to pay: the mana cost or the other way. `Some`: stop here (a reason, or None: backed out)
type Stop = Option<Why>;

/// choose a creature for `what`; None: backed out
fn pick_creature(g: &Game, p: PlayerId, what: &str, cands: &[PermId]) -> Res<Option<PermId>> {
    let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    Ok(choices::choose(g, p, "target", what, &labels, Some("cancel"), None)?.map(|k| cands[k]))
}

fn blocked(g: &Game, p: PlayerId, c: CardId) -> Stop {
    (!castable(g, p, c, "hand"))
        .then(|| Some(format!("Something on the battlefield stops you casting {} right now.", cname(g, c))))
}

fn short(name: &str, why: String) -> Why {
    Some(format!("Can't cast {name}. {why}"))
}

fn done(g: &mut Game) -> Res<Why> {
    check_state(g)?;
    Ok(None)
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

fn person_shoal(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = blocked(g, p, c) {
        return Ok(why);
    }
    let tax = altcost::tax(g, p, c);
    let cands = pitches(g, p, c);
    let can_pay = mana::card_cost_problem(g, p, c, tax, "RR");
    let can_pitch = !cands.is_empty() && mana::card_cost_problem(g, p, c, tax, "").is_none();
    let targets = creature_targets(g, p, red());
    if targets.is_empty() {
        return Ok(Some(format!("{SHOAL} needs a creature to target.")));
    }
    let mut labels = vec![];
    if can_pay.is_none() {
        labels.push("pay {X}{R}{R}".to_string());
    }
    if can_pitch {
        labels.push("exile a red card with mana value X from your hand instead".to_string());
    }
    if labels.is_empty() {
        return Ok(short(SHOAL, can_pay.unwrap_or_default()));
    }
    let prompt = format!("{SHOAL}: how do you pay?");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    let pitch = can_pitch && k + 1 == labels.len();
    let (x, card) = if pitch {
        let names: Vec<String> = cands.iter().map(|&x| format!("{} (X = {})", cname(g, x), g.db.get(x).cmc)).collect();
        let prompt = format!("{SHOAL}: exile which red card?");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &names, Some("cancel"), None)? else {
            return Ok(None);
        };
        (g.db.get(cands[k]).cmc, Some(cands[k]))
    } else {
        let mut top = 0;
        while top < 40 && mana::card_cost_problem(g, p, c, tax + top + 1, "RR").is_none() {
            top += 1;
        }
        let xs: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
        let prompt = format!("{SHOAL}: choose X");
        let Some(x) = choices::choose(g, p, "choose", &prompt, &xs, Some("cancel"), None)? else { return Ok(None) };
        (x as u32, None)
    };
    let Some(t) = pick_creature(g, p, &format!("{SHOAL}: which creature gets +{x}/+0?"), &targets)? else {
        return Ok(None);
    };
    match card {
        Some(y) => {
            mana::pay_card_from_pool(g, p, c, tax, "");
            exile_from_hand(g, p, y, SHOAL);
        }
        None => {
            mana::pay_card_from_pool(g, p, c, tax + x, "RR");
        }
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), x: x as i32, ..Ctx::default() })?;
    done(g)
}

// ------------------------------------------------------------------ the AI's combat tricks
/// p's attackers nothing blocks, and what one of them must gain to finish d (`ai::lethal`)
fn lethal_need(g: &Game, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &Assign) -> Vec<(PermId, i32)> {
    let open: Vec<PermId> =
        atk.iter().copied().filter(|&m| g.perm(m).on_bf && !assign.iter().any(|x| x.0 == m)).collect();
    lethal::boost_needed(g, p, d, &open)
}

fn shoal_blocks(g: &mut Game, c: CardId, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    if is_human(g, p) || !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(());
    }
    let targets = creature_targets(g, p, red());
    let needs = lethal_need(g, p, atk, d, assign);
    let Some((t, need)) = needs.into_iter().filter(|n| targets.contains(&n.0)).min_by_key(|n| n.1) else {
        return Ok(());
    };
    let tax = altcost::tax(g, p, c);
    // the cheapest red card that reaches, else X from mana
    let card =
        min_by(&pitches(g, p, c).into_iter().filter(|&x| g.db.get(x).cmc as i32 >= need).collect::<Vec<_>>(), |x| {
            g.db.get(x).cmc as f64
        });
    let x = match card {
        Some(y) if can_pay_spell(g, p, c, tax, "", false) => {
            if !pay_spell(g, p, c, tax, "", false)? {
                return Ok(());
            }
            let x = g.db.get(y).cmc as i32;
            exile_from_hand(g, p, y, SHOAL);
            x
        }
        _ => {
            if !pay_spell(g, p, c, tax + need as u32, "RR", false)? {
                return Ok(());
            }
            need
        }
    };
    cast_card(g, p, c, "hand", Ctx { target: Some(t), x, ..Ctx::default() })?;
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
    let (gn, pips) = cost_of(g, p, c);
    if can_pay_spell(g, p, c, gn, &pips, false) {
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
        let ok = can_pay_spell(g, p, c, gen_left, &rest, false);
        set_tapped(g, &tapped, false);
        if ok {
            return Some((tapped, gen_left, rest));
        }
    }
    None
}

fn set_tapped(g: &mut Game, ms: &[PermId], on: bool) {
    for &m in ms {
        g.perm_mut(m).tapped = on;
    }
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
    set_tapped(g, &tap, true);
    if !pay_spell(g, p, c, gn, &pips, false)? {
        set_tapped(g, &tap, false);
        return Ok(());
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })?;
    Ok(())
}

fn person_favor(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = blocked(g, p, c) {
        return Ok(why);
    }
    let targets = creature_targets(g, p, red());
    if targets.is_empty() {
        return Ok(Some(format!("{FAVOR} needs a creature to target.")));
    }
    let Some(t) = pick_creature(g, p, &format!("{FAVOR}: +1/+0 and first strike on which creature?"), &targets)? else {
        return Ok(None);
    };
    let (mut gen_left, pips) = cost_of(g, p, c);
    let mut red_left = pips.len() as u32;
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
            return Ok(None);
        };
        let Some(&m) = cands.get(k) else { break };
        if convoke_one(g, m, &mut gen_left, &mut red_left) {
            tap.push(m);
        }
    }
    let rest = "R".repeat(red_left as usize);
    set_tapped(g, &tap, true);
    if let Some(why) = mana::card_cost_problem(g, p, c, gen_left, &rest) {
        set_tapped(g, &tap, false);
        return Ok(short(FAVOR, why));
    }
    mana::pay_card_from_pool(g, p, c, gen_left, &rest);
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })?;
    done(g)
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

fn person_identity(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = blocked(g, p, c) {
        return Ok(why);
    }
    let targets = identity_targets(g, p);
    if targets.is_empty() {
        return Ok(Some(format!("{IDENTITY} needs a creature you control to target.")));
    }
    let (gn, pips) = cost_of(g, p, c);
    if let Some(why) = mana::card_cost_problem(g, p, c, gn, &pips) {
        return Ok(short(IDENTITY, why));
    }
    let modes = [
        "Conceal: a Citizen, base 1/1, with hexproof".to_string(),
        "Reveal: a Hero, base 3/4, with flying and vigilance".to_string(),
    ];
    let prompt = format!("{IDENTITY}: choose one");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &modes, Some("cancel"), None)? else { return Ok(None) };
    let Some(t) = pick_creature(g, p, &format!("{IDENTITY}: which creature of yours?"), &targets)? else {
        return Ok(None);
    };
    mana::pay_card_from_pool(g, p, c, gn, &pips);
    let mode = Some(if k == 1 { "reveal" } else { "conceal" });
    cast_card(g, p, c, "hand", Ctx { target: Some(t), mode, ..Ctx::default() })?;
    done(g)
}

/// the AI reveals an unblocked attacker when 3 power finishes the defender
fn identity_blocks(g: &mut Game, c: CardId, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    if is_human(g, p) || !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(());
    }
    let targets = identity_targets(g, p);
    // what changes: base power becomes 3
    let needs = lethal_need(g, p, atk, d, assign);
    let pick = needs.into_iter().find(|n| targets.contains(&n.0) && 3 - g.perm(n.0).pow >= n.1);
    let Some((t, _)) = pick else { return Ok(()) };
    let (gn, pips) = cost_of(g, p, c);
    if !pay_spell(g, p, c, gn, &pips, false)? {
        return Ok(());
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), mode: Some("reveal"), ..Ctx::default() })?;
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
fn ride_pick(g: &Game, p: PlayerId) -> Option<(PermId, f64)> {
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
            !lethal::finishes(g, q, &lethal::landed(g, p, q, &swing, None, true))
                && lethal::finishes(g, q, &lethal::landed(g, p, q, &with, Some((m, 3)), true))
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
    let (gn, pips) = cost_of(g, p, c);
    let Some((_, utility)) = ride_pick(g, p) else { return Ok(vec![]) };
    if !can_pay_spell(g, p, c, gn, &pips, false) {
        return Ok(vec![]);
    }
    Ok(vec![action(utility, RIDE, ride_go, c)])
}

fn ride_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let (gn, pips) = cost_of(g, p, c);
    let Some((t, _)) = ride_pick(g, p) else { return Ok(false) };
    if !g.player(p).hand.contains(&c) || !pay_spell(g, p, c, gn, &pips, false)? {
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
    let utility = ride_pick(g, p).map_or(1.0, |(_, u)| u - 0.5);
    Ok(vec![action(utility, "harmonize Wild Ride ({4}{R}, tap a creature to reduce)", harmonize_go, c)])
}

/// can p pay the harmonize cost with `tapper` tapped for it? (a mana creature tapped that way makes no mana)
fn payable_tapping(g: &mut Game, p: PlayerId, c: CardId, tapper: Option<PermId>) -> bool {
    let generic = harmonize_generic(g, p, c, tapper.map_or(0, |m| epow(g, m)));
    if let Some(m) = tapper {
        g.perm_mut(m).tapped = true;
    }
    let ok = can_pay_spell(g, p, c, generic, "R", false);
    if let Some(m) = tapper {
        g.perm_mut(m).tapped = false;
    }
    ok
}

/// the AI's harmonize: its target, and the creature it taps (the most power that leaves the cost payable). When the ride
/// is to finish an opponent, the payment is tried on a copy first: the attack must still finish after it.
fn harmonize_plan(g: &mut Game, p: PlayerId, c: CardId) -> Option<(PermId, Option<PermId>)> {
    let (t, utility) = ride_pick(g, p)?;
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
            if !matches!(pay_spell(&mut after, p, c, generic, "R", false), Ok(true))
                || ride_pick(&after, p).is_none_or(|(_, u)| u < FINISHING)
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
    if !pay_spell(g, p, c, generic, "R", false)? {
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
            let land = x.cd.is_some_and(|c| g.db.get(c).types.has(Types::LAND));
            let hidden = if x.owner == p { untargetable_by_its_controller(g, m, blue()) } else { untargetable(g, m) };
            !x.phased && !land && !hidden && !protected_from(g, m, blue())
        })
        .collect()
}

fn person_boomerang(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why));
    }
    if let Some(why) = blocked(g, p, c) {
        return Ok(why);
    }
    let targets = nonland_targets(g, p);
    if targets.is_empty() {
        return Ok(Some(format!("{BOOMERANG} needs a nonland permanent to target.")));
    }
    let (gn, pips) = cost_of(g, p, c);
    if let Some(why) = mana::card_cost_problem(g, p, c, gn, &pips) {
        return Ok(short(BOOMERANG, why));
    }
    let prompt = format!("{BOOMERANG}: return which nonland permanent?");
    let Some(t) = pick_creature(g, p, &prompt, &targets)? else { return Ok(None) };
    mana::pay_card_from_pool(g, p, c, gn, &pips);
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })?;
    done(g)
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

fn person_pyro(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = blocked(g, p, c) {
        return Ok(why);
    }
    let targets = creature_targets(g, p, red());
    if targets.is_empty() {
        return Ok(Some(format!("{PYRO} needs a creature to damage.")));
    }
    let (gn, pips) = cost_of(g, p, c);
    let can_pay = mana::card_cost_problem(g, p, c, gn, &pips);
    let can_pitch = altcost::available(g, p, c, None);
    let mut labels = vec![];
    if can_pay.is_none() {
        labels.push(format!("pay {}", mana::cost_text(gn, &pips)));
    }
    if can_pitch {
        labels.push("exile a red card from your hand instead".to_string());
    }
    if labels.is_empty() {
        return Ok(short(PYRO, can_pay.unwrap_or_default()));
    }
    let prompt = format!("{PYRO}: how do you pay?");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    let pitch = can_pitch && k + 1 == labels.len();
    let names: Vec<String> = targets.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    let mut points: Vec<PermId> = vec![];
    for i in 1..=4 {
        let prompt = format!("{PYRO}: point {i} of 4 of the damage goes to which creature?");
        let Some(k) = choices::choose(g, p, "target", &prompt, &names, Some("cancel"), None)? else {
            return Ok(None);
        };
        points.push(targets[k]);
    }
    if pitch {
        if !altcost::pay_alt(g, p, c, None)? {
            return Ok(None);
        }
    } else {
        mana::pay_card_from_pool(g, p, c, gn, &pips);
    }
    cast_card(g, p, c, "hand", Ctx { perms: points, mode: Some("split"), ..Ctx::default() })?;
    done(g)
}

// ================================================================== Merchant Scroll, Warrior's Oath
/// "Search your library for a blue instant card, reveal that card, put it into your hand, then shuffle."
fn scroll_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let blue_instant = |g: &Game, c: CardId| g.db.get(c).instant && g.db.get(c).colors.has('U');
    crate::impls::t1::tutor_named(g, p, &blue_instant, 1, "hand", "Merchant Scroll")?;
    Ok("gy")
}

/// the AI takes the extra turn (and loses at its end) only when its attacks until then finish every opponent
fn oath_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if g.doomed_turn.is_some() || g.extra_turns.iter().any(|&(q, _)| q == p) {
        return 0;
    }
    if lethal::extra_turn_wins(g, p) { 85 } else { 0 }
}

// ================================================================== a person's casting
pub fn has_person_hand(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), SHOAL | FAVOR | IDENTITY | BOOMERANG | PYRO)
}

/// a person casts c from hand, when this module asks its questions (None: not one of its cards)
pub fn person_hand(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Why>> {
    Ok(match cname(g, c) {
        SHOAL => Some(person_shoal(g, p, c)?),
        FAVOR => Some(person_favor(g, p, c)?),
        IDENTITY => Some(person_identity(g, p, c)?),
        BOOMERANG => Some(person_boomerang(g, p, c)?),
        PYRO => Some(person_pyro(g, p, c)?),
        _ => None,
    })
}

/// cards whose AI casts are this module's own options and combat tricks, never the generic cast
pub fn ai_own_options(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), SHOAL | FAVOR | IDENTITY | RIDE | CAVE | BOOMERANG)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, CAVE)?;
    c.alt_cost = Some(AltCost { ok: cave_ok, pay: cave_pay, lost: one_card });
    c.hand_options = Some(cave_options);
    r.card(db, "Mogg Salvage")?.alt_cost = Some(AltCost { ok: salvage_ok, pay: free_pay, lost: nothing });
    r.card(db, "Submerge")?.alt_cost = Some(AltCost { ok: submerge_ok, pay: free_pay, lost: nothing });
    r.card(db, "Thunderclap")?.alt_cost = Some(AltCost { ok: clap_ok, pay: clap_pay, lost: land_lost });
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
    let c = r.card(db, "Warrior's Oath")?;
    c.resolve = Some(super::t6_godo::extra_turn_spell);
    c.prio = Some(oath_prio);
    Ok(())
}
