//! Practice mode: protection spells the AI plays through its own code (`ai::pool`, `zones::cast_teferis_protection`,
//! `mine::veyran_protect_swat`) and that did nothing when a person cast them (found by `tests/practice_counter_probe.rs`,
//! 2026-11-04):
//! - **Not of This World** ({7}: counter target spell or ability that targets a permanent you control; it costs {7}
//!   less if it targets a spell that targets a creature you control with power 7 or greater): cast as a counterspell
//!   at the stack item the person picks.
//! - **Deflecting Swat** ({2}{R}, free while you control a commander: you may choose new targets for target spell or
//!   ability): the person picks the spell and its new target; the spell then resolves at it.
//! - **Teferi's Protection**: resolves with the engine's own effect (`zones::teferis_protection`).

use super::{choices, mana};
use crate::engine::{self, stack};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

pub const NOTW: &str = "Not of This World";
pub const SWAT: &str = "Deflecting Swat";

fn cname(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

/// q controls permanent m (on the battlefield)
fn mine(g: &Game, q: PlayerId, m: PermId) -> bool {
    g.player(q).perms.contains(&m) || g.player(q).lands.contains(&m)
}

/// the stack items with a permanent target: (item id, its card, the target)
fn targeted(g: &Game) -> Vec<(u32, CardId, PermId)> {
    g.stack
        .iter()
        .rev()
        .filter(|it| !it.countered)
        .filter_map(|it| Some((it.id, it.card?, it.ctx.target?)))
        .filter(|&(_, _, t)| g.perm(t).on_bf)
        .collect()
}

/// the stack items with a target (a permanent, a player, a card, a spell): (item id, its card)
pub(super) fn swat_items(g: &Game) -> Vec<(u32, CardId)> {
    g.stack
        .iter()
        .rev()
        .filter(|it| !it.countered && !super::redirect::old_targets(&it.ctx).is_empty())
        .filter_map(|it| Some((it.id, it.card?)))
        .collect()
}

fn pick_item(g: &Game, q: PlayerId, what: &str, items: &[(u32, CardId, PermId)]) -> Res<Option<usize>> {
    if items.len() == 1 {
        return Ok(Some(0));
    }
    let labels: Vec<String> =
        items.iter().map(|&(_, c, t)| format!("{} (targeting {})", cname(g, c), g.perm(t).name)).collect();
    choices::choose(g, q, "target", &format!("{what}: which spell or ability?"), &labels, Some("cancel"), None)
}

/// the stack items that target a permanent q controls
pub(super) fn notw_items(g: &Game, q: PlayerId) -> Vec<(u32, CardId, PermId)> {
    targeted(g).into_iter().filter(|&(_, _, t)| mine(g, q, t)).collect()
}

/// Not of This World's generic cost against the item `id` aimed at q's permanent t
pub(super) fn notw_cost(g: &Game, id: u32, t: PermId) -> u32 {
    // {7} less against a spell (not an ability) aimed at a creature of yours with power 7 or more
    let is_spell = g.stack.iter().any(|x| x.id == id && x.kind == crate::state::StackKind::Spell);
    if is_spell && g.is_creature(t) && engine::values::epow(g, t) >= 7 { 0 } else { 7 }
}

/// Not of This World, cast by q in response: None, or why not
pub fn not_of_this_world(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let items = notw_items(g, q);
    if items.is_empty() {
        return Ok(Some(format!(
            "{NOTW} counters a spell or ability that targets a permanent you control: there is none."
        )));
    }
    let Some(k) = pick_item(g, q, NOTW, &items)? else { return Ok(Some("Cancelled.".into())) };
    let (id, _, t) = items[k];
    let cost = notw_cost(g, id, t);
    let (gn, pips) = engine::mana::named_cost(g, q, c, cost, "").parts(); // with every increase and reduction
    if let Some(why) = mana::card_cost_problem(g, q, c, gn, &pips) {
        return Ok(Some(format!("Can't cast {NOTW}. {why}")));
    }
    if let Some(why) = mana::pay_card_from_pool(g, q, c, gn, &pips) {
        return Ok(Some(format!("Can't cast {NOTW}. {why}")));
    }
    let mark = g.trig_queue.len();
    if !stack::cast_counter_spell_paid(g, q, c, id, &[], None, None, mark)? {
        return Ok(Some(format!("{NOTW} couldn't be cast.")));
    }
    Ok(None)
}

/// Deflecting Swat, cast by q in response: None, or why not
pub fn deflecting_swat(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let items = swat_items(g);
    if items.is_empty() {
        return Ok(Some(format!("{SWAT} changes the target of a spell or ability on the stack: there is none.")));
    }
    let mut k = 0;
    if items.len() > 1 {
        let labels: Vec<String> =
            items.iter().map(|&(id, s)| format!("{}{}", cname(g, s), super::redirect::aimed_text(g, q, id))).collect();
        let prompt = format!("{SWAT}: which spell or ability?");
        let Some(i) = choices::choose(g, q, "target", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Some("Cancelled.".into()));
        };
        k = i;
    }
    let (id, spell) = items[k];
    // the new target: one the spell could have targeted (as its caster cast it, a mode of a modal card included), other
    // than those it has
    // (a spell with several targets: each is kept or changed once Swat resolves, none has to be)
    let many = super::redirect::many_targets(g, q, id);
    let news = super::redirect::new_targets(g, q, id, None);
    if !many.unwrap_or(!news.is_empty()) {
        return Ok(Some(format!("{} has no other legal target.", cname(g, spell))));
    }
    if !engine::cast::castable(g, q, c, "hand") {
        return Ok(Some("Something on the battlefield stops you casting that right now.".into()));
    }
    let free = engine::values::commander_out(g, q);
    let cost = match free {
        true => engine::mana::cost_of_free(g, q, c),
        false => engine::mana::named_cost(g, q, c, 2, "R"),
    };
    if let Some(why) = mana::card_cost_problem(g, q, c, cost.generic(), cost.pips()) {
        return Ok(Some(format!("Can't cast {SWAT}. {why}")));
    }
    let mut new = None;
    if many.is_none() {
        let labels: Vec<String> = news.iter().map(|n| n.0.clone()).collect();
        let prompt = format!("{SWAT}: choose a new target for {}", cname(g, spell));
        let Some(j) = choices::choose(g, q, "target", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Some("Cancelled.".into()));
        };
        new = Some(news[j].clone());
    }
    if let Some(why) = mana::pay_card_from_pool(g, q, c, cost.generic(), cost.pips()) {
        return Ok(Some(format!("Can't cast {SWAT}. {why}")));
    }
    let pl = g.player_mut(q);
    let i = pl.hand.iter().position(|&x| x == c).unwrap();
    pl.hand.remove(i);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts {SWAT} at {}", g.player(q).name, cname(g, spell));
    let Some((who, _)) = stack::cast_window(g, q, c, "hand", crate::state::Ctx::default(), 4.0, vec![])? else {
        return Ok(None);
    };
    g.player_mut(q).gy.push(c);
    if g.stack.iter().any(|x| x.id == id && !x.countered) {
        if who == q {
            // (the old target wherever the spell records it)
            let mut chosen = None;
            if let Some((label, new)) = new {
                super::redirect::retarget(g, id, new);
                crate::glog!(g, "    {} now targets {label}", cname(g, spell));
                // "new targets": its others may be changed too
                let item = g.stack.iter().find(|x| x.id == id);
                chosen = item.and_then(|x| super::redirect::old_targets(&x.ctx).first().copied());
            }
            super::redirect::choose_new_targets(g, q, id, SWAT, chosen)?;
        } else {
            super::redirect::retarget_by(g, who, id)?; // (taken: the new target is its new controller's choice)
        }
    }
    Ok(None)
}
