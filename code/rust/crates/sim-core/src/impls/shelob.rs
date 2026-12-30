//! Shelob's damage history and copiable Food exception.
use crate::cards::{CardDb, Types};
use crate::engine::{chars, life, mana, stack, values, zones};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry};
use crate::ids::{PermId, PlayerId};
use crate::state::{CopyExc, DataKey, Game, Val};
use crate::sym::Sym;
const NAME: &str = "Shelob, Child of Ungoliant";

/// Record the Spider's controller at the damage event, even before a Shelob enters.
pub fn damaged(g: &mut Game, source: Option<PermId>, victim: PermId, dealt: i32) {
    let Some(source) = source.filter(|&s| dealt > 0 && chars::has_subtype(g, s, "spider")) else { return };
    if !g.is_creature(victim) {
        return;
    }
    let p = g.perm(source).owner;
    let st = g.turn_stamp();
    let mut who = match g.perm(victim).data.get(DataKey::SpiderDamage) {
        Some(Val::List(v)) if v.first() == Some(&Val::Stamp(st)) => v.clone(),
        _ => vec![Val::Stamp(st)],
    };
    if !who.contains(&Val::Player(p)) {
        who.push(Val::Player(p));
    }
    g.perm_mut(victim).data.set(DataKey::SpiderDamage, Val::List(who));
}

fn dies(g: &mut Game, src: PermId, m: PermId, _how: Sym) -> Res {
    let p = crate::engine::hooks::trigger_controller(g, src);
    let marked = matches!(g.perm(m).data.get(DataKey::SpiderDamage),Some(Val::List(v)) if v.first()==Some(&Val::Stamp(g.turn_stamp())) && v.contains(&Val::Player(p)));
    if m == src || !g.is_creature(m) || !marked {
        return Ok(());
    }
    if stack::trigger_window(g, p, Some(src), "create a Food copy of the creature", Some(4.0))? {
        zones::token_copy_with(
            g,
            p,
            m,
            &[],
            CopyExc { only_types: Some(Types::ARTIFACT), only_subtype: Some("food"), food: true, ..Default::default() },
        )?;
    }
    Ok(())
}

pub fn grants(g: &Game, m: PermId) -> u32 {
    if !g.is_creature(m) || !chars::has_subtype(g, m, "spider") {
        return 0;
    }
    let p = g.perm(m).owner;
    g.player(p)
        .perms
        .iter()
        .filter(|&&s| {
            s != m
                && !g.perm(s).phased
                && !g.perm(s).neutered
                && g.perm(s).ability_cd().is_some_and(|c| &*g.db.get(c).name == NAME)
                && !crate::engine::remade::shadowed(g, m, s)
        })
        .count() as u32
}

pub fn food_ready(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf
        && x.owner == p
        && !x.phased
        && !x.neutered
        && x.exc.food
        && !x.tapped
        && !crate::engine::combat::tap_sick(g, m)
}

pub fn eat(g: &mut Game, p: PlayerId, m: PermId) -> Res<bool> {
    if !food_ready(g, p, m) {
        return Ok(false);
    }
    let cost = super::t45_urza_yawgmoth::act_cost(g, p, m, 2, 0);
    if !mana::can_pay(g, p, cost, "", false) || !mana::pay(g, p, cost, "", false)? {
        return Ok(false);
    }
    g.perm_mut(m).tapped = true;
    // Sacrifice is a cost; a response cannot save the token or refund the mana.
    zones::die(g, m, "sac")?;
    if stack::ability_window(g, p, Some(m), "Food: gain 3 life", Some(2.0), None)? {
        life::gain(g, p, 3)?;
    }
    Ok(true)
}

pub fn food_options(g: &Game, p: PlayerId) -> Vec<Opt> {
    if g.player(p).life >= 30 {
        return vec![];
    }
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            food_ready(g, p, m)
                && values::pval(g, m) <= 3.0
                && mana::can_pay(g, p, super::t45_urza_yawgmoth::act_cost(g, p, m, 2, 0), "", false)
        })
        .map(|m| Opt {
            utility: 1.0,
            label: format!("{} (Food): gain 3 life", g.perm(m).name),
            act: Some(Action::Plan { f: food_go, arg: m.0 as i64 }),
        })
        .collect()
}
fn food_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    eat(g, p, PermId(arg as u32))
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, NAME)?.dies = Some(dies);
    Ok(())
}
