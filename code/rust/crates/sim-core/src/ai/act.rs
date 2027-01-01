//! Making an AI play (Python calls the option's closure). Each `Action` is data, so the look-ahead can find the same
//! play again in a copy of the game and make it there.

use super::brain;
use crate::engine::cast::cast_card;
use crate::engine::mana::{can_pay, can_pay_price, pay, pay_price};
use crate::engine::zones::draw;
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Sacrificed};
use crate::ids::{CardId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::intern;
use crate::tag::Tag;

/// make play `a` for p: true if it did anything
pub fn perform(g: &mut Game, p: PlayerId, a: &Action) -> Res<bool> {
    // a play that casts what a lock forbids, or that would end with p dead, is not made: asked here, before card code
    // pays or moves anything
    if super::guards::locked_as_made(g, p, a) || super::guards::kills_as_made(g, p, a) {
        return Ok(false);
    }
    let done = perform_one(g, p, a)?;
    // state-based actions before anything more is done (CR 704.3): a player with no life or ten poison has lost
    if done && crate::engine::life::someone_is_losing(g) {
        crate::engine::life::check_state(g)?;
    }
    Ok(done)
}

fn perform_one(g: &mut Game, p: PlayerId, a: &Action) -> Res<bool> {
    match a {
        Action::Cast { card, zone } => brain::do_cast(g, p, *card, *zone),
        Action::Removal { card, targets, kick, kind } => brain::cast_removal(g, p, *card, targets, *kick, *kind),
        Action::Wipe { card, victim } => brain::cast_wipe(g, p, *card, *victim),
        Action::Face { card, q, kick } => face(g, p, *card, *q, *kick),
        Action::Crackle { card, x } => crackle(g, p, *card, *x),
        Action::Clue => clue(g, p),
        Action::Plan { f, arg } | Action::Use { f, arg, .. } => f(g, p, *arg),
        Action::Ability { src, f, arg } => crate::engine::mana::for_ability(g, *src, |g| {
            crate::impls::noncombat_damage::dealing(g, Some(*src), |g| f(g, *src, p, *arg))
        }),
        Action::Dsl { src, idx } => crate::dsl::activate(g, p, *src, *idx),
        Action::Loyalty { src, idx } => crate::dsl::use_loyalty(g, p, *src, *idx),
        Action::Equip { src, target, n } => {
            crate::engine::mana::for_ability(g, *src, |g| crate::dsl::equip(g, p, *src, *target, *n))
        }
    }
}

/// burn at q's face (kicked: 2 more damage)
fn face(g: &mut Game, p: PlayerId, c: CardId, q: crate::ids::PlayerId, kick: u32) -> Res<bool> {
    let d = g.db.get(c);
    let (gn, pips) = crate::engine::cast::price_with(g, p, c, kick, "").parts();
    if !g.player(p).hand.contains(&c) || !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    let mut ctx = Ctx { face: Some(q), ..Ctx::default() };
    if kick > 0 {
        let r = d.tags.str(Tag::Rem).unwrap_or("dmg0");
        ctx.rem_kind = Some(intern(&format!("dmg{}", r[3..].parse::<i32>().unwrap_or(0) + 2)));
    }
    if crate::ai::guards::kills_caster(g, p, c, |h| face(h, p, c, q, kick)) {
        return Ok(false);
    }
    if !pay_price(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    g.cleared = Some(c);
    cast_card(g, p, c, "hand", ctx)?;
    Ok(true)
}

/// Crackle with Power for X
fn crackle(g: &mut Game, p: PlayerId, c: CardId, x: u32) -> Res<bool> {
    if !g.player(p).hand.contains(&c)
        || (g.cast_checks() && !crate::engine::cast::castable(g, p, c, "hand"))
        || !brain::pay_x(g, p, c, x as i32, 3, false)?
    {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { x: x as i32, ..Ctx::default() })?;
    Ok(true)
}

/// {2}, sacrifice a Clue: draw a card
fn clue(g: &mut Game, p: PlayerId) -> Res<bool> {
    let cost = crate::impls::t45_urza_yawgmoth::clue_cost(g, p); // --- Tiers 4/5 (urza-yawgmoth): Forensic Gadgeteer
    if g.player(p).clues == 0 || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    if !pay(g, p, cost, "", false)?.ok() {
        return Ok(false);
    }
    g.player_mut(p).clues -= 1;
    draw(g, p, 1, false)?;
    if !g.hooks.is_empty() {
        crate::engine::hooks::fire_trigger(
            g,
            Event::Sacrifice,
            Call::Sacrifice { p, what: Sacrificed::Token("Clue") },
        )?;
    }
    Ok(true)
}
