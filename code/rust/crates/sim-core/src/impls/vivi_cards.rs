//! The cards of the Vivi Ornitier cEDH benchmark list that the simulator lacked or modelled wrongly (part A: the cards
//! and rules; no deck plan). Each works for the AI and for a person.
//!
//! - **Vivi Ornitier**: her cast trigger (the mana ability is not built).
//! - **Ophidian Eye**: Curiosity with flash (`impls::yshtola`'s trigger).
//! - **Tandem Lookout**: soulbond; the paired creatures draw a card whenever they deal damage to an opponent.
//! - **Niv-Mizzet, Visionary**: noncombat damage your sources deal to opponents draws that many cards.
//! - **Thor, Guardian of Midgard** and **Virtue of Courage**: the same trigger may exile that many cards from your
//!   library, playable this turn. **Embereth Blaze**: Virtue's adventure, 2 damage to any target.
//! - **Twisted Image**, **Invert // Invent**: switch power and toughness (`Perm::eot_switch`); Invent's search.

use super::common::aura;
use super::noncombat_damage;
use super::vivi_spells;
use crate::ai::guards;
use crate::cards::{CardDb, Colors};
use crate::engine::cast::{cast_card, castable, on_cast};
use crate::engine::life::{check_state, gain, lose_life, lose_life_dealt};
use crate::engine::mana::{can_pay_spell, pay_spell};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::{counter_window, may_window, trigger_window};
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

fn pname(g: &Game, p: PlayerId) -> crate::sym::Sym {
    g.player(p).name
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
/// turn." The AI declines only when it would leave itself fewer than three cards to draw.
fn exile_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let o = owner(g, src);
    if !is_human(g, o) && g.player(o).library.len() < hit.n as usize + 3 {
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
const ADVENTURE_MARK: u32 = u32::MAX / 4;
const BLAZE_COST: (u32, &str) = (1, "R");

/// can p still cast c's adventure: the card in hand is not the one already on its adventure
fn blaze_open(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).hand.contains(&c) && !g.player(p).adv_done.contains(&c)
}

fn red() -> Colors {
    Colors::from_letters("R")
}

/// Embereth Blaze is cast (paid already) at `t`: 2 damage, then the card is exiled and Virtue may be cast from there
fn blaze_cast(g: &mut Game, p: PlayerId, c: CardId, t: Target) -> Res {
    let Some(i) = g.player(p).hand.iter().position(|&x| x == c) else { return Ok(()) };
    g.player_mut(p).hand.remove(i);
    crate::engine::zones::played_from_hand(g, p, c);
    let what = match t {
        Target::Player(q) => pname(g, q).to_string(),
        Target::Perm(m) => g.perm(m).name.to_string(),
    };
    crate::glog!(g, "  {} casts Embereth Blaze: 2 damage to {what}", pname(g, p));
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    g.resolving += 1; // what the spell triggers waits until it has resolved
    let r = blaze_resolve(g, p, c, t);
    g.resolving -= 1;
    r?;
    check_state(g)?;
    crate::engine::stack::flush_if_idle(g)
}

fn blaze_resolve(g: &mut Game, p: PlayerId, c: CardId, t: Target) -> Res {
    on_cast(g, p, c)?;
    if !counter_window(g, p, c, 2.0, vec![])? {
        g.player_mut(p).gy.push(c);
        return Ok(());
    }
    // a spell whose target is gone on resolution does nothing, and is not exiled on its adventure (CR 608.2b)
    let legal = choices::damage_targets(g, p, red()).contains(&t);
    if !legal {
        g.player_mut(p).gy.push(c);
        return Ok(());
    }
    noncombat_damage::dealing(g, None, |g| match t {
        Target::Player(q) => lose_life(g, q, 2, Some(p), "burn", None),
        Target::Perm(m) if g.is_creature(m) => apply_removal(g, Some(p), m, "dmg2", Some(c)),
        Target::Perm(m) => choices::apply_damage(g, p, Target::Perm(m), 2, "Embereth Blaze", "burn"),
    })?;
    let pl = g.player_mut(p);
    pl.hand.push(c);
    pl.impulse_long.push((c, ADVENTURE_MARK));
    pl.adv_done.push(c);
    Ok(())
}

/// the AI's Blaze: an opponent it kills, else the creature it kills that is worth most (2 or more)
fn blaze_pick(g: &Game, p: PlayerId) -> Option<(Target, f64)> {
    let legal = choices::damage_targets(g, p, red());
    if let Some(q) = g.opps(p).find(|&q| g.player(q).life <= 2 && legal.contains(&Target::Player(q))) {
        return Some((Target::Player(q), 50.0));
    }
    let kills: Vec<PermId> = legal
        .iter()
        .filter_map(|&t| match t {
            Target::Perm(m) if owner(g, m) != p && g.is_creature(m) && etgh(g, m) <= 2 => Some(m),
            _ => None,
        })
        .collect();
    let m = max_by(&kills, |m| pval(g, m)).filter(|&m| pval(g, m) >= 2.0)?;
    Some((Target::Perm(m), 1.0 + pval(g, m) / 2.0))
}

fn blaze_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() && g.active == Some(p)
        || !blaze_open(g, p, c)
        || !castable(g, p, c, "hand")
        || !can_pay_spell(g, p, c, BLAZE_COST.0, BLAZE_COST.1, false)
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
    if !blaze_open(g, p, c) || !pay_spell(g, p, c, BLAZE_COST.0, BLAZE_COST.1, false)? {
        return Ok(false);
    }
    blaze_cast(g, p, c, t)?;
    Ok(true)
}

/// a person's Virtue of Courage: which half
fn person_virtue(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if blaze_open(g, p, c) {
        let labels = [
            "cast Virtue of Courage (the enchantment)".to_string(),
            "Embereth Blaze ({1}{R} instant): 2 damage to any target; Virtue can be cast later from exile".to_string(),
        ];
        let prompt = format!("{VIRTUE}: which half?");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        if k == 1 {
            return person_blaze(g, p, c);
        }
    }
    if let Some(why) = legal::check_cast(g, p, c, "hand") {
        return Ok(Some(why));
    }
    crate::human::human::cast(g, p, c, "hand")
}

fn person_blaze(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if !castable(g, p, c, "hand") {
        return Ok(Some("Something on the battlefield stops you casting Embereth Blaze right now.".into()));
    }
    if let Some(why) = mana::card_cost_problem(g, p, c, BLAZE_COST.0, BLAZE_COST.1) {
        return Ok(Some(format!("Can't cast Embereth Blaze. {why}")));
    }
    let tg = choices::damage_targets(g, p, red());
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let prompt = "Embereth Blaze: deal 2 damage to which target?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    mana::pay_card_from_pool(g, p, c, BLAZE_COST.0, BLAZE_COST.1);
    blaze_cast(g, p, c, tg[k])?;
    Ok(None)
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
    if !castable(g, p, c, "hand") || !can_pay_spell(g, p, c, 0, "U", false) {
        return Ok(vec![]);
    }
    let act = Some(Action::Plan { f: twisted_go, arg: c.0 as i64 });
    Ok(vec![Opt { utility, label: "Twisted Image".into(), act }])
}

fn twisted_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some((t, _)) = twisted_pick(g, p) else { return Ok(false) };
    if !g.player(p).hand.contains(&c) || !pay_spell(g, p, c, 0, "U", false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() })
}

// ------------------------------------------------------------------ Invert // Invent
pub const INVERT: &str = "Invert // Invent";
const INVENT_COST: (u32, &str) = (4, "UR");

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
        let pl = g.player_mut(p);
        let Some(at) = pl.library.iter().position(|&x| x == c) else { continue };
        pl.library.remove(at);
        pl.hand.push(c);
        pl.seen.insert(c);
        pl.stat("tutored", 1);
        crate::glog!(g, "    Invent finds {}", cname(g, c));
    }
    choices::shuffle_library(g, p);
    Ok(())
}

fn split_options(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let mut out = vec![];
    if !castable(g, p, c, "hand") {
        return Ok(out);
    }
    let kills = switch_kills(g, p, blue_red());
    if !kills.is_empty() && (can_pay_spell(g, p, c, 0, "U", false) || can_pay_spell(g, p, c, 0, "R", false)) {
        let utility = 2.0 + kills.iter().take(2).map(|&m| pval(g, m)).sum::<f64>() / 2.0;
        let act = Some(Action::Plan { f: invert_go, arg: c.0 as i64 });
        out.push(Opt { utility, label: "Invert".into(), act });
    }
    if can_pay_spell(g, p, c, INVENT_COST.0, INVENT_COST.1, false) {
        let act = Some(Action::Plan { f: invent_go, arg: c.0 as i64 });
        out.push(Opt { utility: 3.0, label: "Invent".into(), act });
    }
    Ok(out)
}

fn invert_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let perms: Vec<PermId> = switch_kills(g, p, blue_red()).into_iter().take(2).collect();
    // {U/R}: blue, else red
    if perms.is_empty()
        || !g.player(p).hand.contains(&c)
        || !(pay_spell(g, p, c, 0, "U", false)? || pay_spell(g, p, c, 0, "R", false)?)
    {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { perms, ..Ctx::default() })
}

fn invent_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !pay_spell(g, p, c, INVENT_COST.0, INVENT_COST.1, false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { mode: Some("invent"), ..Ctx::default() })
}

fn person_split(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if !castable(g, p, c, "hand") {
        return Ok(Some("Something on the battlefield stops you casting that right now.".into()));
    }
    let halves = [
        "Invert ({U/R}): switch the power and toughness of up to two creatures".to_string(),
        "Invent ({4}{U}{R}): search for an instant and/or a sorcery".to_string(),
    ];
    let prompt = format!("{INVERT}: which half?");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &halves, Some("cancel"), None)? else { return Ok(None) };
    if k == 1 {
        if let Some(why) = mana::card_cost_problem(g, p, c, INVENT_COST.0, INVENT_COST.1) {
            return Ok(Some(format!("Can't cast Invent. {why}")));
        }
        mana::pay_card_from_pool(g, p, c, INVENT_COST.0, INVENT_COST.1);
        cast_card(g, p, c, "hand", Ctx { mode: Some("invent"), ..Ctx::default() })?;
    } else {
        let pip = if mana::card_cost_problem(g, p, c, 0, "U").is_none() { "U" } else { "R" };
        if let Some(why) = mana::card_cost_problem(g, p, c, 0, pip) {
            return Ok(Some(format!("Can't cast Invert. {why}")));
        }
        let mut perms: Vec<PermId> = vec![];
        for i in 1..=2 {
            let left: Vec<PermId> =
                creature_targets(g, p, blue_red()).into_iter().filter(|m| !perms.contains(m)).collect();
            if left.is_empty() {
                break;
            }
            let mut labels: Vec<String> = left.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
            labels.push("no more targets".into());
            let prompt = format!("Invert: target {i} of up to two creatures?");
            let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else {
                return Ok(None);
            };
            let Some(&m) = left.get(k) else { break };
            perms.push(m);
        }
        mana::pay_card_from_pool(g, p, c, 0, pip);
        cast_card(g, p, c, "hand", Ctx { perms, ..Ctx::default() })?;
    }
    check_state(g)?;
    Ok(None)
}

/// cards whose every AI cast is one of this module's own options (never the generic cast)
pub fn ai_own_options(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), "Twisted Image" | INVERT) || vivi_spells::ai_own_options(g, c)
}

// ================================================================== a person's casting
/// does a person cast c through this module's own questions (`person_hand`)
pub fn has_person_hand(g: &Game, c: CardId) -> bool {
    matches!(cname(g, c), VIRTUE | INVERT) || vivi_spells::has_person_hand(g, c)
}

/// a person casts c from hand, when this module asks its questions (None: not one of its cards)
pub fn person_hand(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Why>> {
    Ok(match cname(g, c) {
        VIRTUE => Some(person_virtue(g, p, c)?),
        INVERT => Some(person_split(g, p, c)?),
        _ => vivi_spells::person_hand(g, p, c)?,
    })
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
