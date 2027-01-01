//! Engine audit, the cards several of JD's decks share: Mondrak's ability, Ojer Taq's return as the Temple of
//! Civilization, Rocket Launcher and Dramatic Reversal. (The token doublers themselves are in `engine::repl`, Skullclamp
//! in `engine::zones` and `ai::pool`, the drain loop in `t4.rs`, Isochron Scepter in `t4.rs`.)

use crate::cards::{CardDb, Colors, Types};
use crate::engine::life::{check_state, lose_life_dealt, removal_damage};
use crate::engine::mana::{can_pay, can_pay_phyrexian, pay, pay_phyrexian};
use crate::engine::stack::{ability_run_w, ability_window, trigger_window};
use crate::engine::values::{etgh, indestructible, pval, stopped};
use crate::engine::ward::{Fodder, sac_fodder, sacrifice_all, token_worth};
use crate::engine::zones::{die, sac_worth};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::human::{Target, choices, is_human};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::model_gaps_a4::{Tgt, ping};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};

const MONDRAK: &str = "Mondrak, Glory Dominus";
const OJER_TAQ: &str = "Ojer Taq, Deepest Foundation // Temple of Civilization";
const LAUNCHER: &str = "Rocket Launcher";

fn name_of(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &*g.db.get(c).name)
}

/// p can activate m's abilities: it is theirs, on the battlefield, and nothing stops them
fn usable(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.neutered && x.owner == p && !crate::cardcode::ability_locked(g, m, p)
}

// ------------------------------------------------------------------ Mondrak, Glory Dominus
/// what can be sacrificed to Mondrak: other artifacts and creatures, and each Treasure, Food, Clue and Blood token
fn mondrak_fodder(g: &Game, p: PlayerId, m: PermId) -> Vec<Fodder> {
    let mut out = sac_fodder(g, p);
    out.retain(|&f| match f {
        Fodder::Token(_) => true,
        Fodder::Perm(x) => x != m && (g.is_creature(x) || crate::engine::chars::card_types(g, x).has(Types::ARTIFACT)),
    });
    out
}

/// what the AI loses with f
fn lost(g: &Game, f: Fodder) -> f64 {
    match f {
        Fodder::Token(k) => token_worth(k),
        Fodder::Perm(x) => sac_worth(g, x),
    }
}

/// the two things the AI would give up for the counter: cheap ones only, and a Treasure only when it has several
fn mondrak_spare(g: &Game, p: PlayerId, m: PermId) -> Option<Vec<Fodder>> {
    let treasures = g.player(p).treasures;
    let mut c = mondrak_fodder(g, p, m);
    c.retain(|&f| match f {
        Fodder::Token("Treasure") => treasures > 4,
        Fodder::Token(_) => true,
        Fodder::Perm(x) => sac_worth(g, x) < 2.0 && !g.perm(x).is_cmd,
    });
    c.sort_by(|&a, &b| lost(g, a).total_cmp(&lost(g, b)));
    c.truncate(2);
    (c.len() == 2).then_some(c)
}

fn mondrak_options(g: &mut Game, m: PermId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let human = is_human(g, p);
    if !usable(g, p, m) || !can_pay_phyrexian(g, p, 1, "WW", "W") || mondrak_fodder(g, p, m).len() < 2 {
        return Ok(vec![]);
    }
    if !human && (indestructible(g, m) || mondrak_spare(g, p, m).is_none() || g.player(p).life <= 8) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.5,
        label: "Mondrak ({1}{W/P}{W/P}, sacrifice two others): an indestructible counter".into(),
        act: Some(Action::Plan { f: mondrak_go, arg: m.0 as i64 }),
    }])
}

/// a person picks the two things to sacrifice; None: cancelled
fn mondrak_pick(g: &Game, p: PlayerId, m: PermId) -> Res<Option<Vec<Fodder>>> {
    let mut left = mondrak_fodder(g, p, m);
    let mut out = vec![];
    for i in 1..=2 {
        let labels: Vec<String> = left.iter().map(|&f| crate::engine::ward::fodder_name(g, p, f)).collect();
        let prompt = format!("Mondrak: sacrifice which artifact or creature? ({i} of 2)");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        out.push(left.remove(k));
    }
    Ok(Some(out))
}

fn mondrak_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !usable(g, p, m) || !can_pay_phyrexian(g, p, 1, "WW", "W") {
        return Ok(false);
    }
    let picked = if is_human(g, p) {
        let Some(f) = mondrak_pick(g, p, m)? else { return Ok(true) }; // cancelled: nothing paid
        Some(f)
    } else {
        None
    };
    if pay_phyrexian(g, p, 1, "WW", "W", "Mondrak")?.is_none() {
        return Ok(is_human(g, p)); // (a person who backs out of the payment)
    }
    let Some(f) = picked.or_else(|| mondrak_spare(g, p, m)) else { return Ok(true) };
    sacrifice_all(g, p, f, "to Mondrak")?;
    ability_run_w(g, p, Some(m), None, "an indestructible counter", Some(4.0), None, 0.0, |g, _| {
        if g.perm(m).on_bf {
            g.perm_mut(m).data.set(DataKey::Indestr, Val::Bool(true));
            crate::glog!(g, "    {} gets an indestructible counter", MONDRAK);
        }
        Ok(())
    })?;
    check_state(g)?;
    Ok(true)
}

// ------------------------------------------------------------------ Ojer Taq // Temple of Civilization
fn land_face(g: &Game, m: PermId) -> bool {
    g.perm(m).data.truthy(DataKey::LandFace)
}

/// the Ojer Taq card m is, if it is that card (not a copy of it)
fn ojer_card(g: &Game, m: PermId) -> Option<CardId> {
    let x = g.perm(m);
    x.phys.or(x.cd).filter(|&c| &*g.db.get(c).name == OJER_TAQ)
}

/// Ojer Taq, a commander, is dying: its owner may leave it in the graveyard, where its trigger returns it as the Temple,
/// instead of moving it to the command zone (CR 903.9a: that move comes before the trigger resolves). The AI always does
pub(crate) fn ojer_stays_to_return(g: &Game, m: PermId) -> Res<bool> {
    let x = g.perm(m);
    let o = x.orig;
    let dies_as_ojer =
        !x.token && !x.neutered && !land_face(g, m) && x.cd.is_some_and(|c| &*g.db.get(c).name == OJER_TAQ);
    if !dies_as_ojer || !ojer_card(g, m).is_some_and(|c| g.player(o).is_commander(c)) {
        return Ok(false);
    }
    if !is_human(g, o) {
        return Ok(true);
    }
    choices::yes_no(
        g,
        o,
        "Leave Ojer Taq in the graveyard so it returns as the Temple of Civilization (else: command zone)?",
    )
}

/// when Ojer Taq dies, it returns to the battlefield tapped and transformed under its owner's control
fn ojer_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if m != src || land_face(g, m) || g.perm(m).token {
        return Ok(());
    }
    // "return it": the card that died. A clone of Ojer Taq returns nothing: its own card can't enter transformed
    let Some(cd) = ojer_card(g, m) else { return Ok(()) };
    let o = g.perm(m).orig;
    if !g.player(o).gy.contains(&cd)
        || !trigger_window(g, o, Some(m), "Ojer Taq returns tapped and transformed", Some(3.0))?
        || !crate::impls::partials::remove_card(&mut g.player_mut(o).gy, cd)
    {
        return Ok(()); // exiled or otherwise gone
    }
    let l = g.add_land_entering(o, cd, true);
    g.perm_mut(l).is_cmd = g.perm(m).is_cmd; // the returned card is still the commander
    crate::cardcode::land_etb(g, o, l)?; // marks the land face
    let st = g.turn_stamp();
    g.entered.retain(|e| e.0 == st);
    g.entered.push((st, l)); // summoning sick if it transforms this turn
    crate::glog!(g, "    Ojer Taq returns transformed: Temple of Civilization");
    crate::engine::turn::land_arrives(g, o, l, cd)
}

fn temple_cols(_g: &Game, _p: PlayerId, _l: PermId) -> Colors {
    Colors::from_letters("W")
}

/// the Temple l of p's can be transformed now: a sorcery-speed ability, only after attacking with three creatures
fn temple_ready(g: &Game, p: PlayerId, l: PermId) -> bool {
    let x = g.perm(l);
    let st = g.turn_stamp();
    x.on_bf
        && x.owner == p
        && !x.tapped
        && land_face(g, l)
        && g.player(p).lands.contains(&l)
        && !crate::cardcode::ability_locked(g, l, p)
        && crate::human::legal::sorcery_timing(g, p).is_none()
        && g.player(p).atk_count.0 == Some(st)
        && g.player(p).atk_count.1 >= 3
}

fn temple_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !temple_ready(g, p, l) || !crate::impls::lands::can_pay_without(g, p, l, 2, "W") {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.0,
        label: "Temple of Civilization ({2}{W}, {T}): transform it into Ojer Taq".into(),
        act: Some(Action::Plan { f: temple_transform, arg: l.0 as i64 }),
    }])
}

fn temple_transform(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !temple_ready(g, p, l) || !crate::impls::lands::pay_without(g, p, l, 2, "W")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::impls::t0_captain::became_tapped(g, l);
    ability_run_w(g, p, Some(l), None, "transform Temple of Civilization", None, None, 0.0, |g, _| {
        if g.perm(l).on_bf && land_face(g, l) {
            // the same permanent, now a creature; summoning sick if it came under this control this turn
            let st = g.turn_stamp();
            let new = g.entered.iter().any(|e| e.0 == st && e.1 == l);
            g.player_mut(p).lands.retain(|&x| x != l);
            g.player_mut(p).perms.push(l);
            let x = g.perm_mut(l);
            x.data.set(DataKey::LandFace, Val::Bool(false));
            x.sick = new;
            let live = x.cd.is_some_and(|c| g.registry.get(c).is_some_and(|i| i.live()));
            if live && !g.hooks.contains(&l) {
                g.hooks.push(l);
            }
            g.bf_ver += 1;
            crate::glog!(g, "    the Temple of Civilization transforms into Ojer Taq");
        }
        Ok(())
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Rocket Launcher
/// "Activate only if you've controlled this artifact continuously since the beginning of your most recent turn"
pub fn launcher_ready(g: &Game, p: PlayerId, m: PermId) -> bool {
    usable(g, p, m) && !g.perm(m).sick && name_of(g, m) == LAUNCHER && !stopped(g, LAUNCHER)
}

fn launcher_cost(g: &Game, p: PlayerId) -> u32 {
    crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0) // Forensic Gadgeteer
}

/// the AI's use: an opponent that enough activations now kill (their life, and whose total can change)
fn launcher_kill(g: &Game, p: PlayerId) -> Option<(PlayerId, i32)> {
    let cost = launcher_cost(g, p);
    g.opps(p)
        .filter(|&q| !g.player(q).life_locked && !crate::impls::t0_giada::cant_lose(g, q))
        .filter(|&q| crate::engine::choice::player_legal(g, p, q, &|_, _| true))
        .map(|q| (q, g.player(q).life))
        .filter(|&(_, n)| n > 0 && n <= 1000 && can_pay(g, p, cost.saturating_mul(n as u32), "", false))
        .min_by_key(|&(_, n)| n)
}

/// a creature of an opponent's worth the whole Launcher that 1 damage kills
fn launcher_victim(g: &Game, p: PlayerId, m: PermId) -> Option<PermId> {
    g.opps(p)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&x| {
            g.is_creature(x)
                && etgh(g, x) == 1
                && !indestructible(g, x)
                && pval(g, x) >= 5.0
                && crate::impls::model_gaps_a4::ping_legal(g, p, m, Tgt::Perm(x))
        })
        .max_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)))
}

fn launcher_options(g: &mut Game, m: PermId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    // a person is shown it whatever floats in their pool: paying is checked when they activate it
    let human = is_human(g, p);
    if !launcher_ready(g, p, m) || !human && !can_pay(g, p, launcher_cost(g, p), "", false) {
        return Ok(vec![]);
    }
    let utility = if human {
        1.0
    } else if launcher_kill(g, p).is_some() {
        20.0
    } else if let Some(x) = launcher_victim(g, p, m) {
        pval(g, x) - 3.0
    } else {
        return Ok(vec![]);
    };
    Ok(vec![Opt {
        utility,
        label: "Rocket Launcher ({2}): 1 damage to any target".into(),
        act: Some(Action::Plan { f: launcher_go, arg: m.0 as i64 }),
    }])
}

/// the delayed "destroy it at the beginning of the next end step"
fn launcher_spent(g: &mut Game, m: PermId) {
    g.perm_mut(m).data.set(DataKey::DestroyAtEnd, Val::Bool(true));
}

fn launcher_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !launcher_ready(g, p, m) || !can_pay(g, p, launcher_cost(g, p), "", false) {
        return Ok(false);
    }
    if is_human(g, p) {
        return person_launch(g, p, m);
    }
    if let Some((q, n)) = launcher_kill(g, p) {
        for _ in 0..n {
            if !g.player(q).alive || g.player(q).life <= 0 || !launcher_ready(g, p, m) {
                break;
            }
            let cost = launcher_cost(g, p);
            if !pay(g, p, cost, "", false)?.ok() {
                break;
            }
            launcher_spent(g, m);
            if ability_window(g, p, Some(m), "1 damage", Some(8.0), None)? {
                lose_life_dealt(g, q, 1, Some(p), intern("burn"), Some(true))?;
            }
            check_state(g)?;
        }
    } else if let Some(x) = launcher_victim(g, p, m) {
        let cost = launcher_cost(g, p);
        if !pay(g, p, cost, "", false)?.ok() {
            return Ok(false);
        }
        launcher_spent(g, m);
        let mut x = x;
        let still = move |g: &Game, n: PermId| {
            choices::damage_targets(g, p, crate::engine::values::colors_of(g, m)).contains(&Target::Perm(n))
        };
        if ability_window(g, p, Some(m), "1 damage", Some(5.0), crate::engine::stack::aim(&mut x, still))?
            && g.perm(x).on_bf
        {
            removal_damage(g, p, Some(m), x, 1, None)?;
        }
        check_state(g)?;
    } else {
        return Ok(false);
    }
    Ok(true)
}

fn person_launch(g: &mut Game, p: PlayerId, m: PermId) -> Res<bool> {
    let cands = choices::damage_targets(g, p, crate::engine::values::colors_of(g, m));
    let labels: Vec<String> = cands.iter().map(|&x| crate::human::legal::describe_target(g, p, x)).collect();
    let prompt = "Rocket Launcher: 1 damage to which target?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else { return Ok(true) };
    let t = match cands[k] {
        Target::Player(q) => Tgt::Player(q),
        Target::Perm(x) => Tgt::Perm(x),
    };
    let cost = launcher_cost(g, p);
    if !pay(g, p, cost, "", false)?.ok() {
        return Ok(false);
    }
    launcher_spent(g, m);
    let at = std::cell::Cell::new(if let Tgt::Perm(x) = t { x } else { m });
    let still = move |g: &Game, n: PermId| {
        choices::damage_targets(g, p, crate::engine::values::colors_of(g, m)).contains(&Target::Perm(n))
    };
    let aim = match t {
        Tgt::Perm(_) => crate::engine::stack::aim_cell(&at, still),
        _ => None,
    };
    ability_run_w(g, p, Some(m), None, "1 damage", None, aim, 0.0, |g, _| {
        let t = if let Tgt::Perm(_) = t { Tgt::Perm(at.get()) } else { t };
        ping(g, p, m, t, 1)
    })?;
    check_state(g)?;
    Ok(true)
}

fn launcher_end(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if !g.perm(src).data.truthy(DataKey::DestroyAtEnd) {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "destroy Rocket Launcher", None)? {
        return Ok(());
    }
    g.perm_mut(src).data.remove(DataKey::DestroyAtEnd);
    die(g, src, "destroy")
}

// ------------------------------------------------------------------ Dramatic Reversal
/// "Untap all nonland permanents you control" (a stun counter is removed instead)
fn reversal(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        if !x.on_bf || x.phased || !x.tapped || crate::engine::chars::card_types(g, m).has(Types::LAND) {
            continue;
        }
        let stun = x.data.int(DataKey::Stun);
        if stun > 0 {
            g.perm_mut(m).data.set(DataKey::Stun, Val::Int(stun - 1));
        } else {
            g.perm_mut(m).tapped = false;
        }
    }
    g.player_mut(p).tapped_treasures = 0;
    Ok("gy")
}

// ------------------------------------------------------------------ Academy Rector and Final Parting
fn rector_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if src != m || g.perm(m).neutered || g.perm(m).token {
        return Ok(());
    }
    let p = crate::engine::hooks::trigger_controller(g, src);
    if !trigger_window(g, p, Some(src), "you may exile it and search for an enchantment", Some(5.0))? {
        return Ok(());
    }
    let Some(c) = g.perm(m).phys.or(g.perm(m).cd) else { return Ok(()) };
    let o = g.perm(m).orig;
    if !g.player(o).gy.contains(&c)
        || (is_human(g, p) && !choices::yes_no(g, p, "Academy Rector: exile it to search for an enchantment?")?)
    {
        return Ok(());
    }
    let at = g.player(o).gy.iter().position(|&x| x == c).unwrap();
    g.player_mut(o).gy.remove(at);
    g.player_mut(o).exile.push(c);
    let pred = |g: &Game, c: CardId| g.db.get(c).types.has(Types::ENCHANTMENT);
    let picked = if is_human(g, p) {
        choices::search(g, p, &pred, 1, "Academy Rector: search for an enchantment", true)?.first().copied()
    } else {
        let candidates: Vec<_> = crate::engine::zones::searchable(g, p).into_iter().filter(|&c| pred(g, c)).collect();
        if crate::engine::zones::agent_search(g, p, &candidates, 1, "search for an enchantment card", false)? {
            return Ok(()); // Opposition Agent
        }
        let picked = crate::engine::zones::max_by(&candidates, |c| crate::engine::tutors::card_worth(g, p, c, false));
        let picked = picked.filter(|&c| crate::engine::zones::take_found(g, p, c));
        crate::engine::tutors::shuffle_library(g, p);
        picked
    };
    if let Some(c) = picked {
        crate::engine::zones::enter(g, p, c, Default::default())?;
    }
    Ok(())
}
fn final_parting(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let found = if is_human(g, p) {
        choices::search_cards(
            g,
            p,
            &|_, _| true,
            2,
            "Final Parting: first card to hand, second to graveyard",
            false,
            false,
        )?
    } else {
        let mut seen = crate::engine::zones::searchable(g, p);
        // (two cards of no named quality: both are found, CR 701.19b)
        if crate::engine::zones::agent_search(g, p, &seen, 2, "search for two cards", true)? {
            return Ok("gy"); // Opposition Agent
        }
        let mut found = vec![];
        for _ in 0..2 {
            let Some(c) = crate::engine::zones::max_by(&seen, |c| crate::engine::tutors::card_worth(g, p, c, false))
            else {
                break;
            };
            seen.remove(seen.iter().position(|&x| x == c).unwrap());
            if crate::engine::zones::take_found(g, p, c) {
                found.push(c);
            }
        }
        crate::engine::tutors::shuffle_library(g, p);
        found
    };
    if let Some(&c) = found.first() {
        g.player_mut(p).hand.push(c);
    }
    if let Some(&c) = found.get(1) {
        let arrived = crate::engine::zones::surveil_bin(g, p, &[c]);
        crate::engine::zones::heard_in_gy(g, p, arrived)?;
    }
    Ok("gy")
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Academy Rector")?.self_dies = Some(rector_dies);
    r.card(db, "Final Parting")?.resolve = Some(final_parting);
    r.card(db, MONDRAK)?.options = Some(mondrak_options);
    let c = r.card(db, OJER_TAQ)?;
    c.self_dies = Some(ojer_dies);
    c.land_cols = Some(temple_cols);
    c.land_options = Some(temple_options);
    let c = r.card(db, LAUNCHER)?;
    c.options = Some(launcher_options);
    c.end_step = Some(launcher_end);
    r.card(db, "Dramatic Reversal")?.resolve = Some(reversal);
    Ok(())
}
