//! The cards of the Vivi Ornitier cEDH benchmark list that the simulator lacked or modelled wrongly (part A: the cards
//! and rules; no deck plan). Each works for the AI and for a person.
//!
//! - **Vivi Ornitier**: her cast trigger (the {0} mana ability is `engine::activation`'s).
//! - **Ophidian Eye**: Curiosity with flash (`impls::yshtola`'s trigger).
//! - **Tandem Lookout**: soulbond; the paired creatures draw a card whenever they deal damage to an opponent.
//! - **Niv-Mizzet, Visionary**: noncombat damage your sources deal to opponents draws that many cards.
//! - **Thor, Guardian of Midgard** and **Virtue of Courage**: the same trigger may exile that many cards from your
//!   library, playable this turn. **Embereth Blaze**: Virtue's adventure, 2 damage to any target.
//! - **Twisted Image**, **Invert // Invent**: switch power and toughness (`Perm::eot_switch`); Invent's search.

use super::common::aura;
use super::faces;
use super::noncombat_damage;
use super::vivi_spells;
use crate::ai::guards;
use crate::ai::lethal::{self, Blow};
use crate::cards::{CardDb, Colors};
use crate::engine::cast::{cast_card, castable};
use crate::engine::cost::Cost;
use crate::engine::life::{check_state, gain, lose_life, lose_life_dealt};
use crate::engine::mana::{can_pay_price, cost_of, pay_price};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::{may_window, trigger_window};
use crate::engine::values::{epow, etgh, pval};
use crate::engine::zones::{draw, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Damage, DamageWatch, Opt, Registry, Src};
use crate::human::abilities::Why;
use crate::human::{Target, choices, is_human, legal, mana};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::bulk_white::{soulbond_pair, soulbond_partner};
use crate::state::{Ctx, Game};
use crate::sym::Sym;
use crate::tag::Tag;

pub const VIVI: &str = "Vivi Ornitier";

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

/// is m a Vivi Ornitier (the host or partner the AI prefers for a damage-to-cards engine)
pub fn is_vivi(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| cname(g, c) == VIVI)
}

fn opponent(g: &Game, p: PlayerId, q: PlayerId) -> bool {
    g.opps(p).any(|x| x == q)
}

// ================================================================== Vivi Ornitier
/// "Whenever you cast a noncreature spell, put a +1/+1 counter on Vivi Ornitier and it deals 1 damage to each
/// opponent." The trigger is above the spell: it resolves first, and whether or not the spell is countered.
fn vivi_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = owner(g, src);
    // a Vivi that left after the spell was cast has still triggered (CR 603.6)
    if caster != o || g.db.get(c).creature {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "+1/+1 counter and 1 damage to each opponent", Some(4.0))? {
        return Ok(());
    }
    // gone by now: no counter, but the damage still comes from Vivi as last seen (CR 608.2h)
    if g.perm(src).on_bf {
        repl::put_plus(g, src, 1);
    }
    let lifelink = noncombat_damage::source_has(g, src, "lifelink");
    let mut dealt = 0;
    noncombat_damage::dealing(g, Some(src), |g| {
        for q in g.opps(o).collect::<Vec<_>>() {
            dealt += lose_life_dealt(g, q, 1, Some(o), "triggers", None)?;
        }
        if lifelink && dealt > 0 {
            gain(g, o, dealt)?;
        }
        Ok(())
    })?;
    check_state(g)
}

// ================================================================== Tandem Lookout
/// soulbond: "you may pair this creature with another unpaired creature when either enters"
fn lookout_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if !live(g, src) || !live(g, m) || owner(g, m) != o || !g.is_creature(m) || soulbond_partner(g, src).is_some() {
        return Ok(());
    }
    let unpaired = |g: &Game, x: PermId| {
        x != src && live(g, x) && owner(g, x) == o && g.is_creature(x) && soulbond_partner(g, x).is_none()
    };
    let mut cands: Vec<PermId> =
        g.player(o).perms.iter().copied().filter(|&x| (m == src || x == m) && unpaired(g, x)).collect();
    // never into a draw loop it would not live through (a creature that pings on each draw)
    if !is_human(g, o) && !guards::loop_wins(g, o) {
        cands.retain(|&x| !guards::pings_on_draw(g, x));
    }
    // the AI pairs with Vivi, else a creature that attacks well; otherwise it keeps the Lookout free for Vivi
    let pick = cands.iter().copied().find(|&x| is_vivi(g, x)).or_else(|| {
        let big: Vec<PermId> = cands.iter().copied().filter(|&x| epow(g, x) >= 2).collect();
        max_by(&big, |x| pval(g, x))
    });
    if cands.is_empty() || (pick.is_none() && !is_human(g, o)) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "pair (soulbond)", Some(3.0))? || !live(g, src) {
        return Ok(());
    }
    let pick = if is_human(g, o) {
        let now: Vec<PermId> = cands.iter().copied().filter(|&x| unpaired(g, x)).collect();
        crate::human::cards::pick_perm(
            g,
            o,
            "target",
            "Tandem Lookout: pair it with which creature (soulbond)?",
            &now,
            Some("don't pair"),
        )?
    } else {
        pick.filter(|&x| unpaired(g, x))
    };
    if let Some(t) = pick
        && soulbond_partner(g, src).is_none()
    {
        soulbond_pair(g, src, t);
    }
    Ok(())
}

fn lookout_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    for &t in toks {
        lookout_etb(g, src, p, t)?;
    }
    Ok(())
}

/// is `m`, a creature of p's, paired so that it draws a card for each damage it deals to an opponent?
pub fn lookout_paired(g: &Game, p: PlayerId, m: PermId) -> bool {
    owner(g, m) == p
        && soulbond_partner(g, m).is_some_and(|o| [m, o].iter().any(|&x| g.perm(x).name == "Tandem Lookout"))
}

/// is `a` one of the two paired creatures (each has "whenever this creature deals damage to an opponent, draw a card")
fn lookout_pair_has(g: &Game, src: Src, a: PermId) -> bool {
    soulbond_partner(g, src).is_some_and(|o| a == src || a == o)
}

fn lookout_draw(g: &mut Game, src: Src, a: PermId) -> Res {
    let o = owner(g, src);
    let name = g.perm(a).name;
    if !trigger_window(g, o, Some(a), &format!("draw a card ({name} dealt damage, paired)"), Some(4.0))? {
        return Ok(());
    }
    noncombat_damage::draw(g, o, 1)
}

fn lookout_sees(g: &Game, src: Src, hit: &Damage) -> bool {
    hit.source.is_some_and(|a| lookout_pair_has(g, src, a)) && opponent(g, owner(g, src), hit.d)
}

fn lookout_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let Some(a) = hit.source else { return Ok(()) };
    lookout_draw(g, src, a)
}

// ================================================================== "a source you control deals noncombat damage"
fn yours_sees(g: &Game, src: Src, hit: &Damage) -> bool {
    hit.actor == Some(owner(g, src)) && opponent(g, owner(g, src), hit.d)
}

/// Niv-Mizzet, Visionary: "you draw that many cards"
fn niv_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), &format!("draw {} cards", hit.n), Some(6.0))? {
        return Ok(());
    }
    noncombat_damage::draw(g, o, hit.n as u32)
}

/// Thor, Virtue of Courage: "you may exile that many cards from the top of your library. You may play those cards this
/// turn." The AI declines only when too few cards would be left for its next draws (`guards::library_reserve`).
fn exile_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let o = owner(g, src);
    let taken = g.player(o).library.len().min(hit.n as usize);
    if !guards::may_draw(g, o, taken) {
        return Ok(());
    }
    if !may_window(g, o, Some(src), &format!("exile {} cards to play this turn", hit.n), Some(5.0))? {
        return Ok(());
    }
    let name = g.perm(src).name;
    exile_to_play(g, o, hit.n as usize, name);
    Ok(())
}

/// exile the top n cards of p's library, playable this turn (held in the hand, marked: `Player::impulse`)
fn exile_to_play(g: &mut Game, p: PlayerId, n: usize, why: &str) {
    let n = n.min(g.player(p).library.len());
    let top: Vec<CardId> = (0..n).filter_map(|_| g.player_mut(p).library.pop()).collect();
    if top.is_empty() {
        return;
    }
    let pl = g.player_mut(p);
    for &c in &top {
        pl.hand.push(c);
        pl.seen.insert(c);
    }
    pl.impulse.extend(&top);
    let names: Vec<&str> = top.iter().map(|&c| cname(g, c)).collect();
    crate::glog!(g, "    {why} exiles {} (playable this turn)", names.join(", "));
}

// ================================================================== Virtue of Courage // Embereth Blaze
pub const VIRTUE: &str = "Virtue of Courage // Embereth Blaze";
/// an exiled card that stays castable (below the plot and foretell marks of `impulse_long`, above any turn number)
/// can p still cast c's adventure: the card in hand is not the one already on its adventure
fn blaze_open(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).hand.contains(&c) && !g.player(p).adv_done.contains(&c)
}

fn red() -> Colors {
    Colors::from_letters("R")
}

/// "Embereth Blaze deals 2 damage to any target."
fn blaze_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    // a spell whose target is gone on resolution does nothing, and is not exiled on its adventure (CR 608.2b)
    let t = ctx.face.map(Target::Player).or(ctx.target.map(Target::Perm));
    let Some(t) = t.filter(|t| choices::damage_targets(g, p, red()).contains(t)) else {
        crate::glog!(g, "    Embereth Blaze fizzles (no legal target)");
        return Ok("gy");
    };
    match t {
        Target::Player(q) => lose_life(g, q, 2, Some(p), "burn", None)?,
        Target::Perm(m) if g.is_creature(m) => apply_removal(g, Some(p), m, "dmg2", Some(c))?,
        Target::Perm(m) => choices::apply_damage(g, p, Target::Perm(m), 2, "Embereth Blaze", "burn")?,
    }
    Ok("adventure")
}

/// the choices of Embereth Blaze cast at `t`
fn blaze_ctx(t: Target) -> Ctx {
    let ctx = Ctx { mode: Some("adventure"), ..Ctx::default() };
    match t {
        Target::Player(q) => Ctx { face: Some(q), ..ctx },
        Target::Perm(m) => Ctx { target: Some(m), ..ctx },
    }
}

/// the AI's Blaze: an opponent it kills, else the creature it kills that is worth most (2 or more)
fn blaze_pick(g: &Game, p: PlayerId) -> Option<(Target, f64)> {
    let legal = choices::damage_targets(g, p, red());
    let blaze = faces::face(g, "Embereth Blaze");
    let kills = |q: PlayerId| lethal::finishes(g, q, &[Blow::spell(p, 2 - lethal::cast_gain(g, q, p, blaze))]);
    if let Some(q) = g.opps(p).find(|&q| legal.contains(&Target::Player(q)) && kills(q)) {
        return Some((Target::Player(q), 50.0));
    }
    let dead: Vec<PermId> = legal
        .iter()
        .filter_map(|&t| match t {
            Target::Perm(m) if owner(g, m) != p && g.is_creature(m) && etgh(g, m) <= 2 => Some(m),
            _ => None,
        })
        .collect();
    let m = max_by(&dead, |m| pval(g, m)).filter(|&m| pval(g, m) >= 2.0)?;
    Some((Target::Perm(m), 1.0 + pval(g, m) / 2.0))
}

fn blaze_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let blaze = faces::face(g, "Embereth Blaze");
    let cost = cost_of(g, p, blaze);
    if post.is_none() && g.active == Some(p)
        || !blaze_open(g, p, c)
        || !castable(g, p, blaze, "hand")
        || !can_pay_price(g, p, blaze, &cost, false)
    {
        return Ok(vec![]);
    }
    let Some((_, utility)) = blaze_pick(g, p) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility,
        label: "Blaze: 2 damage (Virtue's adventure)".into(),
        act: Some(Action::Plan { f: blaze_go, arg: c.0 as i64 }),
    }])
}

fn blaze_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some((t, _)) = blaze_pick(g, p) else { return Ok(false) };
    let blaze = faces::face(g, "Embereth Blaze");
    let cost = cost_of(g, p, blaze);
    if !blaze_open(g, p, c) || !castable(g, p, blaze, "hand") || !pay_price(g, p, blaze, &cost, false)?.ok() {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", blaze_ctx(t))?;
    Ok(true)
}

/// the adventure card `c`: cast as which? (Virtue of Courage, Brazen Borrower, Beanstalk Giant). The permanent half is
/// the only one without a question when the adventure can't be cast.
fn ask_adventure(g: &mut Game, p: PlayerId, c: CardId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    let Some(spell) = faces::adventure_of(g, c) else { return Ok(Asked::Go(way.pay())) };
    let name = cname(g, spell);
    let cost = way.price(g, p, spell);
    let targets: Vec<Target> = match name {
        "Embereth Blaze" => choices::damage_targets(g, p, red()),
        "Petty Theft" => crate::engine::removal::legal_targets(g, p, "bounce", "nl", false, Some(spell))
            .into_iter()
            .map(Target::Perm)
            .collect(),
        _ => vec![],
    };
    let aimed = name != "Fertile Footsteps";
    let open = !g.player(p).adv_done.contains(&c)
        && castable(g, p, spell, way.zone)
        && (aimed || way.free || legal::sorcery_timing(g, p).is_none()) // Fertile Footsteps is a sorcery
        && (way.free || mana::card_cost_problem(g, p, spell, &cost).is_none())
        && !(aimed && targets.is_empty());
    if open {
        let labels = match name {
            "Embereth Blaze" => [
                "cast Virtue of Courage (the enchantment)".to_string(),
                "Embereth Blaze ({1}{R} instant): 2 damage to any target; Virtue can be cast later from exile"
                    .to_string(),
            ],
            "Petty Theft" => [
                "cast Brazen Borrower (the creature)".to_string(),
                "Petty Theft ({1}{U} instant): return target nonland permanent of an opponent; Borrower later from exile"
                    .to_string(),
            ],
            _ => [
                "cast Beanstalk Giant (the creature)".to_string(),
                "Fertile Footsteps ({2}{G} sorcery): a basic land; Giant later from exile".to_string(),
            ],
        };
        let prompt = format!("{}: which half?", cname(g, c));
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Asked::Backed);
        };
        if k == 1 {
            if aimed {
                let prompt = if name == "Embereth Blaze" {
                    "Embereth Blaze: deal 2 damage to which target?".to_string()
                } else {
                    "Petty Theft: return which nonland permanent?".to_string()
                };
                let names: Vec<String> = targets.iter().map(|&x| legal::describe_target(g, p, x)).collect();
                let Some(k) = choices::choose(g, p, "target", &prompt, &names, Some("cancel"), None)? else {
                    return Ok(Asked::Backed);
                };
                match targets[k] {
                    Target::Player(q) => ctx.face = Some(q),
                    Target::Perm(m) => ctx.target = Some(m),
                }
            }
            ctx.mode = Some("adventure");
            return Ok(Asked::Go(Pay { cost, ..way.pay() }));
        }
    }
    // the permanent half, at its own timing
    if way.zone == "hand"
        && !way.free
        && let Some(why) = legal::check_cast(g, p, c, "hand")
    {
        return Ok(Asked::Refused(why));
    }
    ctx.mode = Some("permanent");
    Ok(Asked::Go(way.pay()))
}

// ================================================================== switching power and toughness
/// switch m's power and toughness until end of turn (CR 613.4d)
pub fn switch_pt(g: &mut Game, m: PermId) {
    let x = g.perm_mut(m);
    x.eot_switch = !x.eot_switch;
    let name = x.name;
    crate::glog!(g, "    {name}: power and toughness switched ({}/{})", epow(g, m), etgh(g, m));
}

/// the creatures p's spell of these colours may target
pub(crate) fn creature_targets(g: &Game, p: PlayerId, colours: Colors) -> Vec<PermId> {
    choices::damage_targets(g, p, colours)
        .into_iter()
        .filter_map(|t| match t {
            Target::Perm(m) if g.is_creature(m) => Some(m),
            _ => None,
        })
        .collect()
}

fn blue() -> Colors {
    Colors::from_letters("U")
}

/// opposing creatures that a switch kills (no power), the most valuable first
fn switch_kills(g: &Game, p: PlayerId, colours: Colors) -> Vec<PermId> {
    let mut v: Vec<PermId> = creature_targets(g, p, colours)
        .into_iter()
        .filter(|&m| owner(g, m) != p && epow(g, m) <= 0 && pval(g, m) >= 1.0)
        .collect();
    v.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
    v
}

/// the AI's Twisted Image: a creature it kills, else one a switch does not change (the card is cast for the draw)
fn twisted_pick(g: &Game, p: PlayerId) -> Option<(PermId, f64)> {
    if let Some(&m) = switch_kills(g, p, blue()).first() {
        return Some((m, 2.0 + pval(g, m) / 2.0));
    }
    let same: Vec<PermId> = creature_targets(g, p, blue()).into_iter().filter(|&m| epow(g, m) == etgh(g, m)).collect();
    let m = same.iter().copied().find(|&m| owner(g, m) == p).or_else(|| same.first().copied())?;
    Some((m, 1.5))
}

/// "Switch target creature's power and toughness until end of turn. Draw a card."
fn twisted_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|t| creature_targets(g, p, blue()).contains(t)) else {
        crate::glog!(g, "    Twisted Image fizzles (no legal target)");
        return Ok("");
    };
    switch_pt(g, t);
    draw(g, p, 1, false)?;
    Ok("")
}

fn twisted_options(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let Some((_, utility)) = twisted_pick(g, p) else { return Ok(vec![]) };
    if !castable(g, p, c, "hand") || !can_pay_price(g, p, c, &cost_of(g, p, c), false) {
        return Ok(vec![]);
    }
    let act = Some(Action::Plan { f: twisted_go, arg: c.0 as i64 });
    Ok(vec![Opt { utility, label: "Twisted Image".into(), act }])
}

fn twisted_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some((t, _)) = twisted_pick(g, p) else { return Ok(false) };
    let cost = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) || !pay_price(g, p, c, &cost, false)?.ok() {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })
}

// ------------------------------------------------------------------ Invert // Invent
pub const INVERT: &str = "Invert // Invent";

fn blue_red() -> Colors {
    Colors::from_letters("UR")
}

/// `ctx.mode` "invent": the Invent half; otherwise Invert on the creatures in `ctx.perms`
fn split_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if ctx.mode == Some("invent") {
        invent(g, p)?;
        return Ok("");
    }
    let legal = creature_targets(g, p, blue_red());
    for &m in ctx.perms.iter().take(2) {
        if legal.contains(&m) {
            switch_pt(g, m);
        }
    }
    Ok("")
}

/// "Search your library for an instant card and/or a sorcery card, reveal them, put them into your hand, then shuffle."
fn invent(g: &mut Game, p: PlayerId) -> Res {
    if let Some(a) = crate::engine::zones::agent_for(g, p) {
        // Opposition Agent: its controller makes the search, one of each kind
        let mut found = vec![];
        for (kind, sorcery) in [("instant", false), ("sorcery", true)] {
            let mut legal = crate::engine::zones::searchable(g, p);
            legal.retain(|&c| if sorcery { g.db.get(c).sorcery } else { g.db.get(c).instant });
            let what = format!("search for a {kind} card");
            found.extend(crate::engine::zones::agent_picks(g, a, p, &legal, 1, &what, false)?);
        }
        crate::engine::zones::searched(g, p, found);
        return Ok(());
    }
    for (kind, sorcery) in [("instant", false), ("sorcery", true)] {
        let mut pool: Vec<CardId> = vec![];
        for c in crate::engine::zones::searchable(g, p) {
            let d = g.db.get(c);
            if (if sorcery { d.sorcery } else { d.instant }) && !pool.iter().any(|&x| cname(g, x) == cname(g, c)) {
                pool.push(c);
            }
        }
        if pool.is_empty() {
            continue;
        }
        let pick = if is_human(g, p) {
            pool.sort_by(|&a, &b| cname(g, a).cmp(cname(g, b)));
            let labels: Vec<String> = pool.iter().map(|&c| cname(g, c).to_string()).collect();
            let prompt = format!("Invent: which {kind} card?");
            choices::choose(g, p, "search", &prompt, &labels, Some("find nothing"), None)?.map(|k| pool[k])
        } else {
            max_by(&pool, |c| crate::ai::values::card_worth(g, p, c))
        };
        let Some(c) = pick else { continue };
        if !crate::engine::zones::take_found(g, p, c) {
            continue;
        }
        let pl = g.player_mut(p);
        pl.hand.push(c);
        pl.seen.insert(c);
        pl.stat("tutored", 1);
        crate::glog!(g, "    Invent finds {}", cname(g, c));
    }
    crate::engine::tutors::shuffle_library(g, p);
    Ok(())
}

fn split_options(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let mut out = vec![];
    if !castable(g, p, c, "hand") {
        return Ok(out);
    }
    let kills = switch_kills(g, p, blue_red());
    let blue = cost_of(g, p, faces::face(g, "Invert"));
    if !kills.is_empty() && (can_pay_price(g, p, c, &blue, false) || can_pay_price(g, p, c, &with_red(&blue), false)) {
        let utility = 2.0 + kills.iter().take(2).map(|&m| pval(g, m)).sum::<f64>() / 2.0;
        let act = Some(Action::Plan { f: invert_go, arg: c.0 as i64 });
        out.push(Opt { utility, label: "Invert".into(), act });
    }
    let invent = faces::face(g, "Invent");
    let cost = cost_of(g, p, invent);
    if castable(g, p, invent, "hand") && can_pay_price(g, p, invent, &cost, false) {
        let act = Some(Action::Plan { f: invent_go, arg: c.0 as i64 });
        out.push(Opt { utility: 3.0, label: "Invent".into(), act });
    }
    Ok(out)
}

/// Invert's {U/R} paid with red (an increase beside it is generic mana)
fn with_red(cost: &Cost) -> Cost {
    match cost.pips() {
        "U" => cost.with_pips("R".into()),
        _ => cost.clone(),
    }
}

fn invert_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let perms: Vec<PermId> = switch_kills(g, p, blue_red()).into_iter().take(2).collect();
    let invert = faces::face(g, "Invert");
    let cost = cost_of(g, p, invert);
    // {U/R}: blue, else red
    if perms.is_empty()
        || !g.player(p).hand.contains(&c)
        || !castable(g, p, invert, "hand")
        || !(pay_price(g, p, invert, &cost, false)?.ok() || pay_price(g, p, invert, &with_red(&cost), false)?.ok())
    {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { perms, mode: Some("invert"), ..Ctx::default() })
}

fn invent_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let invent = faces::face(g, "Invent");
    let cost = cost_of(g, p, invent);
    if !g.player(p).hand.contains(&c) || !castable(g, p, invent, "hand") || !pay_price(g, p, invent, &cost, false)?.ok()
    {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { mode: Some("invent"), ..Ctx::default() })
}

fn ask_split(g: &mut Game, p: PlayerId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    let (invert, invent) = (faces::face(g, "Invert"), faces::face(g, "Invent"));
    let halves = [
        "Invert ({U/R}): switch the power and toughness of up to two creatures".to_string(),
        "Invent ({4}{U}{R}): search for an instant and/or a sorcery".to_string(),
    ];
    let prompt = format!("{INVERT}: which half?");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &halves, Some("cancel"), None)? else {
        return Ok(Asked::Backed);
    };
    if k == 1 {
        let cost = way.price(g, p, invent);
        if let Some(why) = mana::card_cost_problem(g, p, invent, &cost) {
            return Ok(Asked::Refused(format!("Can't cast Invent. {why}")));
        }
        ctx.mode = Some("invent");
        return Ok(Asked::Go(Pay { cost, ..way.pay() }));
    }
    let mut cost = way.price(g, p, invert);
    // {U/R}: blue, else red
    if mana::card_cost_problem(g, p, invert, &cost).is_some() {
        cost = with_red(&cost);
    }
    if let Some(why) = mana::card_cost_problem(g, p, invert, &cost) {
        return Ok(Asked::Refused(format!("Can't cast Invert. {why}")));
    }
    let mut perms: Vec<PermId> = vec![];
    for i in 1..=2 {
        let left: Vec<PermId> = creature_targets(g, p, blue_red()).into_iter().filter(|m| !perms.contains(m)).collect();
        if left.is_empty() {
            break;
        }
        let mut labels: Vec<String> = left.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        labels.push("no more targets".into());
        let prompt = format!("Invert: target {i} of up to two creatures?");
        let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Asked::Backed);
        };
        let Some(&m) = left.get(k) else { break };
        perms.push(m);
    }
    ctx.mode = Some("invert");
    ctx.perms = perms;
    Ok(Asked::Go(Pay { cost, ..way.pay() }))
}

/// cards whose every AI cast is one of this module's own options (never the generic cast)
pub fn ai_own_options(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), "Twisted Image" | INVERT) || vivi_spells::ai_own_options(g, c)
}

// ================================================================== a person's casting
/// How a person is casting a card, in whatever zone it is: what the way charges, and what it allows. The card's own
/// questions (modes, targets, X, division, alternative costs) are asked for every way (`ask`).
#[derive(Debug, Clone)]
pub struct Way {
    pub zone: &'static str,
    /// what the way charges for the printed card (a cast without paying its mana cost: the cost increases, if it pays
    /// them, CR 118.9d)
    pub cost: Cost,
    /// may an alternative cost be used (not beside flashback or another alternative cost, CR 118.9a)
    pub alt_ok: bool,
    /// cast without paying its mana cost: X is 0 (107.3b)
    pub free: bool,
    /// the graveyard permission this cast uses (its price at X, and its cap on X)
    pub gyway: Option<crate::engine::gycast::GyWay>,
}

/// what there is to pay once the questions are answered
#[derive(Debug, Clone, Default)]
pub struct Pay {
    pub cost: Cost,
    /// creatures convoking
    pub tap: Vec<PermId>,
    /// a card exiled from hand (Blazing Shoal)
    pub pitch: Option<CardId>,
    /// the card's alternative cost (`engine::altcost`)
    pub alt: bool,
}

pub enum Asked {
    Backed,
    Refused(String),
    Go(Pay),
}

impl Way {
    pub fn pay(&self) -> Pay {
        Pay { cost: self.cost.clone(), ..Pay::default() }
    }

    /// the mana for one half of the card
    fn price(&self, g: &Game, p: PlayerId, face: CardId) -> Cost {
        if self.free { self.cost.clone() } else { cost_of(g, p, face) }
    }
}

/// does a person cast c from hand through this module's questions (`person_hand`)
pub fn has_person_hand(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), VIRTUE | INVERT | "Brazen Borrower // Petty Theft" | "Beanstalk Giant // Fertile Footsteps")
        || vivi_spells::has_person_hand(g, c)
}

/// creatures convoking are tapped (or untapped again when the payment fails)
pub fn set_tapped(g: &mut Game, ms: &[PermId], on: bool) {
    for &m in ms {
        g.perm_mut(m).tapped = on;
    }
}

/// does c put questions of this module's to a person, however it is cast
pub fn asks(g: &Game, c: CardId) -> bool {
    has_person_hand(g, c) || faces::adventure_of(g, c).is_some()
}

/// have these choices been made already (the caster was asked before paying)?
pub fn answered(ctx: &Ctx) -> bool {
    ctx.target.is_some() || ctx.face.is_some() || ctx.mode.is_some() || !ctx.perms.is_empty()
}

/// removal that is its tags alone (no compiled ability, no card code): its target is the cast's `Ctx`, and without one
/// it does nothing
fn tag_removal(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.perm
        && d.tag(Tag::Rem)
        && !d.tag(Tag::Wipe)
        && !d.tag(Tag::Ctr)
        && !d.has_dsl()
        && g.registry.get(c).is_none_or(|i| i.resolve.is_none())
}

/// the target of tag removal cast by a card's effect. With none (or none wanted) it is cast and does nothing; the mode
/// says it was asked, so it is not asked again.
fn aim_tag_removal(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    if !is_human(g, p) {
        *ctx = crate::engine::cast::spell_targets(g, p, c, Some(ctx));
    } else {
        let targets = legal::spell_targets(g, p, c).unwrap_or_default();
        if !targets.is_empty() {
            let labels: Vec<String> = targets.iter().map(|&t| legal::describe_target(g, p, t)).collect();
            let prompt = format!("{}: choose a target", cname(g, c));
            let none = Some("no target (it does nothing)");
            match choices::choose(g, p, "target", &prompt, &labels, none, None)?.map(|k| targets[k]) {
                Some(Target::Player(q)) => ctx.face = Some(q),
                Some(Target::Perm(m)) => ctx.target = Some(m),
                None => {}
            }
        }
    }
    if !answered(ctx) {
        ctx.mode = Some("untargeted");
    }
    Ok(())
}

/// the `Ctx` of a card another player's effect would have p cast from elsewhere (it passes through p's hand): the
/// questions are answered before the card moves, so one that is not cast stays where it is (None)
pub fn effect_ctx(g: &mut Game, p: PlayerId, c: CardId, owner: Option<PlayerId>) -> Res<Option<Ctx>> {
    let mut ctx = Ctx { owner, ..Ctx::default() };
    Ok(free_choices(g, p, c, "hand", &mut ctx)?.then_some(ctx))
}

/// does a cast of c with these choices still have to answer its questions: it was cast by a card's effect
pub fn needs_choices(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    if answered(ctx) {
        return false;
    }
    if tag_removal(g, c) {
        return true;
    }
    if is_human(g, p) {
        asks(g, c) || matches!(cname(g, c), "Twisted Image" | vivi_spells::RIDE)
    } else {
        vivi_spells::ai_free_asks(g, c) || matches!(cname(g, c), "Twisted Image" | INVERT)
    }
}

/// the choices of c cast without paying its mana cost by a card's effect (cascade, Beseech the Mirror ...), written
/// into `ctx`; false: it is not cast. A free cast has X = 0 and uses no alternative cost.
pub fn free_choices(g: &mut Game, p: PlayerId, c: CardId, zone: Sym, ctx: &mut Ctx) -> Res<bool> {
    if !needs_choices(g, p, c, ctx) {
        return Ok(true);
    }
    if tag_removal(g, c) && !asks(g, c) {
        aim_tag_removal(g, p, c, ctx)?;
        return Ok(true);
    }
    if is_human(g, p) {
        let way = Way { zone, cost: Cost::default(), alt_ok: false, free: true, gyway: None };
        return Ok(matches!(ask(g, p, c, &way, ctx)?, Asked::Go(_)));
    }
    Ok(match cname(g, c) {
        "Twisted Image" => twisted_pick(g, p).map(|(t, _)| ctx.target = Some(t)).is_some(),
        INVERT => {
            let kills: Vec<PermId> = switch_kills(g, p, blue_red()).into_iter().take(2).collect();
            ctx.mode = Some(if kills.is_empty() { "invent" } else { "invert" });
            ctx.perms = kills;
            true
        }
        _ => vivi_spells::ai_free(g, p, c, ctx),
    })
}

/// the person's answers for c, cast `way`, written into `ctx`
pub fn ask(g: &mut Game, p: PlayerId, c: CardId, way: &Way, ctx: &mut Ctx) -> Res<Asked> {
    match cname(g, c) {
        INVERT => ask_split(g, p, way, ctx),
        _ if faces::adventure_of(g, c).is_some() => ask_adventure(g, p, c, way, ctx),
        _ => vivi_spells::ask(g, p, c, way, ctx),
    }
}

/// a person casts c from hand, when this module asks its questions (None: not one of its cards)
pub fn person_hand(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Why>> {
    if !has_person_hand(g, c) {
        return Ok(None);
    }
    if !faces::adventure_of(g, c).is_some() && !castable(g, p, c, "hand") {
        return Ok(Some(Some("Something on the battlefield stops you casting that right now.".into())));
    }
    Ok(Some(crate::human::human::cast(g, p, c, "hand")?))
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, VIVI)?.cast = Some(vivi_cast);
    aura(r, db, "Ophidian Eye", &crate::impls::yshtola::CURIOSITY)?;
    let eye = r.card(db, "Ophidian Eye")?;
    eye.damage_opp = Some(crate::impls::yshtola::CURIOSITY_DAMAGE);
    let t = r.card(db, "Tandem Lookout")?;
    t.etb = Some(lookout_etb);
    t.tokens_enter = Some(lookout_tokens);
    t.damage_opp = Some(DamageWatch { combat: true, sees: lookout_sees, run: lookout_hit });
    *t = t.enter_trigger(crate::hooks::Event::TokensEnter); // soulbond triggers for creature tokens too
    r.card(db, "Niv-Mizzet, Visionary")?.damage_opp =
        Some(DamageWatch { combat: false, sees: yours_sees, run: niv_hit });
    r.card(db, "Thor, Guardian of Midgard")?.damage_opp =
        Some(DamageWatch { combat: false, sees: yours_sees, run: exile_hit });
    r.card(db, "Embereth Blaze")?.resolve = Some(blaze_resolve);
    for half in ["Invert", "Invent"] {
        r.card(db, half)?.resolve = Some(split_resolve);
    }
    let v = r.card(db, VIRTUE)?;
    v.damage_opp = Some(DamageWatch { combat: false, sees: yours_sees, run: exile_hit });
    v.hand_options = Some(blaze_options);
    let t = r.card(db, "Twisted Image")?;
    t.resolve = Some(twisted_resolve);
    t.hand_options = Some(twisted_options);
    let s = r.card(db, INVERT)?;
    s.resolve = Some(split_resolve);
    s.hand_options = Some(split_options);
    vivi_spells::register(r, db)?;
    super::vivi_lands::register(r, db)
}
