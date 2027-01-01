//! Hall of Echoes: a temporary copy of your creature, preserving the land's physical identity.
use crate::cards::{CardDb, Colors};
use crate::engine::mana::can_pay_price;
use crate::engine::{
    cast::castable,
    mana::{can_pay, cost_of, pay},
    stack::ability_window,
    values::{epow, untargetable_by_its_controller},
    zones::max_by,
};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry};
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game};

pub const HALL: &str = "Hall of Echoes";
/// Tokens without a card cannot be copied by this model. Animations and counters are not copiable values.
pub fn targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && x.owner == p
                && g.is_creature(m)
                && !untargetable_by_its_controller(g, m, Colors::NONE)
                && x.cd.is_some_and(|c| {
                    let d = g.db.get(c);
                    d.creature && !d.land && d.tgh > 0
                })
        })
        .collect()
}

pub fn hall_become(g: &mut Game, p: PlayerId, l: PermId, t: PermId) -> bool {
    if !g.player(p).lands.contains(&l) || !g.perm(l).on_bf || g.perm(l).phased || !targets(g, p).contains(&t) {
        return false;
    }
    let cd = g.perm(t).cd.unwrap();
    let stamp = g.turn_stamp();
    g.player_mut(p).flag_turn.insert("hall_no_legend", stamp); // before set_face registers the copied hooks
    super::t6_green2::land_becomes_copy(g, p, l, cd, DataKey::HallCopy)
}

/// Preserve the untapped Hall when other mana pays; restore its state even when payment is interrupted.
fn pay_besides(g: &mut Game, p: PlayerId, l: PermId) -> Res<bool> {
    let was = g.perm(l).tapped;
    g.perm_mut(l).tapped = true;
    let besides = can_pay(g, p, 5, "", false);
    g.perm_mut(l).tapped = was || besides;
    let result = pay(g, p, 5, "", false).map(crate::engine::cost::Paid::ok);
    if besides {
        g.perm_mut(l).tapped = was;
    }
    result
}

pub fn activate(g: &mut Game, p: PlayerId, l: PermId, t: PermId) -> Res<bool> {
    if !g.player(p).lands.contains(&l)
        || !g.perm(l).on_bf
        || g.perm(l).phased
        || g.perm(l).neutered
        || !targets(g, p).contains(&t)
        || crate::engine::mana::moon_land(g, l)
        || super::t6_stax::needle_stops(g, HALL)
        || !can_pay(g, p, 5, "", false)
    {
        return Ok(false);
    }
    if !pay_besides(g, p, l)? {
        return Ok(false);
    }
    if ability_window(g, p, Some(l), "Hall of Echoes becomes a creature copy", Some(3.0), None)? {
        hall_become(g, p, l, t);
    }
    Ok(true)
}
fn go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    activate(g, p, PermId((arg >> 32) as u32), PermId(arg as u32))
}

fn options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false)
        || g.active != Some(p)
        || !g.player(p).lands.contains(&l)
        || !g.perm(l).on_bf
        || g.perm(l).phased
        || g.perm(l).neutered
        || g.perm(l).tapped
        || g.perm(l).sick
        || (g.player(p).land_turn == g.player(p).turns as i32 && g.player(p).lands.last() == Some(&l))
    {
        return Ok(vec![]);
    }
    let candidates: Vec<_> = targets(g, p)
        .into_iter()
        .filter(|&m| {
            let evasive = crate::dsl::has_kw(g, m, "flying") || crate::dsl::has_kw(g, m, "trample");
            super::lands::open_attack(g, p, epow(g, m), evasive)
        })
        .collect();
    let Some(t) = max_by(&candidates, |m| super::t6_copies::copy_value(g, p, m) + epow(g, m).max(0) as f64 * 0.3)
    else {
        return Ok(vec![]);
    };
    // Check the real payment on a private copy: Karn's artifact-only mana is spent first. The Hall stops making mana.
    let mut after = crate::ai::search::clone(g);
    if !can_pay(&after, p, 5, "", false) || !pay_besides(&mut after, p, l)? {
        return Ok(vec![]);
    }
    if after.perm(l).tapped {
        return Ok(vec![]);
    }
    after.perm_mut(l).tapped = true;
    let mut spells = g.player(p).hand.clone();
    if g.player(p).cmd_in_zone {
        spells.push(g.player(p).cmd);
    }
    if spells.into_iter().any(|c| {
        let d = g.db.get(c);
        let zone = if g.player(p).hand.contains(&c) { "hand" } else { "cmd" };
        let n_cost = cost_of(g, p, c);
        let next_n_cost = cost_of(&after, p, c);
        !d.land
            && castable(g, p, c, zone)
            && can_pay_price(g, p, c, n_cost.generic(), n_cost.pips(), false)
            && !can_pay_price(&after, p, c, next_n_cost.generic(), next_n_cost.pips(), false)
    }) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0 + 0.25 * super::t6_copies::copy_value(g, p, t) + 0.15 * epow(g, t).max(0) as f64,
        label: format!("Hall of Echoes becomes {}", g.perm(t).name),
        act: Some(Action::Plan { f: go, arg: ((l.0 as i64) << 32) | t.0 as i64 }),
    }])
}
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, HALL)?.land_options = Some(options);
    Ok(())
}
