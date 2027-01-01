//! Python's `cards/impl/alela.py`: Alela, Artful Provocateur (Avery's Esper Faerie Flyers deck, key `alela`).
//!
//! - Alela: flying, deathtouch, lifelink; other creatures you control with flying get +1/+0 (a compiled anthem);
//!   whenever you cast an artifact or enchantment spell, create a 1/1 blue Faerie creature token with flying.
//! - The AI: the generic policy and `data/plans/alela.toml` (the deck's hand AI, `alela_prio`, its protection answers
//!   and the Greaves move, was deleted on 2026-11-01: `documents/audit/phase4/hand-off-design.md`, "Deleted").
//! - The 99's cards that need code: the Jace token (empower Jace: Keeper of the Quiet Hour, Plan for All Outcomes,
//!   Fatehold Charm), Opposition, Karmic Justice, Static Prison and Aether Hub (energy), Spite // Malice, Muddle the
//!   Mixture's transmute, Ray of Command, the flier payoffs (Plumecreed Mentor, Pileated Provisioner, Jackdaw Savior,
//!   Stirring Hopesinger, Desperate Futurescribe), Malcator, Emry, Airlift Chaplain, Reconstructed Thopter, Strixhaven
//!   Skycoach, Helping Hand, Daydream, Feather of Flight, Ajani Fells the Godsire and Venser, the Sojourner (Multiply
//!   by Zero, Prophesied End, Sphinx's Approach, Page and Initiates of the Ebon Hand are tags: nothing to port).
//!
//! The person's choices (practice mode) are in `human/abilities.rs`. Daydream, Venser and Ray of Command use the stand-ins
//! for t2.blink / blink_value and marchesa.best_steal / steal in `galadriel.rs`.

use super::common::oring_target_window;
use super::common::{
    AURA, AuraSpec, WalkerAb, allowed, aura, best_opp_creature, best_opp_nonland, oring_return, round_stamp, uses,
    walker,
};
use super::galadriel::{best_steal, blink, blink_value, steal};
use super::partials::at_once;
use crate::ai::decks::protect_response;
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::castable;
use crate::engine::combat::{can_block, first_strike, has_haste, kw};
use crate::engine::life::gain;
use crate::engine::mana::{can_pay, can_pay_price, cost_of, cost_of_alt, land_colors_added, pay, pay_price};
use crate::engine::removal::{apply_removal, legal_targets};
use crate::engine::repl;
use crate::engine::stack::cast_window;
use crate::engine::stack::{ability_run, ability_run_w, ability_window, may_window, trigger_window};
use crate::engine::tutors::shuffle_only;
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::values::{card_name, colors_of, epow, etgh, no_sac, pval, untargetable};
use crate::engine::zones::{
    Enter, Tokens, Zone, bounce, die, draw, enter, land_to_hand, leave, make_tokens, max_by, mill,
};
use crate::engine::zones::{searchable, to_zone_card};
use crate::flow::Res;
use crate::hooks::{Action, Assign, Event, Opt, Registry, Src};
use crate::human::human_of;
use crate::ids::{CardId, PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::{Ctx, DataKey, Game, PermData, Val};
use crate::sym::Sym;
use crate::tag::Tag;

pub const ALELA: &str = "Alela, Artful Provocateur";
pub const JACE: &str = "Jace Token";

// ------------------------------------------------------------------ helpers
/// the first of xs with the highest key (Python's `max(xs, key=..)` for tuple keys)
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

/// a stable ascending sort by a tuple key (Python's `sorted(xs, key=..)`)
fn sort_by_key<T: Copy, K: PartialOrd>(xs: &mut [T], key: impl Fn(T) -> K) {
    let mut keyed: Vec<(K, T)> = xs.iter().map(|&x| (key(x), x)).collect();
    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (i, (_, x)) in keyed.into_iter().enumerate() {
        xs[i] = x;
    }
}

fn controls(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).on_bf && g.perm(m).owner == p
}

fn on_bf(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn name_of(g: &Game, m: PermId) -> Sym {
    g.perm(m).name
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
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

fn add_kw(g: &mut Game, m: PermId, kw: Sym) {
    let k = &mut g.perm_mut(m).eot_kw;
    if !k.contains(&kw) {
        k.push(kw);
    }
}

fn ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

fn plan(utility: f64, label: String, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Plan { f, arg }) }
}

/// two ids in one option argument
fn pack(a: u32, b: u32) -> i64 {
    ((b as i64) << 32) | a as i64
}

fn unpack(arg: i64) -> (u32, u32) {
    ((arg & 0xffff_ffff) as u32, (arg >> 32) as u32)
}

/// alela.alela_perm: p's Alela on the battlefield
pub fn alela_perm(g: &Game, p: PlayerId) -> Option<PermId> {
    named(g, p).into_iter().find(|&m| card_name(g, m) == Some(ALELA))
}

/// p's permanents not phased out (for alela._named)
fn named(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| !g.perm(m).phased).collect()
}

/// alela._named: p's permanents of this name, not phased out
fn named_as(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| !g.perm(m).phased && card_name(g, m) == Some(name)).collect()
}

/// alela._flier
fn flier(g: &Game, m: PermId) -> bool {
    g.perm(m).fly || g.perm(m).eot_kw.contains(&"flying")
}

fn creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect()
}

/// engine.casts_this_turn with a predicate: spells p cast this turn that match
fn casts_this_turn(g: &Game, p: PlayerId, pred: impl Fn(CardId) -> bool) -> i32 {
    match &g.player(p).turn_casts {
        Some((st, cs)) if *st == g.turn_stamp() => cs.iter().filter(|&&c| pred(c)).count() as i32,
        _ => 0,
    }
}

// ================================================================== Alela
/// whenever you cast an artifact or enchantment spell: a 1/1 blue Faerie with flying
fn alela_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != o || d.land || !(d.types.has(Types::ARTIFACT) || d.types.has(Types::ENCHANTMENT)) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "a 1/1 blue Faerie with flying", Some(3.0))? {
        return Ok(());
    }
    let turns = g.player(o).turns;
    g.player_mut(o).milestone.entry("faerie").or_insert(turns);
    g.player_mut(o).stat("alela_faeries", 1);
    let spec = Tokens {
        tgh: Some(1),
        fly: true,
        color: Some(Colors::from_letters("U")),
        types: vec!["faerie"],
        ..Tokens::new(1, 1)
    };
    make_tokens(g, o, spec)?;
    crate::glog!(g, "    Alela: {} creates a 1/1 Faerie with flying", pname(g, o));
    Ok(())
}

// ================================================================== the AI
// ================================================================== the 99
/// alela._counter_nonflier: +1/+1 counter on target creature you control without flying (Plumecreed Mentor,
/// Pileated Provisioner)
fn counter_nonflier(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let cs: Vec<PermId> = creatures(g, p).into_iter().filter(|&m| !flier(g, m)).collect();
    // practice mode: the person picks the creature (the target is required: no way out)
    let t = if crate::human::is_human(g, p) && !cs.is_empty() {
        let prompt = format!("{}: +1/+1 counter on which creature without flying?", name_of(g, src));
        crate::human::cards::pick_perm(g, p, "target", &prompt, &cs, None)?
    } else {
        first_max(&cs, |m| (g.perm(m).is_cmd, !g.perm(m).noatk, pval(g, m)))
    };
    let Some(t) = t else { return Ok(()) };
    repl::put_plus(g, t, 1);
    crate::glog!(g, "    {}: +1/+1 counter on {}", name_of(g, src), name_of(g, t));
    Ok(())
}

// ------------------------------------------------------------------ the Jace token (empower Jace)
/// alela.jace_token: p's Jace planeswalker token
pub fn jace_token(g: &Game, p: PlayerId) -> Option<PermId> {
    named_as(g, p, JACE).into_iter().next()
}

/// alela.empower: put n loyalty counters on your Jace token, creating it first if you don't control one (a blue Jace
/// planeswalker token with "-1: Surveil 1" and "-3: Draw a card"). The token has no card: it ceases to exist when it
/// leaves.
pub fn empower(g: &mut Game, p: PlayerId, n: i32) {
    let j = match jace_token(g, p) {
        Some(j) => j,
        None => {
            let cd = g.db.id(JACE).expect("the Jace token is in the card database");
            let j = g.new_perm(p, Some(cd), "Token", 0, 0);
            g.enter_no += 1;
            let born = g.enter_no;
            let x = g.perm_mut(j);
            x.loyalty = Some(0);
            x.colors = Colors::from_letters("U");
            x.born = born;
            x.on_bf = true;
            g.player_mut(p).perms.push(j);
            g.hooks.push(j);
            g.bf_ver += 1;
            crate::glog!(g, "    {} creates a Jace planeswalker token", pname(g, p));
            j
        }
    };
    let l = g.perm(j).loyalty.unwrap_or(0) + n;
    g.perm_mut(j).loyalty = Some(l);
    crate::glog!(g, "    empower Jace {n}: loyalty {l}");
}

/// -1 surveil 1: only while the token can't reach the -3 soon (no Plan for All Outcomes growing it)
fn jace_surveil(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let l = g.perm(src).loyalty.unwrap_or(0);
    if l >= 3 || (l == 2 && !named_as(g, p, "Plan for All Outcomes").is_empty()) {
        return None;
    }
    Some(0.7)
}

fn jace_surveil_go(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    crate::cardcode::scry(g, p, 1, true)
}

fn jace_draw_v(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(3.0)
}

fn jace_draw(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 1, false)
}

/// empower Jace: a Jace planeswalker token (-1 surveil 1, -3 draw a card) that Fatehold Charm, Keeper of the Quiet
/// Hour and Plan for All Outcomes grow
static JACE_ABILITIES: [WalkerAb; 2] = [
    WalkerAb { delta: -1, label: "surveil 1", val: jace_surveil, eff: jace_surveil_go },
    WalkerAb { delta: -3, label: "draw a card", val: jace_draw_v, eff: jace_draw },
];

/// Keeper of the Quiet Hour: 3/2; empower Jace 2 on entry
fn keeper(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "empower Jace 2", None)? {
        empower(g, o, 2);
    }
    Ok(())
}

/// Plan for All Outcomes: the best opposing nonland permanent goes on top of its owner's library (tokens are gone) ...
fn plan_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if crate::human::is_human(g, o) {
        return plan_etb_person(g, src, o);
    }
    let Some(t) = best_opp_nonland(g, o, |_| true) else { return Ok(()) };
    if pval(g, t) < 2.0 {
        return Ok(());
    }
    let text = format!("{} to the top or bottom of its library", name_of(g, t));
    if !trigger_window(g, o, Some(src), &text, Some(5.0))? {
        return Ok(());
    }
    if on_bf(g, t) && !untargetable(g, t) {
        apply_removal(g, Some(o), t, "top", None)?; // its owner keeps it on top
    }
    Ok(())
}

/// Plan for All Outcomes for a person: "up to one other target nonland permanent" (any player's, yours too), then
/// its owner puts it on the top or the bottom of their library: a person who owns it chooses, an opponent owner is
/// the AI's (top, as `apply_removal(.., "top")` does)
fn plan_etb_person(g: &mut Game, src: PermId, o: PlayerId) -> Res {
    let cands: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&t| {
            let x = g.perm(t);
            t != src && !x.phased && x.cd.is_none_or(|c| !g.db.get(c).land) && !(x.owner != o && untargetable(g, t))
        })
        .collect();
    if cands.is_empty() {
        return Ok(());
    }
    // asked after the trigger's window (the engine's probe run stops at the first window: asking before asked twice)
    if !trigger_window(g, o, Some(src), "a nonland permanent to the top or bottom of its library", Some(5.0))? {
        return Ok(());
    }
    let cands: Vec<PermId> = cands.into_iter().filter(|&t| on_bf(g, t) && !g.perm(t).phased).collect();
    if cands.is_empty() {
        return Ok(());
    }
    let Some(t) = crate::human::cards::pick_perm(
        g,
        o,
        "target",
        "Plan for All Outcomes: which other nonland permanent goes to the top or bottom of its owner's library?",
        &cands,
        Some("no target"),
    )?
    else {
        return Ok(());
    };
    let owner = g.perm(t).orig;
    let top = if crate::human::is_human(g, owner) {
        let labels = vec!["top of your library".to_string(), "bottom of your library".to_string()];
        let prompt = format!("Plan for All Outcomes: {} goes on which end of your library?", name_of(g, t));
        crate::human::choices::choose_one(g, owner, "choose", &prompt, &labels)? == 0
    } else {
        true
    };
    if top {
        apply_removal(g, Some(o), t, "top", None)?;
    } else {
        // the bottom: as `bulk_blue::top_or_bottom` does it
        leave(g, t)?;
        let before = g.player(owner).library.len();
        to_zone_card(g, t, Zone::Top);
        if g.player(owner).library.len() > before {
            let c = g.player_mut(owner).library.pop().unwrap();
            g.player_mut(owner).library.insert(0, c);
        }
        crate::glog!(g, "    {} goes on the bottom of its owner's library", g.perm(t).name);
    }
    Ok(())
}

/// ... empower Jace 1 on your first noncreature spell each turn
fn plan_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != o || d.creature || d.land {
        return Ok(());
    }
    if casts_this_turn(g, o, |x| !g.db.get(x).creature && !g.db.get(x).land) != 1 {
        return Ok(()); // first noncreature spell each turn
    }
    if trigger_window(g, o, Some(src), "empower Jace 1", None)? {
        empower(g, o, 1);
    }
    Ok(())
}

fn plan_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let v = best_opp_nonland(g, p, |_| true).map_or(0.0, |t| pval(g, t));
    if v >= 2.0 { 40 + 25.min((5.0 * v) as i32) } else { 28 }
}

/// Fatehold Charm (Approximate): draw a card and empower Jace 2 at the end of the turn before yours, or held to return
/// a spell (to its owner's hand) or an attacking creature; the +1/+2 team mode is not used
fn fatehold_draw(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.active == Some(p) || !g.player(p).hand.contains(&c) || !priced_payable(g, p, c, 0, "WU") {
        return Ok(vec![]);
    }
    Ok(vec![plan(1.4, "Fatehold Charm (draw, empower Jace 2)".into(), fatehold_go, c.0 as i64)])
}

fn fatehold_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !priced_payable(g, p, c, 0, "WU") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_alternative(g, p, c, 0, "WU", 0)?.ok() {
        return Ok(false);
    }
    remove_first(&mut g.player_mut(p).hand, c);
    g.player_mut(p).spells_this_turn += 1;
    if let Some((who, _)) = cast_window(g, p, c, "hand", Ctx::default(), 2.0, vec![])? {
        g.player_mut(p).gy.push(c);
        fatehold_effect(g, who)?;
    }
    crate::glog!(g, "  {} casts Fatehold Charm: draw a card, empower Jace 2", pname(g, p));
    Ok(true)
}

/// what Fatehold Charm's draw mode does, for whoever controls it as it resolves
pub fn fatehold_effect(g: &mut Game, who: PlayerId) -> Res {
    draw(g, who, 1, false)?;
    empower(g, who, 2);
    Ok(())
}

// ------------------------------------------------------------------ removal and control
/// can p pay `gn` + `pips` for the card c, the taxes and reductions on it included
fn priced_payable(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> bool {
    let cost = cost_of_alt(g, p, c, gn, pips);
    can_pay_price(g, p, c, &cost, false)
}

/// Spite // Malice: Spite is held to counter a noncreature spell; Malice ({3}{B}) destroys a nonblack creature (no
/// regeneration) when the creature is worth more than holding the counter
fn malice(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if !g.player(p).hand.contains(&c)
        || !crate::engine::cast::castable(g, p, super::faces::face(g, "Malice"), "hand")
        || !priced_payable(g, p, c, 3, "B")
    {
        return Ok(vec![]);
    }
    let tg: Vec<PermId> = legal_targets(g, p, "destroy", "c", false, Some(c))
        .into_iter()
        .filter(|&m| !colors_of(g, m).has('B'))
        .collect();
    let Some(t) = max_by(&tg, |m| pval(g, m)) else { return Ok(vec![]) };
    if pval(g, t) < 4.0 {
        return Ok(vec![]);
    }
    Ok(vec![plan(pval(g, t) * 0.5 - 1.0, format!("Malice on {}", name_of(g, t)), malice_go, pack(c.0 as u32, t.0))])
}

fn malice_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = unpack(arg);
    let (c, t) = (CardId(c as u16), PermId(t));
    let spell = super::faces::face(g, "Malice");
    let cost = cost_of(g, p, spell);
    if !g.player(p).hand.contains(&c) || !on_bf(g, t) {
        return Ok(false);
    }
    let ctx = Ctx { mode: Some("malice"), target: Some(t), ..Ctx::default() };
    let pay = |h: &mut Game| pay_price(h, p, spell, &cost, false).map(|paid| paid.ok());
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", ctx, pay)?.was_cast())
}

/// "Destroy target nonblack creature. It can't be regenerated." (the face's noregen tag)
fn malice_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let legal = legal_targets(g, p, "destroy", "c", false, Some(c));
    if let Some(t) = ctx.target.filter(|t| legal.contains(t) && !colors_of(g, *t).has('B')) {
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
    }
    Ok("gy")
}

/// Muddle the Mixture: transmute {1}{U}{U} (sorcery speed): the best two-mana card in the library, when it is worth
/// clearly more than holding the counter
fn transmute(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || !g.player(p).hand.contains(&c) || !can_pay(g, p, 1, "UU", false) {
        return Ok(vec![]);
    }
    if crate::human::is_human(g, p) {
        // the card is theirs to choose as the search resolves
        let how = crate::hooks::CardUse::SorceryAbility;
        let label = "transmute Muddle the Mixture".into();
        return Ok(vec![Opt::uses(1.0, label, how, transmute_go, pack(c.0 as u32, c.0 as u32))]);
    }
    let cs: Vec<CardId> = searchable(g, p).into_iter().filter(|&x| g.db.get(x).cmc == 2).collect();
    let Some(best) = max_by(&cs, |x| card_worth(g, p, x, false)) else { return Ok(vec![]) };
    let gain = card_worth(g, p, best, false) - card_worth(g, p, c, false);
    if gain < 8.0 {
        return Ok(vec![]);
    }
    let label = format!("transmute Muddle the Mixture ({})", g.db.get(best).name);
    Ok(vec![Opt::uses(
        gain / 12.0,
        label,
        crate::hooks::CardUse::SorceryAbility,
        transmute_go,
        pack(c.0 as u32, best.0 as u32),
    )])
}

fn transmute_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, best) = unpack(arg);
    let (c, best) = (CardId(c as u16), CardId(best as u16));
    let person = crate::human::is_human(g, p);
    let listed = person || g.player(p).library.contains(&best);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 1, "UU", false) || !listed {
        return Ok(false);
    }
    if !pay(g, p, 1, "UU", false)?.ok() {
        return Ok(false);
    }
    crate::engine::zones::discard_cards(g, p, &[c])?; // the discard is a cost
    let imp = super::t6_blue::transmute_imp(g, p);
    ability_run_w(g, p, None, Some(c), "transmute", imp, None, 0.0, |g, _| {
        if crate::human::is_human(g, p) {
            // a person (and each copy, Rings of Brighthearth) searches as it resolves
            let mv = g.db.get(c).cmc;
            let pred = move |g: &Game, x: CardId| g.db.get(x).cmc == mv;
            return crate::impls::t1::tutor_named(g, p, &pred, 1, "hand", "Muddle the Mixture").map(|_| ());
        }
        // the card is chosen as the search resolves: under Aven Mindcensor one of the top four with that mana value
        let mut best = best;
        let seen = crate::engine::zones::searchable(g, p);
        let mv = g.db.get(c).cmc;
        let same: Vec<CardId> = seen.iter().copied().filter(|&x| g.db.get(x).cmc == mv).collect();
        if crate::engine::zones::agent_search(g, p, &same, 1, "search for a card with that mana value", false)? {
            return Ok(()); // Opposition Agent
        }
        if !seen.contains(&best) {
            let cs: Vec<CardId> = seen.into_iter().filter(|&x| !g.db.get(x).land && g.db.get(x).cmc == mv).collect();
            best = crate::engine::zones::max_by(&cs, |x| card_worth(g, p, x, false)).unwrap_or(best);
        }
        let found = crate::engine::zones::take_found(g, p, best);
        shuffle_library(g, p);
        if !found {
            return Ok(());
        }
        g.player_mut(p).hand.push(best);
        crate::glog!(g, "  {} transmutes Muddle the Mixture for {}", pname(g, p), g.db.get(best).name);
        Ok(())
    })?;
    Ok(true)
}

/// Ray of Command: before combat on your turn, take the best opposing creature until end of turn (untapped, haste)
/// and attack with it; it is tapped when it goes back
fn ray(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false)
        || g.active != Some(p)
        || !g.player(p).hand.contains(&c)
        || !crate::engine::mana::can_pay_cast(g, p, c, 3, "U")
    {
        return Ok(vec![]);
    }
    let Some(t) = best_steal(g, p, Some(c)) else { return Ok(vec![]) };
    if epow(g, t) < 3 {
        return Ok(vec![]);
    }
    let u = 0.3 * epow(g, t) as f64 + 0.2 * pval(g, t) - 1.2;
    Ok(vec![plan(u, format!("Ray of Command on {}", name_of(g, t)), ray_go, pack(c.0 as u32, t.0))])
}

/// Ray of Command cast by any other way (a person's cast, a taken or copied spell): the same on the target it has
fn ray_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target {
        ray_take(g, p, _c, t)?;
    }
    Ok("gy")
}

/// "Untap target creature an opponent controls and gain control of it until end of turn ... When you lose control of
/// the creature, tap it"
fn ray_take(g: &mut Game, who: PlayerId, c: CardId, t: PermId) -> Res {
    if !on_bf(g, t) || g.perm(t).owner == who || untargetable(g, t) {
        return Ok(());
    }
    let to = g.perm(t).owner;
    if protect_response(g, to, t, "steal", Some(who), Some(c))? || !on_bf(g, t) {
        return Ok(());
    }
    steal(g, who, t, true)?;
    g.perm_mut(t).data.set(DataKey::TapOnReturn, Val::Bool(true));
    Ok(())
}

fn ray_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = unpack(arg);
    let (c, t) = (CardId(c as u16), PermId(t));
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 3, "U") || !on_bf(g, t) {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 3, "U")?.checked() {
        return Ok(false);
    }
    remove_first(&mut g.player_mut(p).hand, c);
    g.player_mut(p).spells_this_turn += 1;
    let aimed = Ctx { target: Some(t), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "hand", aimed, 4.0, vec![])? else { return Ok(true) };
    g.player_mut(p).gy.push(c);
    if let Some(t) = now.target {
        ray_take(g, who, c, t)?;
    }
    Ok(true)
}

/// Karmic Justice: when an opponent's spell or ability destroys a noncreature permanent you control (Karmic Justice
/// itself too), destroy their best permanent
fn karmic(g: &mut Game, src: Src, m: PermId, cause: Sym) -> Res {
    karmic_fire(g, src, m, cause)
}

fn karmic_self(g: &mut Game, _src: Src, m: PermId, cause: Sym) -> Res {
    karmic_fire(g, m, m, cause)
}

fn karmic_fire(g: &mut Game, src: PermId, m: PermId, cause: Sym) -> Res {
    let o = g.perm(src).owner;
    let Some(d) = g.destroyer else { return Ok(()) };
    if cause != "destroy" || g.is_creature(m) || g.perm(m).owner != o || d == o || !g.opps(o).any(|q| q == d) {
        return Ok(());
    }
    let cands: Vec<PermId> =
        g.player(d).perms.iter().copied().filter(|&x| !g.perm(x).phased && !untargetable(g, x)).collect();
    if crate::human::is_human(g, o) {
        let mut cands = cands; // "target permanent": their lands too
        let pl = g.player(d);
        let lands = pl.lands.iter().copied().filter(|&x| !pl.perms.contains(&x));
        cands.extend(lands.filter(|&x| !g.perm(x).phased && !untargetable(g, x)));
        // practice mode: "you may destroy target permanent that opponent controls": the person picks it, or declines
        // (asked after the table's window: the engine probes a trigger up to its first window, and a question before
        // it would be asked twice)
        if cands.is_empty() || !trigger_window(g, o, Some(src), "destroy a permanent", Some(4.0))? {
            return Ok(());
        }
        let Some(t) = crate::human::gaps_t2::pick_target(
            g,
            o,
            &cands,
            "Karmic Justice: destroy which of their permanents?",
            Some("don't destroy"),
        )?
        else {
            return Ok(());
        };
        if controls(g, d, t) {
            apply_removal(g, Some(o), t, "destroy", None)?;
        }
        return Ok(());
    }
    let Some(t) = max_by(&cands, |x| pval(g, x)) else { return Ok(()) };
    if !may_window(g, o, Some(src), &format!("destroy {}", name_of(g, t)), Some(4.0))? {
        return Ok(());
    }
    if controls(g, d, t) {
        apply_removal(g, Some(o), t, "destroy", None)?;
    }
    Ok(())
}

fn karmic_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    30
}

// ------------------------------------------------------------------ Opposition
/// alela._tappers: q's untapped creatures to tap for Opposition, cheapest first (no {T} in the cost: summoning
/// sickness is fine)
fn tappers(g: &Game, q: PlayerId) -> Vec<PermId> {
    let mut t: Vec<PermId> = g
        .player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.tapped && !x.phased && !x.is_cmd
        })
        .collect();
    sort_by_key(&mut t, |m| (!g.perm(m).token, pval(g, m)));
    t
}

/// alela._turns_left: opponents' turns from a's (this one) until q's next turn
fn turns_left(g: &Game, q: PlayerId, a: PlayerId) -> usize {
    let mut n = 1;
    for x in g.after(a) {
        if x == q {
            break;
        }
        if g.player(x).alive {
            n += 1;
        }
    }
    n
}

/// alela._share: the tappers q spends this turn
fn share(g: &Game, q: PlayerId, a: PlayerId) -> Vec<PermId> {
    let t = tappers(g, q);
    let k = t.len().div_ceil(turns_left(g, q, a));
    t[..k].to_vec()
}

/// what Opposition taps: a permanent or a land
#[derive(Clone, Copy)]
enum Tapped {
    Perm(PermId),
    Land(PermId),
}

/// alela._opp_tap
fn opp_tap(g: &mut Game, q: PlayerId, tapper: PermId, what: Tapped, name: &str) {
    g.perm_mut(tapper).tapped = true;
    match what {
        Tapped::Perm(m) => g.perm_mut(m).tapped = true,
        Tapped::Land(l) => g.perm_mut(l).tapped = true,
    }
    crate::glog!(g, "    Opposition: {} taps {} to tap {}", pname(g, q), name_of(g, tapper), name);
}

/// Opposition, an opponent's upkeep: tap their mana (best rocks and lands), keeping a share of tappers for their
/// attackers. A person taps their own (abilities.rs), so nothing here for their Opposition.
fn opposition_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let q = g.perm(src).owner;
    if p == q
        || !g.opps(q).any(|x| x == p)
        || human_of(g, q).is_some()
        || named_as(g, q, "Opposition").first() != Some(&src)
    {
        return Ok(());
    }
    let mut use_ = share(g, q, p);
    let atk = g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased && epow(g, m) >= 3).count();
    use_.truncate(use_.len().saturating_sub(atk));
    let mut srcs: Vec<(f64, Tapped, String)> = vec![];
    for &m in &g.player(p).perms {
        let x = g.perm(m);
        let Some(cd) = x.cd else { continue };
        let Some(rock) = g.db.get(cd).tags.str(Tag::Rock) else { continue };
        if x.tapped || x.phased || untargetable(g, m) {
            continue;
        }
        let n: i32 = rock.split(':').next().unwrap_or("0").parse().unwrap_or(0);
        srcs.push((n as f64 + 0.5, Tapped::Perm(m), x.name.to_string()));
    }
    for &l in &g.player(p).lands {
        if g.perm(l).tapped {
            continue;
        }
        let d = g.db.get(g.perm(l).card());
        let amt = d.tags.int(Tag::Amt).filter(|&v| v != 0).unwrap_or(1);
        srcs.push((amt as f64 + 0.1 * land_colors_added(g, p, l).count() as f64, Tapped::Land(l), d.name.to_string()));
    }
    srcs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)); // stable: Python's key=-x[0]
    for (tapper, (_, what, name)) in use_.into_iter().zip(srcs) {
        if !trigger_window(g, q, Some(src), &format!("tap {name}"), Some(1.0))? {
            break;
        }
        opp_tap(g, q, tapper, what, &name);
    }
    Ok(())
}

/// alela.opposition_precombat (CI.opposition_precombat): q at the beginning of another player's combat: tap their
/// attackers with Opposition
pub fn opposition_precombat(g: &mut Game, q: PlayerId) -> Res {
    let Some(&src) = named_as(g, q, "Opposition").first() else { return Ok(()) };
    let Some(a) = g.active else { return Ok(()) };
    let _ = src;
    let mut cands: Vec<PermId> = g
        .player(a)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && !x.tapped
                && !x.phased
                && !untargetable(g, m)
                && epow(g, m) >= 2
                && (!x.sick || has_haste(g, m))
        })
        .collect();
    sort_by_key(&mut cands, |m| -epow(g, m));
    for (tapper, t) in share(g, q, a).into_iter().zip(cands) {
        if epow(g, t) <= epow(g, tapper) && !g.perm(t).is_cmd {
            break; // the tapper blocks it as well
        }
        let n = name_of(g, t);
        opp_tap(g, q, tapper, Tapped::Perm(t), n);
    }
    Ok(())
}

/// Opposition, your beginning of combat: creatures that can't attack tap the opponents' fliers that could block.
/// A person taps their own (abilities.rs).
fn opposition_mine(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || human_of(g, p).is_some() || named_as(g, p, "Opposition").first() != Some(&src) {
        return Ok(());
    }
    let idle: Vec<PermId> = tappers(g, p)
        .into_iter()
        .filter(|&m| {
            let x = g.perm(m);
            (x.sick && !has_haste(g, m)) || x.noatk || epow(g, m) == 0
        })
        .collect();
    let mut blockers: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && !x.tapped
                && !x.phased
                && !untargetable(g, m)
                && (flier(g, m) || x.cd.is_some_and(|c| g.db.get(c).tag(Tag::Reach)))
        })
        .collect();
    sort_by_key(&mut blockers, |m| -pval(g, m));
    for (tapper, t) in idle.into_iter().zip(blockers) {
        let n = name_of(g, t);
        opp_tap(g, p, tapper, Tapped::Perm(t), n);
    }
    Ok(())
}

fn opposition_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let n = creatures(g, p).len() as i32;
    65.min(35 + 4 * n)
}

// ------------------------------------------------------------------ Static Prison, Aether Hub (energy)
/// Static Prison: exiles the best opposing nonland permanent until it leaves; {E}{E}
fn prison(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    // ("nonland": an animated land is a land, though it is held off the lands list)
    let theirs = |g: &Game, x: PermId| g.perm(x).owner != o && !crate::impls::common::is_land_object(g, x);
    if oring_target_window(g, src, o, "exile a permanent; you get {E}{E}", &theirs, None, false)? {
        g.player_mut(o).energy += 2; // (no target, no ability: CR 608.2b)
    }
    Ok(())
}

fn prison_leaves(g: &mut Game, src: Src, _m: PermId) -> Res {
    oring_return(g, src)
}

/// each turn pay {E} or sacrifice it (Aether Hub energy keeps it longer)
fn prison_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner {
        return Ok(());
    }
    let has = g.player(p).energy >= 1 && g.perm(src).data.truthy(DataKey::Oring);
    let pays = has
        && (!crate::human::is_human(g, p)
            || crate::human::choices::yes_no(g, p, "Static Prison: pay {E}? (otherwise it is sacrificed)")?);
    if pays {
        g.player_mut(p).energy -= 1;
        crate::glog!(g, "    Static Prison: {} pays {{E}} ({} left)", pname(g, p), g.player(p).energy);
    } else if trigger_window(g, p, Some(src), "sacrifice it (no energy)", Some(2.0))? && controls(g, p, src) {
        die(g, src, "sac")?;
    }
    Ok(())
}

fn prison_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let v = best_opp_nonland(g, p, |_| true).map_or(0.0, |t| pval(g, t));
    if v >= 2.0 { 45 + 30.min((6.0 * v) as i32) } else { 0 }
}

/// Aether Hub: {E} on entry
fn hub_etb(g: &mut Game, p: PlayerId, _l: PermId) -> Res {
    g.player_mut(p).energy += 1;
    Ok(())
}

/// alela._hub_spare: energy beyond what Static Prison's upkeep needs
fn hub_spare(g: &Game, p: PlayerId) -> i32 {
    g.player(p).energy - 2 * named_as(g, p, "Static Prison").len() as i32
}

/// {T}: {C}, or pay {E} for any colour (energy that Static Prison needs is kept)
fn hub_cols(g: &Game, p: PlayerId, _l: PermId) -> Colors {
    if hub_spare(g, p) > 0 { Colors::ALL } else { Colors::NONE }
}

fn hub_tap(g: &mut Game, p: PlayerId, _l: PermId, _used: u32) -> Res {
    if "WUBRG".chars().any(|x| g.tap_cols.has(x)) {
        let e = g.player(p).energy;
        g.player_mut(p).energy = (e - 1).max(0);
    }
    Ok(())
}

// ------------------------------------------------------------------ creatures
/// Airlift Chaplain: flying; mill three on entry, keep a Plains or a creature card with MV 3 or less (else a +1/+1
/// counter)
fn chaplain(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m != src || !trigger_window(g, o, Some(src), "mill three", None)? {
        return Ok(());
    }
    let lib = &g.player(o).library;
    let top: Vec<CardId> = lib[lib.len().saturating_sub(3)..].to_vec();
    mill(g, o, 3)?;
    let cs: Vec<CardId> = top
        .into_iter()
        .filter(|&c| {
            let d = g.db.get(c);
            g.player(o).gy.contains(&c) && (&*d.name == "Plains" || (d.creature && d.cmc <= 3))
        })
        .collect();
    // "you may put a Plains or a cheap creature card into your hand": a person picks the card, or declines for the counter
    let pick = if crate::human::is_human(g, o) {
        let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        if labels.is_empty() {
            None
        } else {
            crate::human::choices::choose(
                g,
                o,
                "choose",
                "Airlift Chaplain: put a milled card into your hand? (otherwise it gets a +1/+1 counter)",
                &labels,
                Some("no (a +1/+1 counter)"),
                None,
            )?
            .map(|k| cs[k])
        }
    } else {
        max_by(&cs, |c| card_worth(g, o, c, false))
    };
    if let Some(c) = pick {
        remove_first(&mut g.player_mut(o).gy, c);
        g.player_mut(o).hand.push(c);
        crate::glog!(g, "    Airlift Chaplain: {} puts {} into hand", pname(g, o), g.db.get(c).name);
    } else if controls(g, o, src) {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

/// Jackdaw Savior: flying; when it or another flier of yours dies, return a creature card with lesser mana value from
/// your graveyard to the battlefield
fn jackdaw(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(src).owner;
    if g.perm(m).owner == o && m != src && g.is_creature(m) && flier(g, m) {
        jackdaw_return(g, o, src, m)?;
    }
    Ok(())
}

fn jackdaw_self(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(m).owner;
    jackdaw_return(g, o, m, m)
}

/// alela._jackdaw_return
fn jackdaw_return(g: &mut Game, o: PlayerId, src: PermId, dead: PermId) -> Res {
    let Some(dcd) = g.perm(dead).cd else { return Ok(()) };
    if g.perm(dead).token {
        return Ok(());
    }
    let mv = g.db.get(dcd).cmc;
    let cs: Vec<CardId> =
        g.player(o).gy.iter().copied().filter(|&c| g.db.get(c).creature && g.db.get(c).cmc < mv && c != dcd).collect();
    let human = crate::human::is_human(g, o);
    let best = if human {
        None
    } else {
        max_by(&cs, |c| {
            let d = g.db.get(c);
            crate::ai::card_etb_value(g, o, c) + d.cmc as f64 + d.pow as f64
        })
    };
    let best = if human {
        // practice mode: "another target creature card with lesser mana value" is the person's pick, asked after the
        // table's window (the engine probes a trigger up to its first window: a question before it is asked twice)
        if cs.is_empty() || !trigger_window(g, o, Some(src), "return a creature card", Some(3.0))? {
            return Ok(());
        }
        crate::human::gaps_t2::pick_card(
            g,
            o,
            &cs,
            "Jackdaw Savior: return which creature card to the battlefield?",
            None,
        )?
    } else {
        best
    };
    let Some(c) = best else {
        return Ok(());
    };
    if (!human && !trigger_window(g, o, Some(src), &format!("return {}", g.db.get(c).name), Some(3.0))?)
        || !g.player(o).gy.contains(&c)
    {
        return Ok(());
    }
    remove_first(&mut g.player_mut(o).gy, c);
    enter(g, o, c, Enter::default())?;
    crate::glog!(g, "    Jackdaw Savior returns {}", g.db.get(c).name);
    Ok(())
}

/// Plumecreed Mentor: flying; whenever it or another flier of yours enters (Faerie tokens too), a +1/+1 counter on a
/// creature of yours without flying
fn plume(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if g.perm(m).owner == o
        && g.is_creature(m)
        && flier(g, m)
        && trigger_window(g, o, Some(src), "+1/+1 counter", None)?
    {
        counter_nonflier(g, o, src)?;
    }
    Ok(())
}

fn plume_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != g.perm(src).owner {
        return Ok(());
    }
    for &t in toks {
        if g.perm(t).fly && controls(g, p, t) && trigger_window(g, p, Some(src), "+1/+1 counter", None)? {
            counter_nonflier(g, p, src)?;
        }
    }
    Ok(())
}

/// Pileated Provisioner: flying; a +1/+1 counter on a creature of yours without flying on entry
fn provisioner(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "+1/+1 counter", None)? {
        counter_nonflier(g, o, src)?;
    }
    Ok(())
}

/// Stirring Hopesinger: flying, lifelink; your instants and sorceries that target a creature (removal, blink, steal)
/// put a +1/+1 counter on each creature you control
fn hopesinger(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != o || !(d.instant || d.sorcery) {
        return Ok(());
    }
    let t = &d.tags;
    let targets_creature = (t.has(Tag::Rem)
        && matches!(t.str(Tag::Tgt).unwrap_or("c"), "c" | "cp" | "cap" | "ce" | "cep" | "ac" | "cna"))
        || matches!(
            &*d.name,
            "Daydream" | "Ray of Command" | "Spite // Malice" | "Multiply by Zero" | "Fatehold Charm"
        );
    if !targets_creature || !trigger_window(g, o, Some(src), "+1/+1 counter on each creature you control", None)? {
        return Ok(());
    }
    for m in creatures(g, o) {
        repl::put_plus(g, m, 1);
    }
    Ok(())
}

/// Desperate Futurescribe: flying; each combat on your turn another creature gets +1/+1 (a +1/+1 counter if you
/// scried or surveilled this turn)
fn futurescribe(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner {
        return Ok(());
    }
    let cs: Vec<PermId> = creatures(g, p).into_iter().filter(|&m| m != src).collect();
    let human = crate::human::is_human(g, p);
    let mut best = if human {
        None
    } else {
        first_max(&cs, |m| {
            let x = g.perm(m);
            (!x.tapped && !x.sick, flier(g, m), epow(g, m))
        })
    };
    if human {
        // practice mode: "another target creature you control" is the person's pick, asked after the table's window
        // (the engine probes a trigger up to its first window, and a question before it would be asked twice)
        if cs.is_empty() || !trigger_window(g, p, Some(src), "+1/+1 to another creature", None)? {
            return Ok(());
        }
        best = crate::human::gaps_t2::pick_target(
            g,
            p,
            &cs,
            "Desperate Futurescribe: which other creature gets +1/+1 (or a +1/+1 counter)?",
            None,
        )?;
    }
    let Some(t) = best else {
        return Ok(());
    };
    if (!human && !trigger_window(g, p, Some(src), &format!("+1/+1 to {}", name_of(g, t)), None)?) || !controls(g, p, t)
    {
        return Ok(());
    }
    if g.player(p).scry_turn == Some(g.turn_stamp()) {
        repl::put_plus(g, t, 1);
    } else {
        g.perm_mut(t).eot_pt.0 += 1;
        g.perm_mut(t).eot_pt.1 += 1;
        g.dsl_on = true;
    }
    Ok(())
}

/// Malcator, Purity Overseer: a 3/3 Golem on entry ...
fn malcator(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "a 3/3 Golem", None)? {
        golem(g, o)?;
    }
    Ok(())
}

/// alela._golem
fn golem(g: &mut Game, p: PlayerId) -> Res {
    art_entered(g, p, 1);
    let spec =
        Tokens { tgh: Some(3), color: Some(Colors::NONE), types: vec!["golem", "phyrexian"], ..Tokens::new(1, 3) };
    make_tokens(g, p, spec)?;
    Ok(())
}

/// alela._art_entered: artifact tokens made this turn
fn art_entered(g: &mut Game, p: PlayerId, n: i32) {
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    let have = match pl.art_tok {
        Some((s, k)) if s == st => k,
        _ => 0,
    };
    pl.art_tok = Some((st, have + n));
}

fn malcator_tok(g: &mut Game, src: Src, p: PlayerId, _kinds: &[Sym], n: i32) -> Res {
    if p == g.perm(src).owner {
        art_entered(g, p, n);
    }
    Ok(())
}

/// ... another at your end step if three or more artifacts entered under your control this turn (tokens count)
fn malcator_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner {
        return Ok(());
    }
    let st = g.turn_stamp();
    let mut n = g
        .entered
        .iter()
        .filter(|&&(t, m)| t == st && g.perm(m).owner == p && crate::engine::values::ptypes(g, m).has(Types::ARTIFACT))
        .count() as i32;
    if let Some((s, k)) = g.player(p).art_tok
        && s == st
    {
        n += k;
    }
    if n >= 3 && trigger_window(g, p, Some(src), "a 3/3 Golem", None)? {
        golem(g, p)?;
    }
    Ok(())
}

/// Emry, Lurker of the Loch: affinity for artifacts (engine.SELF_COST)
pub fn emry_cost(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    -(crate::engine::values::artifact_count(g, p) as i32)
}

/// mill four on entry
fn emry(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "mill four", None)? {
        mill(g, o, 4)?;
    }
    Ok(())
}

/// {T}: cast an artifact card from your graveyard this turn (the AI casts it at once)
fn emry_cast(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p || post.is_none() || g.active != Some(p) || x.tapped || x.sick {
        return Ok(vec![]);
    }
    let mut out = vec![];
    let gy: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).types.has(Types::ARTIFACT) && !g.db.get(c).land && castable(g, p, c, "gy"))
        .collect();
    for c in gy {
        let cost = cost_of(g, p, c);
        let taps = crate::engine::reserve::Held { perms: vec![src], ..Default::default() };
        if !crate::engine::reserve::holding(g, p, taps, |g| can_pay_price(g, p, c, &cost, false)) {
            continue;
        }
        let v = crate::ai::decks::deck_prio(g, p, c);
        if v <= 0 {
            continue;
        }
        let label = format!("Emry: cast {} from the graveyard", g.db.get(c).name);
        out.push(ability(v as f64 / 10.0 - 0.3, label, src, emry_go, c.0 as i64));
    }
    Ok(out)
}

pub(crate) fn emry_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if g.perm(src).tapped || !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    let cost = cost_of(g, p, c);
    if !castable(g, p, c, "gy") || !can_pay_price(g, p, c, &cost, false) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let text = format!("cast {} from the graveyard", g.db.get(c).name);
    if !ability_window(g, p, Some(src), &text, None, None)? || !g.player(p).gy.contains(&c) {
        return Ok(true);
    }
    let _ = crate::engine::cast::cast_held(g, p, c, "mgy", "gy", Ctx::default(), |h| {
        let paid = pay_price(h, p, c, &cost, false)?.ok();
        if paid {
            crate::glog!(h, "  {} casts {} from the graveyard (Emry)", pname(h, p), h.db.get(c).name);
        }
        Ok(paid)
    })?;
    Ok(true)
}

/// Reconstructed Thopter: unearth {2} (sorcery speed, once: it is exiled after)
fn thopter(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || g.active != Some(p) || !g.player(p).gy.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    if g.player(p).unearthed.contains(&c) {
        return Ok(vec![]);
    }
    let u = 0.8 + if alela_perm(g, p).is_some() { 1.0 } else { 0.0 };
    Ok(vec![Opt::uses(
        u,
        "unearth Reconstructed Thopter".into(),
        crate::hooks::CardUse::SorceryAbility,
        thopter_go,
        c.0 as i64,
    )])
}

fn thopter_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)?.ok() {
        return Ok(false);
    }
    if !g.player(p).unearthed.contains(&c) {
        g.player_mut(p).unearthed.push(c);
    }
    ability_run(g, p, None, Some(c), "unearth", None, None, |g| {
        if !g.player(p).gy.contains(&c) {
            return Ok(()); // a copy found it already returned
        }
        remove_first(&mut g.player_mut(p).gy, c);
        let m = enter(g, p, c, Enter::default())?;
        g.perm_mut(m).sick = false;
        g.perm_mut(m).data.set(DataKey::Unearth, Val::Bool(true));
        crate::glog!(g, "  {} unearths Reconstructed Thopter", pname(g, p));
        Ok(())
    })?;
    Ok(true)
}

/// flying; unearth {2} once (hasty, exiled at end of turn)
fn thopter_exile(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if g.perm(src).data.truthy(DataKey::Unearth) && on_bf(g, src) && p == o {
        if !trigger_window(g, p, Some(src), "exile it (unearth)", Some(2.0))? || !controls(g, p, src) {
            return Ok(());
        }
        leave(g, src)?;
        let cd = g.perm(src).cd.unwrap();
        g.player_mut(p).exile.push(cd);
        crate::engine::zones::exiled_from_bf(g, src, None)?;
    }
    Ok(())
}

/// Strixhaven Skycoach: a basic land to hand on entry ...
fn skycoach(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "search for a basic land", None)? {
        land_to_hand(g, o)?;
    }
    Ok(())
}

/// ... crew 2 with creatures that would not attack anyway (or are worse attackers than the 3/2 flier)
fn skycoach_crew(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let x = g.perm(src);
    if p != x.owner || x.tapped || x.sick {
        return Ok(());
    }
    let mut cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let y = g.perm(m);
            g.is_creature(m) && !y.tapped && !y.phased && m != src && !y.is_cmd
        })
        .collect();
    sort_by_key(&mut cands, |m| (!(g.perm(m).sick || g.perm(m).noatk), pval(g, m)));
    let (mut power, mut pick) = (0, vec![]);
    for m in cands {
        if power >= 2 {
            break;
        }
        let y = g.perm(m);
        if y.sick || y.noatk || epow(g, m) < 3 {
            pick.push(m);
            power += epow(g, m);
        }
    }
    let ready: i32 = pick.iter().filter(|&&m| !(g.perm(m).sick || g.perm(m).noatk)).map(|&m| epow(g, m)).ssum();
    if power < 2 || ready >= 3 {
        return Ok(());
    }
    for m in pick {
        g.perm_mut(m).tapped = true;
        crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
    }
    let st = g.turn_stamp();
    let s = g.perm_mut(src);
    s.data.set(DataKey::Anim, Val::Bool(true));
    s.data.set(DataKey::Crewed, Val::Stamp(st));
    s.pow = 3;
    s.tgh = 2;
    g.bf_ver += 1;
    crate::glog!(g, "  {} crews Strixhaven Skycoach", pname(g, p));
    Ok(())
}

// ------------------------------------------------------------------ sorceries, Auras, sagas, Venser
/// alela._pick_reanimate
fn pick_reanimate(g: &Game, p: PlayerId, pred: impl Fn(CardId) -> bool) -> Option<CardId> {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature && pred(c)).collect();
    max_by(&cs, |c| {
        let d = g.db.get(c);
        crate::ai::card_etb_value(g, p, c) + d.pow as f64 + d.cmc as f64
    })
}

fn helping_hand_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    match pick_reanimate(g, p, |x| g.db.get(x).cmc <= 3) {
        Some(x) => 35 + 3 * 10.min(g.db.get(x).cmc as i32 + 2),
        None => 0,
    }
}

/// Helping Hand: returns the best creature card with MV 3 or less from your graveyard, tapped
pub fn helping_hand(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let pick = if crate::human::is_human(g, p) || ctx.rean_src == Some(p) {
        // the card chosen as it was cast, taken or copied
        ctx.cards.first().copied().filter(|c| g.player(p).gy.contains(c))
    } else {
        pick_reanimate(g, p, |x| g.db.get(x).cmc <= 3)
    };
    let Some(x) = pick else { return Ok("gy") };
    remove_first(&mut g.player_mut(p).gy, x);
    let m = enter(g, p, x, Enter::default())?;
    g.perm_mut(m).tapped = true;
    Ok("gy")
}

/// alela._daydream_target
pub(crate) fn daydream_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).token && !g.perm(m).phased && g.perm(m).cd.is_some())
        .filter(|&m| g.perm(m).orig == p) // another player's creature would return to them
        .collect();
    max_by(&cs, |m| blink_value(g, p, m) + 0.1 * pval(g, m))
}

fn daydream_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let v = daydream_target(g, p).map_or(0.0, |t| blink_value(g, p, t));
    if v >= 2.0 { 30 + 30.min((5.0 * v) as i32) } else { 0 }
}

/// Daydream: blinks your creature with the best entry ability (+1/+1 counter); flashback {2}{W}
pub fn daydream(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let t = match ctx.target {
        Some(t) => Some(t).filter(|&t| g.perm(t).on_bf && g.perm(t).cd.is_some()),
        None if crate::human::is_human(g, p) => None,
        None => daydream_target(g, p),
    };
    let Some(t) = t else { return Ok("gy") };
    if let Some(n) = blink(g, p, t)? {
        repl::put_plus(g, n, 1);
    }
    Ok("gy")
}

/// Feather of Flight: "When this Aura enters, draw a card"
fn feather_draw(g: &mut Game, p: PlayerId, a: PermId, _h: PermId) -> Res {
    if trigger_window(g, p, Some(a), "draw a card", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// alela._feather_host: a creature without flying first
fn feather_host(g: &mut Game, p: PlayerId, a: PermId) -> Res<Option<PermId>> {
    let cs: Vec<PermId> = creatures(g, p).into_iter().filter(|&m| m != a).collect();
    Ok(max_by(&cs, |m| (!flier(g, m) as i32 * 3 + epow(g, m) + g.perm(m).is_cmd as i32) as f64))
}

/// flash; draw a card; +1/+0 and flying (on a creature without flying)
static FEATHER: AuraSpec = AuraSpec {
    pow: 1,
    tgh: 0,
    kws: &["flying"],
    when_enters: Some(feather_draw),
    host_pick: Some(feather_host),
    ..AURA
};

/// Ajani Fells the Godsire: I: exile an opposing creature with power 3+ ...
fn ajani(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let mut d = PermData::default();
    d.set(DataKey::Lore, Val::Int(1));
    g.perm_mut(src).data = d;
    let o = g.perm(src).owner;
    let t = best_opp_creature(g, o, |x| epow(g, x) >= 3);
    if let Some(t) = t
        && trigger_window(g, o, Some(src), &format!("chapter I: exile {}", name_of(g, t)), Some(5.0))?
        && on_bf(g, t)
    {
        apply_removal(g, Some(o), t, "exile", None)?;
    }
    Ok(())
}

/// ... II: a 2/1 Cat Warrior and a vigilance counter; III: double strike to your best attacker. The lore counter is
/// added before the trigger window, but not by the trigger probe (the Python's probe added one too: a probe is a run up to
/// the window, and the hook runs again to resolve, so it would have added two and skipped a chapter).
fn ajani_lore(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || g.perm(src).data.is_empty() || g.perm(src).data.get(DataKey::Lore).is_none() {
        return Ok(());
    }
    let n = g.perm(src).data.int(DataKey::Lore) + 1;
    if !g.trig_probe {
        g.perm_mut(src).data.set(DataKey::Lore, Val::Int(n));
    }
    let text = if n == 2 { "chapter II: a 2/1 Cat Warrior, a vigilance counter" } else { "chapter III: double strike" };
    let ok = trigger_window(g, p, Some(src), text, Some(3.0))?;
    if ok && n == 2 {
        let spec = Tokens {
            tgh: Some(1),
            color: Some(Colors::from_letters("W")),
            types: vec!["cat", "warrior"],
            ..Tokens::new(1, 2)
        };
        make_tokens(g, p, spec)?;
        let cs: Vec<PermId> = creatures(g, p).into_iter().filter(|&m| !g.perm(m).vig).collect();
        if let Some(t) = first_max(&cs, |m| (g.perm(m).is_cmd, epow(g, m))) {
            g.perm_mut(t).vig = true;
        }
    } else if ok && n >= 3 {
        let cs: Vec<PermId> = creatures(g, p).into_iter().filter(|&m| !g.perm(m).tapped).collect();
        if let Some(t) =
            first_max(&cs, |m| (flier(g, m), epow(g, m) + if crate::engine::combat::deathtouch(g, m) { 3 } else { 0 }))
        {
            add_kw(g, t, "double strike");
            g.dsl_on = true;
        }
    }
    if n >= 3 && controls(g, p, src) {
        die(g, src, "sac")?;
    }
    Ok(())
}

fn ajani_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    match best_opp_creature(g, p, |x| epow(g, x) >= 3) {
        Some(t) => 40 + 30.min((5.0 * pval(g, t)) as i32),
        None => 32,
    }
}

/// alela._venser_blink_target
fn venser_blink_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.token
                && x.orig == p // another player's permanent would return to them
                && !x.phased
                && !x.is_cmd
                && x.cd.is_some_and(|c| !g.db.get(c).tag(Tag::Tokpw) && &*g.db.get(c).name != "Venser, the Sojourner")
        })
        .collect();
    max_by(&cs, |m| blink_value(g, p, m))
}

/// alela._venser_unbl_value: Venser's -1 (creatures can't be blocked this turn): what the attack it frees is worth
fn venser_unbl_value(g: &Game, p: PlayerId) -> f64 {
    let dmg: i32 = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.tapped && !x.phased && !x.noatk && (!x.sick || has_haste(g, m))
        })
        .map(|m| epow(g, m))
        .sum();
    if dmg < 5 {
        return 0.0;
    }
    let low = g.opps(p).map(|q| g.player(q).life).min().unwrap_or(99);
    dmg as f64 * 0.5 + if dmg >= low { 8.0 } else { 0.0 }
}

fn venser_plus(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    if venser_unbl_value(g, p) > 4.0 && g.perm(src).loyalty.unwrap_or(0) >= 1 {
        return None; // the -1 at combat is worth more
    }
    let t = venser_blink_target(g, p);
    Some(1.2 + t.map_or(0.0, |t| 0.5 * blink_value(g, p, t)))
}

fn venser_blink(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    if let Some(t) = venser_blink_target(g, p)
        && blink_value(g, p, t) > 0.0
    {
        blink(g, p, t)?;
    }
    Ok(())
}

fn venser_emblem_v(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(10.0)
}

/// rules.give_emblem(p, 'venser'): exile a permanent per spell you cast (rules.emblem_cast)
pub(crate) fn venser_emblem(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let e = &mut g.player_mut(p).emblems;
    if !e.contains(&"venser") {
        e.push("venser");
    }
    Ok(())
}

/// +2 blinks your permanent with the best entry ability (back at once, not at end step); -1 makes your creatures
/// unblockable before a big attack (`venser_minus`); -8 emblem (exile a permanent per spell you cast)
static VENSER: [WalkerAb; 2] = [
    WalkerAb { delta: 2, label: "blink a permanent", val: venser_plus, eff: venser_blink },
    WalkerAb { delta: -8, label: "emblem", val: venser_emblem_v, eff: venser_emblem },
];

/// -1 just before combat (it's a main-phase ability: used as the attack is about to start). A person uses it in their
/// own main phase.
fn venser_minus(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let l = g.perm(src).loyalty;
    if p != g.perm(src).owner || human_of(g, p).is_some() || l.is_none_or(|l| l < 1) {
        return Ok(());
    }
    if uses(g, p, src) >= allowed(g, p) || venser_unbl_value(g, p) <= 4.0 {
        return Ok(());
    }
    let n = uses(g, p, src) + 1;
    let stamp = round_stamp(g, p);
    let x = g.perm_mut(src);
    x.loyalty_used = Some(stamp);
    x.data.set(DataKey::LoyaltyN, Val::Int(n));
    x.loyalty = Some(l.unwrap() - 1);
    crate::glog!(g, "  {} uses Venser, the Sojourner (-1): creatures can't be blocked this turn", pname(g, p));
    if ability_window(g, p, Some(src), "-1", None, None)? {
        g.player_mut(p).unbl_all = Some(g.turn_stamp());
    }
    if controls(g, p, src) && g.perm(src).loyalty.unwrap_or(0) <= 0 {
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
    }
    Ok(())
}

// ================================================================== the seven cards added with the 10/15 list
// Credit Voucher, Mirage Mirror, Scrapheap, Angelic Page, Cabal Patriarch, Serra the Benevolent, Wall of Junk.

/// cards p would rather not hold (lands past what it needs, dead cards): the AI's own worth for them is low
fn junk_in_hand(g: &Game, p: PlayerId) -> Vec<CardId> {
    let cmd = g.player(p).cmd;
    g.player(p).hand.iter().copied().filter(|&c| c != cmd && card_worth(g, p, c, false) < 15.0).collect()
}

// ------------------------------------------------------------------ Credit Voucher
/// {2}, {T}, sacrifice: shuffle any number of cards from your hand into your library, then draw that many. The AI
/// puts back only the cards it rates low (extra lands late, dead cards): two or more in a main phase, one at the end
/// of the turn or after combat.
fn voucher_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p
        || !x.on_bf
        || x.tapped
        || x.phased
        || !crate::engine::mana::can_pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0),
            "",
        )
    {
        return Ok(vec![]);
    }
    let junk = junk_in_hand(g, p).len();
    let need = if post == Some(false) { 2 } else { 1 };
    // (it draws as many as it shuffles in, so the library ends as large as it was)
    if junk < need {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.8 + 0.3 * junk as f64, format!("Credit Voucher: put back {junk} card(s)"), src, voucher_go, 0)])
}

fn voucher_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let junk = junk_in_hand(g, p);
    if !controls(g, p, src)
        || g.perm(src).tapped
        || junk.is_empty()
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0), "", false)
    {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0),
        "",
    )? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    die(g, src, "sac")?; // the sacrifice is a cost
    if !ability_window(g, p, Some(src), "shuffle cards from hand into the library, draw that many", None, None)? {
        return Ok(true);
    }
    let junk: Vec<CardId> = junk.into_iter().filter(|c| g.player(p).hand.contains(c)).collect();
    for &c in &junk {
        remove_first(&mut g.player_mut(p).hand, c);
        g.player_mut(p).library.push(c);
    }
    shuffle_only(g, p);
    crate::glog!(g, "  {} Credit Voucher: shuffles {} card(s) away and draws {}", pname(g, p), junk.len(), junk.len());
    draw(g, p, junk.len() as u32, false)?;
    Ok(true)
}

// ------------------------------------------------------------------ Scrapheap
/// whenever an artifact or enchantment is put into your graveyard from the battlefield (Scrapheap itself too): gain 1
/// life. Tokens never reach the graveyard; a card owned by another player goes to its owner's graveyard, not yours.
/// (Covers the permanents that die by `die`: destroyed or sacrificed. Planeswalker-style direct moves don't matter
/// here: it is artifacts and enchantments only.)
fn scrap_fire(g: &mut Game, src: PermId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    let x = g.perm(m);
    if x.token || x.orig != o {
        return Ok(());
    }
    let Some(cd) = x.cd else { return Ok(()) };
    let d = g.db.get(cd);
    if d.land || !(d.types.has(Types::ARTIFACT) || d.types.has(Types::ENCHANTMENT)) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "gain 1 life", Some(2.0))? {
        return Ok(());
    }
    crate::glog!(g, "    Scrapheap: {} gains 1 life ({} went to the graveyard)", pname(g, o), name_of(g, m));
    gain(g, o, 1)
}

fn scrap_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    scrap_fire(g, src, m)
}

fn scrap_self(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    scrap_fire(g, m, m)
}

// ------------------------------------------------------------------ Mirage Mirror
/// the permanent's face becomes card `cd` (name, body, keywords, hooks), as a copy; no enter effects; a station card
/// gets its printed P/T (`yoshimaru_cards::printed_pt`) unless an animation already set the permanent's P/T
pub(crate) fn set_face(g: &mut Game, m: PermId, cd: CardId) {
    // (a copy of a face-down permanent stops being blank when it becomes something else)
    let x = g.perm_mut(m);
    if x.data.truthy(DataKey::Facedown) && !crate::impls::galadriel::face_down(x) {
        x.data.remove(DataKey::Facedown);
        x.neutered = false;
    }
    // --- scion: also Scion of the Ur-Dragon's "becomes a copy" (impls/t6_scion.rs)
    let (name, pow, tgh, fly, dt, vig, ll, war, noatk, dsl) = {
        let d = g.db.get(cd);
        let t = &d.tags;
        (
            crate::sym::intern(&d.name),
            d.pow,
            d.tgh,
            t.has(Tag::Fly),
            t.has(Tag::Dt),
            t.has(Tag::Vig),
            t.has(Tag::Lifelink),
            t.has(Tag::Warrior),
            t.has(Tag::Noatk),
            d.has_dsl(),
        )
    };
    // a station card's printed P/T is not in its card data (The Seriema's 5/5); becoming a copy is not entering, so its
    // as_enters hook does not run. An animation that already set this permanent's base P/T (`DataKey::Anim`: Tezzeret's
    // emblem's 0/0 Robot) still applies after the copy (layer 7b after layer 1), so that P/T is kept
    let (pow, tgh) = match crate::impls::yoshimaru_cards::printed_pt(g, cd) {
        Some(_) if g.perm(m).data.truthy(DataKey::Anim) => (g.perm(m).pow, g.perm(m).tgh),
        Some(pt) => pt,
        None => (pow, tgh),
    };
    if let Some(i) = g.hooks.iter().position(|&x| x == m) {
        g.hooks.remove(i);
    }
    let x = g.perm_mut(m);
    x.cd = Some(cd);
    x.name = name;
    x.pow = pow;
    x.tgh = tgh;
    x.fly = fly;
    x.dt = dt;
    x.vig = vig;
    x.lifelink = ll;
    x.warrior = war;
    x.noatk = noatk;
    if dsl {
        g.dsl_on = true;
    }
    if g.registry.get(cd).is_some_and(|i| i.live()) {
        g.hooks.push(m);
    }
    g.bf_ver += 1;
}

/// the permanents Mirage Mirror could copy for p: nonland permanents with a card (a token has no card to copy, a land
/// is never worth {2} here), not itself, and not a legendary permanent p already controls (the legend rule)
fn mirror_targets(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &t in &q.perms {
            let x = g.perm(t);
            let Some(cd) = x.cd else { continue };
            if t == src || x.phased || x.token || (x.owner != p && untargetable(g, t)) {
                continue;
            }
            if g.db.get(cd).land || x.data.truthy(DataKey::MirageMirror) {
                continue;
            }
            if x.owner == p && crate::cardcode::is_legendary(g, t) {
                continue;
            }
            if g.db.get(cd).has_subtype("aura") {
                continue; // a copy of an Aura would have nothing to enchant
            }
            out.push(t);
        }
    }
    out
}

/// pay {2} and become a copy of t until end of turn
fn mirror_become(g: &mut Game, src: PermId, p: PlayerId, t: PermId) -> Res<bool> {
    if g.perm(t).cd.is_none()
        || !controls(g, p, src)
        || !on_bf(g, t)
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0), "", false)
    {
        return Ok(false);
    }
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0), "", false)?.ok() {
        return Ok(false);
    }
    let mut t = t;
    if !ability_window(
        g,
        p,
        Some(src),
        &format!("becomes a copy of {}", name_of(g, t)),
        None,
        crate::engine::stack::aim(&mut t, |g, n| {
            g.is_creature(n) || !crate::engine::values::ptypes(g, n).has(Types::PLANESWALKER)
        }),
    )? {
        return Ok(true);
    }
    if !controls(g, p, src) || !on_bf(g, t) {
        return Ok(true); // the target left: the ability fizzles
    }
    // (what it copies is read after the window: its target may have been changed there)
    let Some(tcd) = g.perm(t).cd else { return Ok(true) };
    let own = g.perm(src).cd;
    crate::glog!(g, "  {} Mirage Mirror becomes a copy of {}", pname(g, p), name_of(g, t));
    set_face(g, src, tcd);
    if g.perm(t).data.truthy(DataKey::Facedown) {
        crate::impls::galadriel::make_blank(g, src, Some(()));
    }
    let x = g.perm_mut(src);
    x.phys = own;
    x.data.set(DataKey::MirageMirror, Val::Bool(true));
    Ok(true)
}

/// engine/turn.rs, at the start of every turn: copies made by Mirage Mirror end ("until end of turn")
pub fn mirror_revert(g: &mut Game) -> Res {
    for i in 0..g.perms.len() {
        let m = PermId(i as u32);
        if !g.perm(m).data.truthy(DataKey::MirageMirror) {
            continue;
        }
        g.perm_mut(m).data.remove(DataKey::MirageMirror);
        if !g.perm(m).on_bf {
            continue;
        }
        if let Some(own) = g.perm(m).phys {
            set_face(g, m, own);
            g.perm_mut(m).phys = None;
            mirror_lists(g, m, false); // a copy of a land (a person's Mirror) goes back to the permanent list
        }
    }
    Ok(())
}

/// a Mirage Mirror that is a copy of a land is listed with its controller's lands (`land`), else with the permanents
pub(crate) fn mirror_lists(g: &mut Game, m: PermId, land: bool) {
    let o = g.perm(m).owner;
    let in_lands = g.player(o).lands.contains(&m);
    if land && !in_lands {
        g.player_mut(o).perms.retain(|&x| x != m);
        g.player_mut(o).lands.push(m);
        g.bf_ver += 1;
    } else if !land && in_lands {
        g.player_mut(o).lands.retain(|&x| x != m);
        g.player_mut(o).perms.push(m);
        g.bf_ver += 1;
    }
}

/// how much the copy is worth as an attacker or a blocker: its printed body (a defender never attacks)
fn mirror_body(g: &Game, t: PermId) -> Option<(i32, i32, bool)> {
    let cd = g.perm(t).cd?;
    let d = g.db.get(cd);
    d.creature.then(|| (d.pow, d.tgh, d.tag(Tag::Fly)))
}

/// {2}: becomes a copy of target artifact, creature, enchantment or land until end of turn. Before attacks (main phase
/// one) the AI copies the best creature on the battlefield when that makes a 3+ power attacker; on the opponent's turn
/// `mirror_blocks` copies a good blocker.
fn mirror_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p
        || post != Some(false)
        || g.active != Some(p)
        || !x.on_bf
        || x.sick
        || x.tapped
        || x.data.truthy(DataKey::MirageMirror)
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0), "", false)
    {
        return Ok(vec![]);
    }
    let best = max_by(&mirror_targets(g, p, src), |t| match mirror_body(g, t) {
        Some((pow, _, fly)) if pow >= 3 && !g.db.get(g.perm(t).cd.unwrap()).has_kw("defender") => {
            pow as f64 + if fly { 2.0 } else { 0.0 } + 0.2 * pval(g, t)
        }
        _ => -1.0,
    });
    let Some(t) = best.filter(|&t| mirror_body(g, t).is_some_and(|b| b.0 >= 3)) else { return Ok(vec![]) };
    if g.db.get(g.perm(t).cd.unwrap()).has_kw("defender") {
        return Ok(vec![]);
    }
    let pow = mirror_body(g, t).unwrap().0;
    let label = format!("Mirage Mirror: copy {}", name_of(g, t));
    Ok(vec![ability(0.6 + 0.35 * pow as f64, label, src, mirror_go, t.0 as i64)])
}

fn mirror_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    mirror_become(g, src, p, PermId(arg as u32))
}

/// On the other player's attack: an untapped Mirror with {2} open becomes a copy of the creature that blocks the biggest
/// unblocked attacker and survives it, and blocks.
fn mirror_blocks(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    let x = g.perm(src);
    if x.owner != d
        || d == p
        || !x.on_bf
        || x.tapped
        || x.data.truthy(DataKey::MirageMirror)
        || human_of(g, d).is_some()
        || !can_pay(g, d, crate::impls::t45_urza_yawgmoth::artifact_cost(g, d, 2, 0), "", false)
        || assign.iter().any(|y| y.1 == src)
    {
        return Ok(());
    }
    let free: Vec<PermId> =
        atk.iter().copied().filter(|&a| on_bf(g, a) && !assign.iter().any(|y| y.0 == a) && epow(g, a) >= 2).collect();
    let Some(a) = max_by(&free, |a| epow(g, a) as f64) else { return Ok(()) };
    if kw(g, a, "menace") {
        return Ok(());
    }
    let cands: Vec<PermId> = mirror_targets(g, d, src)
        .into_iter()
        .filter(|&t| {
            mirror_body(g, t).is_some_and(|(pow, tgh, fly)| {
                tgh > epow(g, a)
                    && !crate::engine::combat::deathtouch_bites(g, a)
                    && (pow >= 1 || tgh >= 5)
                    && (fly || !g.perm(a).fly)
            })
        })
        .collect();
    let Some(t) = max_by(&cands, |t| {
        let (pow, tgh, _) = mirror_body(g, t).unwrap();
        (if pow >= etgh(g, a) { 10 } else { 0 } + tgh) as f64
    }) else {
        return Ok(());
    };
    if mirror_become(g, src, d, t)? && g.perm(src).data.truthy(DataKey::MirageMirror) && can_block(g, src, a) {
        assign.push((a, src));
    }
    Ok(())
}

// ------------------------------------------------------------------ Angelic Page
/// {T}: target attacking or blocking creature gets +1/+1 until end of turn. Used once blocks are declared (this hook
/// runs for both players' Pages): where the +1/+1 wins a fight or saves a creature, else on an unblocked attacker
/// (+1 damage). Not on the turn it came in (summoning sick).
fn page_blocks(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    let o = g.perm(src).owner;
    let x = g.perm(src);
    if (o != p && o != d) || !x.on_bf || x.tapped || x.sick || x.phased || human_of(g, o).is_some() {
        return Ok(());
    }
    let atk_side = o == p;
    // (own creature, the creature it fights) for each fight on o's side
    let fights: Vec<(PermId, PermId)> = assign
        .iter()
        .copied()
        .filter(|&(a, b)| on_bf(g, a) && on_bf(g, b))
        .map(|(a, b)| if atk_side { (a, b) } else { (b, a) })
        .collect();
    let first = |m: PermId| first_strike(g, m);
    let decisive = |mine: PermId, other: PermId| {
        let (mp, mt) = (epow(g, mine), etgh(g, mine));
        let (op, ot) = (epow(g, other), etgh(g, other));
        // (deathtouch takes some damage: a powerless creature pumped to 1 power has it)
        let (dto, dtm) =
            (crate::engine::combat::deathtouch(g, other) && op > 0, crate::engine::combat::deathtouch(g, mine));
        let dies = (op >= mt || dto) && !(first(mine) && !first(other) && mp >= ot);
        let dies_after = (op >= mt + 1 || dto) && !(first(mine) && !first(other) && mp + 1 >= ot);
        let kills = mp >= ot || dtm && mp > 0;
        let kills_after = mp + 1 >= ot || dtm && mp + 1 > 0;
        (dies && !dies_after) || (!kills && kills_after && !dies_after)
    };
    let mut pick = fights.iter().copied().find(|&(mine, other)| decisive(mine, other)).map(|f| f.0);
    if pick.is_none() && atk_side {
        let unblocked: Vec<PermId> = atk
            .iter()
            .copied()
            .filter(|&a| on_bf(g, a) && g.perm(a).owner == o && !assign.iter().any(|y| y.0 == a))
            .collect();
        pick = max_by(&unblocked, |a| epow(g, a) as f64);
    }
    let Some(t) = pick else { return Ok(()) };
    g.perm_mut(src).tapped = true;
    let mut t = t;
    if ability_window(
        g,
        o,
        Some(src),
        &format!("+1/+1 on {}", name_of(g, t)),
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::combatant),
    )? && on_bf(g, t)
    {
        let y = g.perm_mut(t);
        y.eot_pt = (y.eot_pt.0 + 1, y.eot_pt.1 + 1);
        crate::glog!(g, "    Angelic Page gives {} +1/+1", g.perm(t).name);
    }
    Ok(())
}

// ------------------------------------------------------------------ Wall of Junk
/// 0/7 defender. When it blocks it returns to its owner's hand at end of combat (`wall_return`, run by the combat code
/// after damage). The AI blocks freely with it: the biggest attacker nobody blocks that it survives (it is an
/// artifact spell each time it is recast, so Alela makes a Faerie each time).
fn wall_blocks(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    let x = g.perm(src);
    if x.owner != d || d == p || !x.on_bf || x.phased {
        return Ok(());
    }
    if !x.tapped && !assign.iter().any(|y| y.1 == src) && human_of(g, d).is_none() {
        let free: Vec<PermId> = atk
            .iter()
            .copied()
            .filter(|&a| {
                on_bf(g, a)
                    && !assign.iter().any(|y| y.0 == a)
                    && epow(g, a) >= 1
                    && epow(g, a) < etgh(g, src)
                    && !crate::engine::combat::deathtouch(g, a)
                    && !kw(g, a, "menace")
                    && can_block(g, src, a)
            })
            .collect();
        if let Some(a) = max_by(&free, |a| epow(g, a) as f64) {
            assign.push((a, src));
        }
    }
    if assign.iter().any(|y| y.1 == src) {
        g.perm_mut(src).data.set(DataKey::WallBlocked, Val::Bool(true));
    }
    Ok(())
}

/// end of combat: each Wall of Junk that blocked and is still on the battlefield returns to its owner's hand
pub fn wall_return(g: &mut Game, assign: &[(PermId, PermId)]) -> Res {
    for &(_, b) in assign {
        if !g.perm(b).data.truthy(DataKey::WallBlocked) {
            continue;
        }
        g.perm_mut(b).data.remove(DataKey::WallBlocked);
        if g.perm(b).on_bf {
            crate::glog!(g, "    {} returns to its owner's hand", g.perm(b).name);
            bounce(g, b)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Cabal Patriarch
/// what one activation of Cabal Patriarch pays besides {2}{B}
#[derive(Clone, Copy, PartialEq)]
enum Pay {
    Sac(PermId),
    Gy(CardId),
}

/// the cheapest costs for n activations: Faerie tokens and other spare bodies first (never Alela or Patriarch), then
/// creature cards in the graveyard
fn patriarch_costs(g: &Game, p: PlayerId, src: PermId, n: usize) -> Option<Vec<Pay>> {
    let mut bodies: Vec<PermId> = creatures(g, p)
        .into_iter()
        .filter(|&m| m != src && !g.perm(m).is_cmd && card_name(g, m) != Some(ALELA) && !no_sac(g, m))
        .filter(|&m| g.perm(m).token || pval(g, m) <= 2.5)
        .collect();
    sort_by_key(&mut bodies, |m| (!g.perm(m).token as i32, pval(g, m)));
    let gy: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    let mut out: Vec<Pay> = vec![];
    // a token first, a graveyard creature before a real card, the rest by value
    let mut bi = bodies.into_iter().peekable();
    let mut gi = gy.into_iter();
    while out.len() < n {
        match bi.peek().copied() {
            Some(b) if g.perm(b).token => {
                out.push(Pay::Sac(b));
                bi.next();
            }
            _ => {
                if let Some(c) = gi.next() {
                    out.push(Pay::Gy(c));
                } else if let Some(b) = bi.next() {
                    out.push(Pay::Sac(b));
                } else {
                    return None;
                }
            }
        }
    }
    Some(out)
}

fn pay_value(g: &Game, c: Pay) -> f64 {
    match c {
        Pay::Sac(m) => pval(g, m),
        Pay::Gy(_) => 0.4,
    }
}

/// {2}{B}, sacrifice a creature (or exile a creature card from your graveyard): target creature gets -2/-2 until end of
/// turn. Aimed at opposing creatures the -2/-2 kills (toughness 2 or less: one activation; 3 or 4: two, when the target
/// is worth much more than the costs and the mana is there).
fn patriarch_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post.is_none() || !on_bf(g, src) || !can_pay(g, p, 2, "B", false) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for t in legal_targets(g, p, "destroy", "c", false, None) {
        let th = etgh(g, t);
        if th > 4 {
            continue;
        }
        let n = if th <= 2 { 1 } else { 2 };
        if n == 2 && !can_pay(g, p, 4, "BB", false) {
            continue;
        }
        let Some(costs) = patriarch_costs(g, p, src, n) else { continue };
        let spent: f64 = costs.iter().map(|&c| pay_value(g, c)).sum::<f64>() + 0.7 * n as f64;
        let gain_v = pval(g, t);
        if gain_v < spent + 0.5 {
            continue;
        }
        out.push(ability(
            gain_v - spent,
            format!("Cabal Patriarch: {} x -2/-2 on {}", n, name_of(g, t)),
            src,
            patriarch_go,
            pack(t.0, n as u32),
        ));
    }
    Ok(out)
}

fn patriarch_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (t, n) = unpack(arg);
    let (t, n) = (PermId(t), n as usize);
    let mut did = false;
    use crate::engine::mana::for_ability;
    for _ in 0..n {
        // (each activation's cost is an ability's own: the payment before it closed the context)
        if !controls(g, p, src) || !on_bf(g, t) || !for_ability(g, src, |g| can_pay(g, p, 2, "B", false)) {
            break;
        }
        let Some(cost) = patriarch_costs(g, p, src, 1).and_then(|v| v.first().copied()) else { break };
        let paid = match cost {
            Pay::Sac(m) => for_ability(g, src, |g| crate::engine::reserve::pay_sparing(g, p, 2, "B", &[m]))?,
            Pay::Gy(_) => for_ability(g, src, |g| pay(g, p, 2, "B", false))?.ok(),
        };
        if !paid {
            break;
        }
        match cost {
            Pay::Sac(m) => die(g, m, "sac")?,
            Pay::Gy(c) => {
                if remove_first(&mut g.player_mut(p).gy, c) {
                    g.player_mut(p).exile.push(c);
                }
            }
        }
        did = true;
        let mut t = t;
        if ability_window(
            g,
            p,
            Some(src),
            "-2/-2",
            None,
            crate::engine::stack::aim(&mut t, crate::engine::stack::rule::creature),
        )? {
            shrink(g, p, t, 2)?;
        }
        crate::engine::life::check_state(g)?; // between two activations
        if g.over || !g.player(p).alive {
            break;
        }
    }
    Ok(did)
}

/// -n/-n until end of turn on m (a lethal one goes through the removal code)
fn shrink(g: &mut Game, p: PlayerId, m: PermId, n: i32) -> Res {
    if !g.perm(m).on_bf {
        return Ok(());
    }
    if etgh(g, m) <= n {
        return apply_removal(g, Some(p), m, &format!("shrink{n}"), None);
    }
    let x = g.perm_mut(m);
    x.eot_pt = (x.eot_pt.0 - n, x.eot_pt.1 - n);
    Ok(())
}

// ------------------------------------------------------------------ Serra the Benevolent
fn serra_fliers(g: &Game, p: PlayerId) -> Vec<PermId> {
    creatures(g, p).into_iter().filter(|&m| flier(g, m) || kw(g, m, "flying")).collect()
}

fn serra_plus_v(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    let ready =
        serra_fliers(g, p).into_iter().filter(|&m| !g.perm(m).tapped && (!g.perm(m).sick || has_haste(g, m))).count();
    Some(if ready > 0 { 1.2 + 0.5 * ready as f64 } else { 0.5 })
}

/// +2: your fliers get +1/+1 until end of turn
fn serra_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for m in serra_fliers(g, p) {
        let x = g.perm_mut(m);
        x.eot_pt = (x.eot_pt.0 + 1, x.eot_pt.1 + 1);
    }
    Ok(())
}

/// -3 when the board needs a body or the opponents' attackers would kill Serra at 4 loyalty
fn serra_angel_v(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let mine = creatures(g, p).len();
    let loy = g.perm(src).loyalty.unwrap_or(0);
    let threat: i32 = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased)
        .map(|m| epow(g, m))
        .sum();
    let v = if mine <= 1 {
        4.0
    } else if mine <= 3 || threat >= loy {
        2.5
    } else {
        1.0
    };
    Some(v)
}

/// -3: a 4/4 white Angel with flying and vigilance
fn serra_angel(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let spec = Tokens { fly: true, color: Some(Colors::from_letters("W")), types: vec!["angel"], ..Tokens::new(1, 4) };
    let spec = Tokens { tgh: Some(4), ..spec };
    for t in make_tokens(g, p, spec)? {
        g.perm_mut(t).vig = true;
    }
    Ok(())
}

fn serra_emblem_v(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(10.0)
}

/// -6: the emblem "if you control a creature, damage that would reduce your life total to less than 1 reduces it to 1
/// instead" (`serra_floor`, called from `lose_life`)
fn serra_emblem(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    g.player_mut(p).emblems.push("serra");
    Ok(())
}

static SERRA: [WalkerAb; 3] = [
    WalkerAb { delta: 2, label: "fliers get +1/+1", val: serra_plus_v, eff: serra_plus },
    WalkerAb { delta: -3, label: "4/4 Angel", val: serra_angel_v, eff: serra_angel },
    WalkerAb { delta: -6, label: "emblem", val: serra_emblem_v, eff: serra_emblem },
];

/// engine/life.rs: damage n to p; with Serra's emblem and a creature, it can't take p below 1 life. True if nothing is
/// left to deal.
pub fn serra_floor(g: &Game, p: PlayerId, n: &mut i32) -> bool {
    let pl = g.player(p);
    if !pl.emblems.contains(&"serra") || pl.life < 1 || *n < pl.life {
        return *n <= 0;
    }
    if !pl.perms.iter().any(|&m| !g.perm(m).phased && g.is_creature(m)) {
        return false;
    }
    *n = pl.life - 1;
    *n <= 0
}

// ------------------------------------------------------------------ Crystal Chimes
/// {3}, {T}, sacrifice: return all enchantment cards from your graveyard to your hand. The AI waits for two or more
/// (Opposition, Karmic Justice, Auras ... all come back at once).
fn chimes_options(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p
        || !x.on_bf
        || x.tapped
        || x.phased
        || !crate::engine::mana::can_pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0),
            "",
        )
    {
        return Ok(vec![]);
    }
    let n = chimes_cards(g, p).len();
    if n < 2 {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.0 + 0.5 * n as f64, format!("Crystal Chimes: {n} enchantments back"), src, chimes_go, 0)])
}

fn chimes_cards(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).types.has(Types::ENCHANTMENT)).collect()
}

pub(crate) fn chimes_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !controls(g, p, src)
        || g.perm(src).tapped
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0), "", false)
    {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0),
        "",
    )? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    die(g, src, "sac")?;
    ability_run(g, p, Some(src), None, "return all enchantment cards from the graveyard to hand", None, None, |g| {
        let back = chimes_cards(g, p);
        for &c in &back {
            remove_first(&mut g.player_mut(p).gy, c);
            g.player_mut(p).hand.push(c);
        }
        crate::glog!(g, "  {} Crystal Chimes returns {} enchantment card(s)", pname(g, p), back.len());
        Ok(())
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Angelic Shield (the AI's save)
// ------------------------------------------------------------------ Lightning Greaves
/// Lightning Greaves gives its creature shroud, so p's own Aura (or Daydream) can't target it. When the hand holds one
/// that wants the creature wearing the Greaves, move the Greaves (equip {0}) to p's best other creature first, before
/// combat on p's turn. --- generic-paths (2026-11-01): it was the Alela deck's hand AI (for Alela only), deleted with
/// it; any deck and any wearer now (`documents/audit/phase4/generic-paths-2026-11-01.md`).
fn greaves_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post != Some(false) || g.active != Some(p) || human_of(g, p).is_some() {
        return Ok(vec![]);
    }
    let Some(w) = g.perm(src).attached.filter(|&w| on_bf(g, w) && controls(g, p, w)) else { return Ok(vec![]) };
    let wants = g.player(p).hand.iter().any(|&c| {
        let aura_here = super::common::aura_spec(g, c).is_some_and(|s| {
            s.target == "own" && s.host_pick.is_none() && super::common::own_host(g, p, s, None) == Some(w)
        });
        let daydream = &*g.db.get(c).name == "Daydream" && daydream_target(g, p) == Some(w);
        (aura_here || daydream) && castable(g, p, c, "hand")
    });
    if !wants {
        return Ok(vec![]);
    }
    let others: Vec<PermId> =
        creatures(g, p).into_iter().filter(|&m| m != w && crate::engine::stack::may_equip(g, p, src, m)).collect();
    let Some(to) = max_by(&others, |m| pval(g, m)) else { return Ok(vec![]) };
    Ok(vec![ability(
        3.0,
        format!("Lightning Greaves off {}, onto {}", name_of(g, w), name_of(g, to)),
        src,
        greaves_go,
        to.0 as i64,
    )])
}

pub(crate) fn greaves_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let to = PermId(arg as u32);
    if !controls(g, p, src) || !on_bf(g, to) || g.perm(to).owner != p {
        return Ok(false);
    }
    if !crate::engine::stack::may_equip(g, p, src, to) {
        return Ok(false);
    }
    crate::glog!(g, "  {} moves Lightning Greaves to {} (for an Aura)", pname(g, p), name_of(g, to));
    let at = std::cell::Cell::new(to);
    ability_run_w(
        g,
        p,
        Some(src),
        None,
        "equip {0}",
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::yours(p)),
        0.0,
        |g, is_copy| {
            let mut to = at.get();
            if is_copy && crate::human::is_human(g, p) {
                // "you may choose a new target for the copy" (a person's Rings of Brighthearth / Peter Parker's Camera)
                let now: Vec<PermId> = creatures(g, p).into_iter().filter(|&m| m != src).collect();
                let prompt = "The copy of Lightning Greaves' equip: attach it to which creature?";
                if !now.is_empty()
                    && let Some(x) =
                        crate::human::cards::pick_perm(g, p, "target", prompt, &now, Some("keep the target"))?
                {
                    to = x;
                }
            }
            if on_bf(g, to) {
                g.perm_mut(src).attached = Some(to);
            }
            Ok(())
        },
    )?;
    Ok(true)
}

// ================================================================== registry
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, ALELA)?.cast = Some(alela_cast);
    walker(r, db, JACE, &JACE_ABILITIES)?;
    r.card(db, "Keeper of the Quiet Hour")?.etb = Some(keeper);
    let c = r.card(db, "Plan for All Outcomes")?;
    c.etb = Some(plan_etb);
    c.cast = Some(plan_cast);
    c.prio = Some(plan_prio);
    r.card(db, "Fatehold Charm")?.hand_options = Some(fatehold_draw);
    r.card(db, "Malice")?.resolve = Some(malice_resolve);
    r.card(db, "Spite // Malice")?.hand_options = Some(malice);
    r.card(db, "Muddle the Mixture")?.hand_options = Some(transmute);
    let c = r.card(db, "Ray of Command")?;
    c.hand_options = Some(ray);
    c.resolve = Some(ray_resolve);
    let c = r.card(db, "Karmic Justice")?;
    c.dies = Some(karmic);
    c.self_dies = Some(karmic_self);
    at_once(c, Event::Dies, true); // no trigger_window of their own: at once
    at_once(c, Event::SelfDies, true);
    c.prio = Some(karmic_prio);
    let c = r.card(db, "Opposition")?;
    c.upkeep = Some(opposition_upkeep);
    c.crew = Some(opposition_mine);
    at_once(c, Event::Crew, true);
    c.prio = Some(opposition_prio);
    let c = r.card(db, "Static Prison")?;
    c.etb = Some(prison);
    c.leaves = Some(prison_leaves);
    at_once(c, Event::Leaves, true);
    c.upkeep = Some(prison_upkeep);
    c.prio = Some(prison_prio);
    let c = r.card(db, "Aether Hub")?;
    c.land_etb = Some(hub_etb);
    *c = c.enter_trigger(Event::LandEtb); // "When this land enters, you get {E}"
    c.land_cols = Some(hub_cols);
    c.on_tap_land = Some(hub_tap);
    r.card(db, "Airlift Chaplain")?.etb = Some(chaplain);
    let c = r.card(db, "Jackdaw Savior")?;
    c.dies = Some(jackdaw);
    c.self_dies = Some(jackdaw_self);
    at_once(c, Event::Dies, true);
    at_once(c, Event::SelfDies, true);
    *c = c.enter_trigger(Event::Dies).enter_trigger(Event::SelfDies); // run at once, but they are triggers
    let c = r.card(db, "Plumecreed Mentor")?;
    c.etb = Some(plume);
    c.tokens_enter = Some(plume_tokens);
    at_once(c, Event::TokensEnter, true);
    *c = c.enter_trigger(Event::TokensEnter); // its enters trigger for tokens, run at once
    r.card(db, "Pileated Provisioner")?.etb = Some(provisioner);
    r.card(db, "Stirring Hopesinger")?.cast = Some(hopesinger);
    let c = r.card(db, "Desperate Futurescribe")?;
    c.crew = Some(futurescribe);
    at_once(c, Event::Crew, true);
    let c = r.card(db, "Malcator, Purity Overseer")?;
    c.etb = Some(malcator);
    c.token_created = Some(malcator_tok);
    at_once(c, Event::TokenCreated, true);
    c.end_step = Some(malcator_end);
    let c = r.card(db, "Emry, Lurker of the Loch")?;
    c.etb = Some(emry);
    c.options = Some(emry_cast);
    let c = r.card(db, "Reconstructed Thopter")?;
    c.gy_options = Some(thopter);
    c.end_step = Some(thopter_exile);
    let c = r.card(db, "Strixhaven Skycoach")?;
    c.etb = Some(skycoach);
    c.crew = Some(skycoach_crew);
    at_once(c, Event::Crew, true);
    let c = r.card(db, "Helping Hand")?;
    c.resolve = Some(helping_hand);
    c.prio = Some(helping_hand_prio);
    let c = r.card(db, "Daydream")?;
    c.resolve = Some(daydream);
    c.prio = Some(daydream_prio);
    aura(r, db, "Feather of Flight", &FEATHER)?;
    let c = r.card(db, "Ajani Fells the Godsire")?;
    c.etb = Some(ajani);
    *c = c.enter_setup(crate::hooks::Event::Etb); // a Saga: its lore counter is put as it enters (CR 714.3a)
    c.upkeep = Some(ajani_lore);
    c.saga = Some((super::common::saga_by_choice, |g, p, m| ajani_lore(g, m, p))); // a person's proliferate
    c.prio = Some(ajani_prio);
    walker(r, db, "Venser, the Sojourner", &VENSER)?;
    let c = r.card(db, "Venser, the Sojourner")?;
    c.crew = Some(venser_minus);
    at_once(c, Event::Crew, true);
    let c = r.card(db, "Credit Voucher")?;
    c.options = Some(voucher_options);
    c.prio = Some(|_, _, _| 22);
    let c = r.card(db, "Scrapheap")?;
    c.dies = Some(scrap_dies);
    c.self_dies = Some(scrap_self);
    at_once(c, Event::Dies, true);
    at_once(c, Event::SelfDies, true);
    *c = c.enter_trigger(Event::Dies).enter_trigger(Event::SelfDies); // run at once, but they are triggers
    c.prio = Some(|_, _, _| 25);
    let c = r.card(db, "Mirage Mirror")?;
    c.options = Some(mirror_options);
    c.blocks = Some(mirror_blocks);
    c.prio = Some(|_, _, _| 28);
    r.card(db, "Angelic Page")?.blocks = Some(page_blocks);
    r.card(db, "Wall of Junk")?.blocks = Some(wall_blocks);
    r.card(db, "Cabal Patriarch")?.options = Some(patriarch_options);
    walker(r, db, "Serra the Benevolent", &SERRA)?;
    r.card(db, "Serra the Benevolent")?.prio = Some(|_, _, _| 65);
    r.card(db, "Crystal Chimes")?.options = Some(chimes_options);
    r.card(db, "Lightning Greaves")?.options = Some(greaves_options);
    Ok(())
}
