//! Tier 6 combo shortcuts for JD's Godo, Bandit Warlord deck (documents/audit/t6/godo-bandit-warlord/SPEC.md, win lines 1, 2, 3,
//! 5 and 6), as `combos::Combo`s with declared steps (`combos::Step`): each step has the answer window that fits it,
//! and an answered step stops the combo (Godo stays out; the AI may try another line later).
//!
//! The Godo lines share their shape: cast Godo (a spell: counter window), his enter trigger fetches an Equipment
//! (the real engine runs it, with the real ability-answer path, `Engine` step), the Helm gets attached (by Hammer of
//! Nazahn's trigger, a Brass Squire / Magnetic Theft / {5} equip step), then Helm's beginning-of-combat trigger (a
//! `Trigger` step) and the permanents Godo and Helm (a `Permanent` step: instant-speed removal or bounce). Once the
//! last answerable step passes, the loop (a hasty token Godo each combat, each first attack adding a combat) is not
//! played out: the player wins, as for every other combo. Speed: the real loop would run hundreds of combats.
//!
//! Lines: (a) Hammer out / Brass Squire / Magnetic Theft / {5} equip; (b) Peter Parker's Camera copies Godo's enter
//! trigger (the copy fetches Hammer, the original Helm); (c) Hammer first, then a Godo copy whose enter trigger
//! fetches Helm: a copy spell (Twinflame, Molten Duplication, Heat Shimmer, Electroduplicate), Cursed Mirror or
//! Sculpting Steel as the Mirror, or Jaxis; (d) Dualcaster Mage + a copy spell (infinite hasty bodies, no commander
//! needed). Left out: Goblin Welder + Goblin Engineer (line 4), a rebuild with Godo already out (line 5's second
//! half), Basalt Monolith + a copied Kinnan (line 8).

use super::combos::{
    Combo, Ready, Step, StepKind, casts_in_a_row, done, no_keys, no_src, spell_bill, stopped_once_out,
};
use super::line_check::{self as check, Takes, TakesFn};
use super::t6_godo::{godo_fetch, godo_wants};
use crate::engine::cast::castable;
use crate::engine::life::check_state;
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay_price};
use crate::engine::reserve::Later;
use crate::engine::stack::camera_ready;
use crate::engine::stack::cast_window;
use crate::engine::zones::{Enter, enter, enter_token_copy};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};

pub(crate) const GODO: &str = "Godo, Bandit Warlord";
pub(crate) const HELM: &str = "Helm of the Host";
pub(crate) const HAMMER: &str = "Hammer of Nazahn";
pub(crate) const SQUIRE: &str = "Brass Squire";
pub(crate) const THEFT: &str = "Magnetic Theft";
pub(crate) const CAMERA: &str = "Peter Parker's Camera";
pub(crate) const DUALCASTER: &str = "Dualcaster Mage";
pub(crate) const MIRROR: &str = "Cursed Mirror";
pub(crate) const STEEL: &str = "Sculpting Steel";
pub(crate) const JAXIS: &str = "Jaxis, the Troublemaker";
/// the copy spells that make a token copy of a creature
pub(crate) const TOKEN_COPIERS: &[&str] = &["Twinflame", "Molten Duplication", "Heat Shimmer", "Electroduplicate"];

// ------------------------------------------------------------------ helpers
pub(crate) fn nm(g: &Game, m: PermId) -> &str {
    &g.perm(m).name
}

pub(crate) fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

pub(crate) use super::line_check::live;

pub(crate) use super::line_check::bf;

/// the last permanent of this name (the newest: a copy that just entered)
pub(crate) fn bf_last(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().rev().copied().find(|&m| live(g, m) && nm(g, m) == name)
}

pub(crate) fn in_hand(g: &Game, p: PlayerId, name: &str) -> Option<CardId> {
    g.player(p).hand.iter().copied().find(|&c| cname(g, c) == name)
}

pub(crate) fn in_lib(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).library.iter().any(|&c| cname(g, c) == name)
}

/// Godo's card: in the command zone, or in hand (Command Beacon)
pub(crate) fn godo_card(g: &Game, p: PlayerId) -> Option<CardId> {
    let pl = g.player(p);
    pl.cmds_in_zone().chain(pl.hand.iter().copied()).find(|&c| cname(g, c) == GODO)
}

/// the mana of a cost (generic, symbols): for the sums `affordable` asks about, never paid from
pub(crate) type Mana = (u32, String);

pub(crate) fn cost(g: &Game, p: PlayerId, c: CardId) -> Mana {
    let price = cost_of(g, p, c);
    (price.generic(), price.pips().to_string())
}

/// can p pay all of these at once?
pub(crate) fn affordable(g: &Game, p: PlayerId, parts: &[Mana]) -> bool {
    let gn: u32 = parts.iter().map(|x| x.0).sum();
    let pips: String = parts.iter().map(|x| x.1.as_str()).collect();
    can_pay(g, p, gn, &pips, false)
}

pub(crate) fn extra(gn: u32, pips: &str) -> Mana {
    (gn, pips.to_string())
}

pub(crate) fn ok_ready() -> Ready {
    (true, vec![], vec![])
}

pub(crate) fn no() -> Ready {
    (false, vec![], vec![])
}

/// the loop of every Godo line: a hasty Godo each combat, each adding a combat
pub(crate) fn godo_takes(g: &Game, p: PlayerId) -> Takes {
    // where the token copies enter tapped, only a Godo already there and able to attack starts the loop (its attack
    // untaps the Samurai)
    if bf(g, p, GODO).is_some_and(|m| crate::human::combat::can_attack(g, p, m)) {
        return check::attacked(g, p, false);
    }
    check::token_attack(g, p, false)
}

/// the copy of Godo (or Godo himself) fetches with an enters trigger that searches the library, and the loop wins by
/// attacking
pub(crate) fn godo_fetches(g: &Game, p: PlayerId) -> bool {
    check::search_ok(g, p) && check::enters_work(g, p, true) && !godo_takes(g, p).is_empty()
}

/// everything every Godo line needs: Godo castable, not out yet, Helm still in the library; the cost of Godo
pub(crate) fn godo_base(g: &Game, p: PlayerId) -> Option<Mana> {
    let c = godo_card(g, p)?;
    let zone = if g.player(p).hand.contains(&c) { "hand" } else { "cmd" };
    if bf(g, p, GODO).is_some()
        || bf(g, p, HELM).is_some()
        || !in_lib(g, p, HELM)
        || !castable(g, p, c, zone)
        || !godo_fetches(g, p)
    {
        return None;
    }
    Some(cost(g, p, c))
}

/// `first` (from hand) and then Godo can be cast this turn
pub(crate) fn godo_after(g: &Game, p: PlayerId, first: CardId) -> bool {
    let Some(c) = godo_card(g, p) else { return false };
    let zone = if g.player(p).hand.contains(&c) { "hand" } else { "cmd" };
    casts_in_a_row(g, p, &[(first, "hand"), (c, zone)])
}

/// Godo and then `after` (from hand) can be cast this turn (no one-spell lock in the way)
pub(crate) fn godo_then(g: &Game, p: PlayerId, after: &[CardId]) -> bool {
    let Some(c) = godo_card(g, p) else { return false };
    let zone = if g.player(p).hand.contains(&c) { "hand" } else { "cmd" };
    let mut line = vec![(c, zone)];
    line.extend(after.iter().map(|&c| (c, "hand")));
    casts_in_a_row(g, p, &line)
}

pub(crate) fn squire_ready(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, SQUIRE).filter(|&m| !g.perm(m).tapped && !g.perm(m).sick && check::works(g, p, m))
}

pub(crate) fn token_copier(g: &Game, p: PlayerId) -> Option<CardId> {
    // the cheapest copy spell in hand
    g.player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| TOKEN_COPIERS.contains(&cname(g, c)))
        .min_by_key(|&c| cost(g, p, c).0 + cost(g, p, c).1.len() as u32)
}

pub(crate) fn my_creature(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && g.is_creature(m))
}

// ------------------------------------------------------------------ ready checks
/// line 2, Hammer of Nazahn out: Godo's fetch is Helm, Hammer attaches it at once
pub(crate) fn ready_hammer(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = godo_base(g, p) else { return no() };
    if bf(g, p, HAMMER).is_none() || godo_wants(g, p) != Some(HELM) || !affordable(g, p, &[godo]) {
        return no();
    }
    ok_ready()
}

/// line 2, an untapped Brass Squire: {T}: attach the Helm to Godo
pub(crate) fn ready_squire(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = godo_base(g, p) else { return no() };
    if bf(g, p, HAMMER).is_some() || squire_ready(g, p).is_none() || godo_wants(g, p) != Some(HELM) {
        return no();
    }
    if !affordable(g, p, &[godo]) { no() } else { ok_ready() }
}

/// line 2, Magnetic Theft ({R}) attaches the Helm
pub(crate) fn ready_theft(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = godo_base(g, p) else { return no() };
    let Some(theft) = in_hand(g, p, THEFT) else { return no() };
    if bf(g, p, HAMMER).is_some() || squire_ready(g, p).is_some() || godo_wants(g, p) != Some(HELM) {
        return no();
    }
    if !affordable(g, p, &[godo, cost(g, p, theft)]) || !godo_then(g, p, &[theft]) { no() } else { ok_ready() }
}

/// line 1, nothing cheaper: pay {5} to equip
pub(crate) fn ready_equip(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = godo_base(g, p) else { return no() };
    if bf(g, p, HAMMER).is_some()
        || squire_ready(g, p).is_some()
        || in_hand(g, p, THEFT).is_some()
        || godo_wants(g, p) != Some(HELM)
        // equipping is an ability of the Helm
        || stopped_once_out(g, p, HELM, false)
    {
        return no();
    }
    if !affordable(g, p, &[godo, extra(5, "")]) { no() } else { ok_ready() }
}

/// hammer-first lines: Hammer and Helm in the library, Hammer not out, Godo fetches Hammer first
pub(crate) fn hammer_first(g: &Game, p: PlayerId) -> Option<Mana> {
    let godo = godo_base(g, p)?;
    if bf(g, p, HAMMER).is_some() || !in_lib(g, p, HAMMER) || godo_wants(g, p) != Some(HAMMER) {
        return None;
    }
    Some(godo)
}

/// line 3, Peter Parker's Camera: {2}, {T} copies the enter trigger
pub(crate) fn ready_camera(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = hammer_first(g, p) else { return no() };
    if !camera_ready(g, p)
        || !bf(g, p, CAMERA).is_some_and(|m| check::works(g, p, m))
        || !affordable(g, p, &[godo, extra(2, "")])
    {
        return no();
    }
    ok_ready()
}

/// line 3, Hammer first, then a copy spell on Godo
pub(crate) fn ready_copy_spell(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = hammer_first(g, p) else { return no() };
    let Some(c) = token_copier(g, p) else { return no() };
    if !affordable(g, p, &[godo, cost(g, p, c)]) || !godo_then(g, p, &[c]) { no() } else { ok_ready() }
}

/// the Mirror line's card: Cursed Mirror, or Sculpting Steel with a Cursed Mirror on the battlefield to copy
pub(crate) fn mirror_card(g: &Game, p: PlayerId) -> Option<CardId> {
    in_hand(g, p, MIRROR).or_else(|| in_hand(g, p, STEEL).filter(|_| bf(g, p, MIRROR).is_some()))
}

pub(crate) fn ready_mirror(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = hammer_first(g, p) else { return no() };
    let Some(c) = mirror_card(g, p) else { return no() };
    if !affordable(g, p, &[godo, cost(g, p, c)]) || !godo_then(g, p, &[c]) { no() } else { ok_ready() }
}

/// Jaxis: on the battlefield and untapped (not summoning sick), or blitzed from hand ({1}{R}, haste); {R}, {T}
pub(crate) fn jaxis_plan(g: &Game, p: PlayerId) -> Option<Mana> {
    if bf(g, p, JAXIS).is_some_and(|m| !g.perm(m).tapped && !g.perm(m).sick && check::works(g, p, m)) {
        return Some(extra(0, "R"));
    }
    in_hand(g, p, JAXIS).filter(|_| !stopped_once_out(g, p, JAXIS, true)).map(|_| extra(1, "RR"))
}

pub(crate) fn ready_jaxis(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = hammer_first(g, p) else { return no() };
    let Some(j) = jaxis_plan(g, p) else { return no() };
    // (a Jaxis still in hand is a second spell)
    let blitzed: Vec<CardId> = in_hand(g, p, JAXIS).filter(|_| bf(g, p, JAXIS).is_none()).into_iter().collect();
    if !affordable(g, p, &[godo, j]) || !godo_then(g, p, &blitzed) { no() } else { ok_ready() }
}

/// infinite hasty bodies: one attack with any number of them
fn dualcaster_takes(g: &Game, p: PlayerId) -> Takes {
    check::token_attack(g, p, true)
}

/// line 6: Dualcaster Mage and a copy spell, and a creature to target
pub(crate) fn ready_dualcaster(g: &Game, p: PlayerId) -> Ready {
    let (Some(d), Some(s)) = (in_hand(g, p, DUALCASTER), token_copier(g, p)) else { return no() };
    // Dualcaster is flashed in while the copy spell is on the stack, and copies it with an enters trigger
    if my_creature(g, p).is_none()
        || !affordable(g, p, &[cost(g, p, d), cost(g, p, s)])
        || !casts_in_a_row(g, p, &[(s, "hand"), (d, "hand")])
        || !check::instant_speed_ok(g, p)
        || !check::enters_work(g, p, true)
        || dualcaster_takes(g, p).is_empty()
    {
        return no();
    }
    ok_ready()
}

// ------------------------------------------------------------------ steps
pub(crate) fn cast_godo(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = godo_card(g, p) else { return Ok(false) };
    crate::ai::brain::do_cast(g, p, c, None)?;
    Ok(bf(g, p, GODO).is_some())
}

/// Godo's enter trigger (the engine ran it with its own windows): the Equipment the line needs is out
pub(crate) fn helm_fetched(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(bf(g, p, GODO).is_some() && bf(g, p, HELM).is_some())
}

/// Camera line: the copy fetched Hammer, the original Helm
pub(crate) fn both_fetched(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(bf(g, p, GODO).is_some() && bf(g, p, HELM).is_some() && bf(g, p, HAMMER).is_some())
}

/// hammer-first lines: the first fetch is Hammer
pub(crate) fn hammer_fetched(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(bf(g, p, GODO).is_some() && bf(g, p, HAMMER).is_some())
}

/// the Helm is worn by a Godo
pub(crate) fn helm_on_godo(g: &Game, p: PlayerId) -> bool {
    bf(g, p, HELM).is_some_and(|h| g.perm(h).attached.is_some_and(|t| live(g, t) && nm(g, t) == GODO))
}

pub(crate) fn worn(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(helm_on_godo(g, p))
}

pub(crate) fn helm_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, HELM)
}

pub(crate) fn squire_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, SQUIRE)
}

pub(crate) fn attach_helm(g: &mut Game, p: PlayerId) -> bool {
    match (bf(g, p, HELM), bf_last(g, p, GODO)) {
        (Some(h), Some(t)) => super::cloud::attach(g, h, t),
        _ => false,
    }
}

pub(crate) fn squire_attach(g: &mut Game, p: PlayerId) -> Res<bool> {
    if let Some(s) = bf(g, p, SQUIRE) {
        g.perm_mut(s).tapped = true;
    }
    Ok(attach_helm(g, p))
}

pub(crate) fn equip_helm(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(attach_helm(g, p))
}

pub(crate) fn cast_theft(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = in_hand(g, p, THEFT) else { return Ok(false) };
    crate::ai::brain::do_cast(g, p, c, None)?;
    Ok(helm_on_godo(g, p))
}

pub(crate) fn godo_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [bf(g, p, GODO), bf(g, p, HELM)].into_iter().flatten().collect()
}

/// pay for, cast and (if `resolve`) resolve a copy spell aimed at `target`: the counter window is the normal one;
/// the token copy is hasty and goes at the end step. Not resolved: the spell stays "on the stack" (Dualcaster copies it)
/// and ends in the graveyard.
pub(crate) fn cast_copy_spell(g: &mut Game, p: PlayerId, c: CardId, target: PermId, resolve: bool) -> Res<bool> {
    let price = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") || !can_pay_price(g, p, c, &price, false) {
        return Ok(false);
    }
    if !pay_price(g, p, c, &price, false)?.ok() {
        return Ok(false);
    }
    let hand = &mut g.player_mut(p).hand;
    if let Some(i) = hand.iter().position(|&x| x == c) {
        hand.remove(i);
    }
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts {} -> {}", g.player(p).name, cname(g, c), nm(g, target));
    let aimed = Ctx { target: Some(target), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "hand", aimed, 6.0, vec![])? else { return Ok(false) };
    let Some(target) = crate::engine::stack::still_aimed(g, who, p, c, &now) else {
        g.player_mut(p).gy.push(c);
        return Ok(false);
    };
    if resolve && live(g, target) {
        if let Some(t) = crate::engine::zones::enter_copy_of(g, who, target, None)?
            && g.perm(t).on_bf
        {
            let x = g.perm_mut(t);
            x.sick = false; // haste
            if cname(g, c) == "Heat Shimmer" || cname(g, c) == "Twinflame" {
                g.perm_mut(t).temp = true; // exiled at the end step
            } else {
                g.perm_mut(t).data.set(DataKey::EotSac, Val::Bool(true));
            }
        }
    }
    g.player_mut(p).gy.push(c);
    check_state(g)?;
    Ok(who == p)
}

/// (c) a copy spell on Godo: the token's own enter trigger runs for real (fetches Helm; Hammer attaches it)
pub(crate) fn cast_copier_on_godo(g: &mut Game, p: PlayerId) -> Res<bool> {
    let (Some(c), Some(godo)) = (token_copier(g, p), bf(g, p, GODO)) else { return Ok(false) };
    if !cast_copy_spell(g, p, c, godo, true)? {
        return Ok(false);
    }
    Ok(bf(g, p, HELM).is_some())
}

/// (c) Cursed Mirror (or Sculpting Steel copying it) enters as a copy of Godo
pub(crate) fn cast_mirror(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = mirror_card(g, p) else { return Ok(false) };
    let price = cost_of(g, p, c);
    if !castable(g, p, c, "hand") || !can_pay_price(g, p, c, &price, false) {
        return Ok(false);
    }
    if !pay_price(g, p, c, &price, false)?.ok() {
        return Ok(false);
    }
    let hand = &mut g.player_mut(p).hand;
    if let Some(i) = hand.iter().position(|&x| x == c) {
        hand.remove(i);
    }
    g.player_mut(p).spells_this_turn += 1;
    g.player_mut(p).cast_names.insert(c);
    crate::glog!(g, "  {} casts {} as a copy of Godo", g.player(p).name, cname(g, c));
    let Some((who, _)) = cast_window(g, p, c, "hand", Ctx::default(), 6.0, vec![])? else { return Ok(false) };
    enter(g, who, c, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
    Ok(bf(g, p, GODO).is_some())
}

/// the Mirror (or the Steel that is a Mirror): the source of the copy's enter trigger
pub(crate) fn mirror_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf_last(g, p, MIRROR).or_else(|| bf_last(g, p, STEEL))
}

/// the Godo copy's enter trigger resolves: fetch Helm (Hammer attaches it)
pub(crate) fn copy_fetch(g: &mut Game, p: PlayerId) -> Res<bool> {
    godo_fetch(g, p)?;
    Ok(bf(g, p, HELM).is_some())
}

/// Jaxis onto the battlefield (blitz from hand), or already there
pub(crate) fn jaxis_in(g: &mut Game, p: PlayerId) -> Res<bool> {
    if bf(g, p, JAXIS).is_some() {
        return Ok(true);
    }
    let Some(c) = in_hand(g, p, JAXIS) else { return Ok(false) };
    super::partials::jaxis_blitz_go(g, p, c.0 as i64)?;
    Ok(bf(g, p, JAXIS).is_some())
}

pub(crate) fn jaxis_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, JAXIS)
}

/// Jaxis: {R}, {T}: a hasty token copy of Godo (its enter trigger runs for real)
pub(crate) fn jaxis_copy(g: &mut Game, p: PlayerId) -> Res<bool> {
    let (Some(j), Some(godo)) = (bf(g, p, JAXIS), bf(g, p, GODO)) else { return Ok(false) };
    g.perm_mut(j).tapped = true;
    let cd = g.perm(godo).cd.unwrap();
    if let Some(t) = enter_token_copy(g, p, cd)?
        && g.perm(t).on_bf
    {
        g.perm_mut(t).sick = false;
        g.perm_mut(t).temp = true;
    }
    Ok(bf(g, p, HELM).is_some())
}

// (d) Dualcaster Mage
pub(crate) fn cast_original_copy_spell(g: &mut Game, p: PlayerId) -> Res<bool> {
    let (Some(c), Some(t)) = (token_copier(g, p), my_creature(g, p)) else { return Ok(false) };
    cast_copy_spell(g, p, c, t, false)
}

pub(crate) fn cast_dualcaster(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = in_hand(g, p, DUALCASTER) else { return Ok(false) };
    let price = cost_of(g, p, c);
    if !castable(g, p, c, "hand") || !can_pay_price(g, p, c, &price, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| {
        let paid = pay_price(h, p, c, &price, false)?.ok();
        if paid {
            crate::glog!(h, "  {} flashes in Dualcaster Mage over its own copy spell", h.player(p).name);
        }
        Ok(paid)
    };
    let ok = crate::engine::cast::cast_held(g, p, c, "hand", "hand", crate::state::Ctx::default(), pay)?.resolved();
    Ok(ok && bf(g, p, DUALCASTER).is_some())
}

pub(crate) fn dualcaster_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, DUALCASTER)
}

// ------------------------------------------------------------------ the step tables
pub(crate) const fn step(label: &'static str, kind: StepKind, run: fn(&mut Game, PlayerId) -> Res<bool>) -> Step {
    Step { label, kind, src: no_src, pay: (0, ""), run, keys: no_keys, bill: crate::impls::combos::no_bill }
}

pub(crate) const S_CAST: Step = step("cast Godo", StepKind::Spell, cast_godo).billed(bill_godo);
pub(crate) const S_FETCH_HELM: Step =
    step("Godo's enter trigger fetches Helm of the Host", StepKind::Engine, helm_fetched);
pub(crate) const S_FETCH_BOTH: Step =
    step("the copied enter trigger fetches Hammer, the original Helm", StepKind::Engine, both_fetched);
pub(crate) const S_FETCH_HAMMER: Step =
    step("Godo's enter trigger fetches Hammer of Nazahn", StepKind::Engine, hammer_fetched);
pub(crate) const S_WORN: Step = step("Hammer's trigger attaches Helm to Godo", StepKind::Engine, worn);
pub(crate) const S_SQUIRE: Step = Step {
    label: "Brass Squire attaches Helm to Godo",
    kind: StepKind::Ability,
    src: squire_src,
    pay: (0, ""),
    run: squire_attach,
    keys: no_keys,
    bill: crate::impls::combos::no_bill,
};
pub(crate) const S_THEFT: Step =
    step("Magnetic Theft attaches Helm to Godo", StepKind::Spell, cast_theft).billed(bill_theft);
pub(crate) const S_EQUIP: Step = Step {
    label: "equip Helm of the Host to Godo",
    kind: StepKind::Equip,
    src: helm_src,
    pay: (5, ""),
    run: equip_helm,
    keys: no_keys,
    bill: crate::impls::combos::no_bill,
};
pub(crate) const S_COPY_SPELL: Step =
    step("copy spell on Godo", StepKind::Spell, cast_copier_on_godo).billed(bill_copier);
pub(crate) const S_MIRROR: Step =
    step("Cursed Mirror enters as a copy of Godo", StepKind::Spell, cast_mirror).billed(bill_mirror);
pub(crate) const S_MIRROR_TRIGGER: Step = Step {
    label: "the Godo copy's enter trigger fetches Helm of the Host",
    kind: StepKind::Trigger,
    src: mirror_src,
    pay: (0, ""),
    run: copy_fetch,
    keys: no_keys,
    bill: crate::impls::combos::no_bill,
};
pub(crate) const S_JAXIS_IN: Step = step("Jaxis enters (blitz)", StepKind::Spell, jaxis_in).billed(bill_jaxis);
pub(crate) const S_JAXIS_COPY: Step = Step {
    label: "Jaxis copies Godo",
    kind: StepKind::Ability,
    src: jaxis_src,
    pay: (0, "R"),
    run: jaxis_copy,
    keys: no_keys,
    bill: crate::impls::combos::no_bill,
};
pub(crate) const S_COMBAT: Step = Step {
    label: "Helm of the Host makes a token copy of Godo at the beginning of combat",
    kind: StepKind::Trigger,
    src: helm_src,
    pay: (0, ""),
    run: done,
    keys: no_keys,
    bill: crate::impls::combos::no_bill,
};
pub(crate) const S_LOOP: Step = Step {
    label: "Godo and Helm of the Host stay: each token's first attack adds a combat",
    kind: StepKind::Permanent,
    src: no_src,
    pay: (0, ""),
    run: done,
    keys: godo_keys,
    bill: crate::impls::combos::no_bill,
};

pub(crate) const fn combo(
    name: &'static str,
    groups: &'static [&'static [&'static str]],
    ready: fn(&Game, PlayerId) -> Ready,
    steps: &'static [Step],
    takes: TakesFn,
) -> Combo {
    Combo { name, groups, ready, mana: (0, ""), finish: None, xcost: &[], steps, takes: Some(takes) }
}

/// the Godo combos (chained after `combos::BASE` by `combos::all`)
pub static COMBOS: [Combo; 9] = [
    combo(
        "Godo + Helm of the Host (Hammer of Nazahn out)",
        &[&[GODO], &[HELM], &[HAMMER]],
        ready_hammer,
        &[S_CAST, S_FETCH_HELM, S_WORN, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Helm of the Host (Brass Squire attaches)",
        &[&[GODO], &[HELM], &[SQUIRE]],
        ready_squire,
        &[S_CAST, S_FETCH_HELM, S_SQUIRE, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Helm of the Host (Magnetic Theft attaches)",
        &[&[GODO], &[HELM], &[THEFT]],
        ready_theft,
        &[S_CAST, S_FETCH_HELM, S_THEFT, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Helm of the Host (equip {5})",
        &[&[GODO], &[HELM]],
        ready_equip,
        &[S_CAST, S_FETCH_HELM, S_EQUIP, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Peter Parker's Camera copies the enter trigger",
        &[&[GODO], &[HELM], &[HAMMER], &[CAMERA]],
        ready_camera,
        &[S_CAST, S_FETCH_BOTH.billed(bill_camera), S_WORN, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Hammer first, then a copy spell on Godo",
        &[&[GODO], &[HELM], &[HAMMER], TOKEN_COPIERS],
        ready_copy_spell,
        &[S_CAST, S_FETCH_HAMMER, S_COPY_SPELL, S_WORN, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Hammer first, then Cursed Mirror / Sculpting Steel as Godo",
        &[&[GODO], &[HELM], &[HAMMER], &[MIRROR, STEEL]],
        ready_mirror,
        &[S_CAST, S_FETCH_HAMMER, S_MIRROR, S_MIRROR_TRIGGER, S_WORN, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Godo + Hammer first, then Jaxis copies Godo",
        &[&[GODO], &[HELM], &[HAMMER], &[JAXIS]],
        ready_jaxis,
        &[S_CAST, S_FETCH_HAMMER, S_JAXIS_IN, S_JAXIS_COPY, S_WORN, S_COMBAT, S_LOOP],
        godo_takes,
    ),
    combo(
        "Dualcaster Mage + a copy spell",
        &[&[DUALCASTER], TOKEN_COPIERS],
        ready_dualcaster,
        &[
            step("cast the copy spell and hold priority", StepKind::Spell, cast_original_copy_spell)
                .billed(bill_copier),
            step("flash in Dualcaster Mage", StepKind::Spell, cast_dualcaster).billed(bill_dualcaster),
            Step {
                label: "Dualcaster Mage's enter trigger copies the spell (again and again)",
                kind: StepKind::Trigger,
                src: dualcaster_src,
                pay: (0, ""),
                run: done,
                keys: no_keys,
                bill: crate::impls::combos::no_bill,
            },
        ],
        dualcaster_takes,
    ),
];

// what each step's casts will cost (`Step::bill`)
pub(crate) fn bill_godo(g: &Game, p: PlayerId) -> Vec<Later> {
    if bf(g, p, GODO).is_some() { vec![] } else { spell_bill(g, p, godo_card(g, p)) }
}

fn bill_theft(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, in_hand(g, p, THEFT))
}

fn bill_copier(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, token_copier(g, p))
}

fn bill_dualcaster(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, in_hand(g, p, DUALCASTER))
}

fn bill_mirror(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, mirror_card(g, p))
}

/// Jaxis for its blitz cost {1}{R}, when it is not out yet
fn bill_jaxis(g: &Game, p: PlayerId) -> Vec<Later> {
    let c = in_hand(g, p, JAXIS).filter(|_| bf(g, p, JAXIS).is_none());
    c.map(|c| Later::spell(c, &crate::engine::mana::named_cost(g, p, c, 1, "R"))).into_iter().collect()
}

/// Peter Parker's Camera's {2}
fn bill_camera(_g: &Game, _p: PlayerId) -> Vec<Later> {
    vec![Later::ability(2, "")]
}
