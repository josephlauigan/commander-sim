//! The Karn, Legacy Reforged cards (the `karn` deck, JD's colourless Urza and Mishra artifacts deck, was retired 2026-11-05; its list is decklists/pool/retired/karn-colorless-artifacts.md):
//! the commander, the restricted-mana lands, the Tron lands, the creature lands.
//!
//! - **Karn, Legacy Reforged** (Full): power and toughness each equal the greatest mana value among the artifacts you
//!   control (`karn_pt`, a bonus on top of the printed 1/1); at the beginning of your upkeep, {C} for each artifact you
//!   control goes into the pool as `pool::Key::ART` (artifact spells and abilities only; kept all turn as steps end,
//!   emptied when the next turn starts, `engine::turn`).
//! - **Restricted mana** is one mechanism: `Restr::NotNonartifact` in the pool (the AI engine, `engine::pool`) and
//!   `ManaPool::art` (practice mode, `human::mana`). It pays artifact spells and anything that isn't a spell (abilities,
//!   taxes); a nonartifact spell never sees it (`engine::mana::restr_ok`, the spell being paid for is `Game::pay_for`).
//!   The Mightstone and Weakstone's {C}{C} and the Powerstone token's {C} use the same test (tag `pstone`). Mishra's
//!   Workshop is stricter (artifact spells only), as printed.
//! - **Tron** (Urza's Mine / Power-Plant / Tower: 2 / 2 / 3 with all three, else 1) and Urza's Workshop (metalcraft:
//!   {C} for each Urza's land with three artifacts, else {C}): `dyn_mana_land` slots.
//! - **Mishra's Factory / Foundry** are creature lands (`lands::animate`, a token standing in for the land) that are
//!   also artifacts while animated; the AI animates one to attack when the way is open, and one to block a dangerous
//!   attack (`block_response`, from `brain::attack_response`; any deck since generic-paths, 2026-11-01).
//! - **The plan** (`karn_prio`, the Bauble hold, the Tron land choice, the land searches) was the deck's hand AI,
//!   deleted on 2026-11-01 (`documents/audit/phase4/hand-off-design.md`, "Deleted"). `search_bonus` (the look-ahead bonus for
//!   casting Karn early) went with the `karn` key on 2026-11-05.

use crate::cards::{CardDb, Types};
use crate::engine::choice::{self, Modes, Slot, Spec, Tgt, TrigChoice};
use crate::engine::mana::total_mana;
use crate::engine::removal::apply_removal;
use crate::engine::stack::{target_window, trigger_window};
use crate::engine::values::{epow, etgh, pval, untargetable};
use crate::engine::zones::draw;
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::Game;

pub const KARN: &str = "Karn, Legacy Reforged";
fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn land_name(g: &Game, l: PermId) -> &str {
    &g.db.get(g.perm(l).card()).name
}

fn is_art_card(g: &Game, c: CardId) -> bool {
    g.db.get(c).types.has(Types::ARTIFACT)
}

/// p's Karn on the battlefield, if any
pub fn karn_of(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .find(|&m| live(g, m) && g.perm(m).ability_cd().is_some_and(|c| &*g.db.get(c).name == KARN))
}

/// the artifacts p controls: artifact permanents (cards and artifact tokens), Treasure / Food / Clue / Blood tokens,
/// artifact lands (Treasure Vault, Darksteel Citadel) that are not phased out; an animated Mishra's Factory is one of the permanents, and a
/// land token that is also a creature (listed in `lands` and in `perms`) is counted once
pub fn artifacts(g: &Game, p: PlayerId) -> u32 {
    let pl = g.player(p);
    let lands =
        pl.lands.iter().filter(|&&l| live(g, l) && !pl.perms.contains(&l) && is_art_card(g, g.perm(l).card())).count()
            as u32;
    crate::impls::sheoldred::artifact_count(g, p) as u32 + lands
}

/// the greatest mana value among the artifacts p controls
pub fn max_mv(g: &Game, p: PlayerId) -> u32 {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| live(g, m))
        .filter(|&&m| crate::impls::t5::is_artifact(g, m)) // (Liquimetal Torque's mark counts)
        .map(|&m| crate::engine::values::mana_value(g, m))
        .max()
        .unwrap_or(0)
}

// ================================================================== Karn, Legacy Reforged
/// Karn's size: each equal to the greatest mana value among your artifacts. The printed 1/1 is the base the engine
/// starts from, so this is the difference.
fn karn_pt(g: &Game, p: PlayerId, _m: PermId) -> (i32, i32) {
    let v = max_mv(g, p) as i32;
    (v - 1, v - 1)
}

fn selfpt_as(g: &mut Game, _p: PlayerId, _m: PermId) -> Res {
    g.selfpt = true; // the engine reads this creature's size from its own rule from here on
    Ok(())
}

/// at the beginning of your upkeep, add {C} for each artifact you control: artifact spells and abilities only, and
/// it stays until the turn ends
fn karn_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || !live(g, src) {
        return Ok(());
    }
    let n = artifacts(g, p);
    if n == 0
        || !trigger_window(g, p, Some(src), "add {C} for each artifact (artifact spells and abilities)", Some(5.0))?
    {
        return Ok(());
    }
    g.player_mut(p).mana.add_art(n);
    crate::glog!(g, "  {} adds {} for Karn (artifacts only)", g.player(p).name, "{C}".repeat(n as usize));
    Ok(())
}

// ================================================================== The Mightstone and Weakstone
pub const MIGHTSTONE: &str = "The Mightstone and Weakstone";

/// -5/-5 until end of turn on m (a lethal one goes through the removal code)
fn shrink5(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    if !g.perm(m).on_bf || !crate::engine::ward::pay_ward(g, p, m)? {
        return Ok(());
    }
    if etgh(g, m) <= 5 {
        return apply_removal(g, Some(p), m, "shrink5", None);
    }
    let x = g.perm_mut(m);
    x.eot_pt = (x.eot_pt.0 - 5, x.eot_pt.1 - 5);
    Ok(())
}

/// When it enters, choose one: draw two cards; or target creature gets -5/-5 until end of turn. (The {T}: add {C}{C}
/// that can't be spent on nonartifact spells is the `rock` tag with `pstone`: `engine::mana`.) The mode and the target are
/// chosen as the trigger goes on the stack (CR 603.3c: a mode with no legal target cannot be chosen) and the target is
/// checked again as it resolves (CR 608.2b: with it gone, no cards are drawn either). The AI kills the best opposing
/// creature the -5/-5 handles when it is worth a card (a threat of 5 or more), else it draws.
fn mightstone_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if m != src || o != p {
        return Ok(());
    }
    let creature = |g: &Game, x: PermId| live(g, x) && g.is_creature(x);
    let cands = |g: &Game| choice::perms_where(g, o, Some(src), &creature);
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(x) if choice::perm_legal(g, o, Some(src), x, &creature));
    let slots = [Slot::one("The Mightstone and Weakstone: -5/-5 on which creature?", &cands, &legal).in_mode(1)];
    let modes =
        Modes { labels: &["Draw two cards", "Target creature gets -5/-5 until end of turn"], min: 1, max: 1, each: "" };
    let ai = |g: &Game| -> Option<TrigChoice> {
        let victims: Vec<PermId> = g
            .opps(o)
            .flat_map(|q| g.creature_field(q).copied().collect::<Vec<_>>())
            .filter(|&x| live(g, x) && g.is_creature(x) && !untargetable(g, x))
            .collect();
        let best =
            victims.iter().copied().filter(|&x| etgh(g, x) <= 5).max_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)));
        Some(match best {
            Some(t) if pval(g, t) >= 5.0 => TrigChoice::with_modes(0b10).and(0, Tgt::Perm(t)),
            _ => TrigChoice::with_modes(0b01),
        })
    };
    let Some(ch) = target_window(
        g,
        o,
        Some(src),
        "draw two cards, or -5/-5 on a creature",
        Some(5.0),
        &Spec::modal(modes, &slots),
        &ai,
    )?
    else {
        return Ok(());
    };
    if ch.mode(1) {
        return match ch.perm(0) {
            Some(t) => shrink5(g, o, t),
            None => Ok(()),
        };
    }
    draw(g, o, 2, false)
}

// ================================================================== Tron and Urza's Workshop
fn has_land(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).lands.iter().any(|&l| land_name(g, l) == name)
}

const TRON: [&str; 3] = ["Urza's Mine", "Urza's Power Plant", "Urza's Tower"];

/// the three Tron lands are all out
pub fn tron_on(g: &Game, p: PlayerId) -> bool {
    TRON.iter().all(|n| has_land(g, p, n))
}

/// Urza's Mine: {C}; {C}{C} instead with a Power-Plant and a Tower
fn mine_mana(g: &Game, p: PlayerId, _l: PermId) -> u32 {
    if has_land(g, p, "Urza's Power Plant") && has_land(g, p, "Urza's Tower") { 2 } else { 1 }
}

/// Urza's Power-Plant: {C}; {C}{C} instead with a Mine and a Tower
fn plant_mana(g: &Game, p: PlayerId, _l: PermId) -> u32 {
    if has_land(g, p, "Urza's Mine") && has_land(g, p, "Urza's Tower") { 2 } else { 1 }
}

/// Urza's Tower: {C}; {C}{C}{C} instead with a Mine and a Power-Plant
fn tower_mana(g: &Game, p: PlayerId, _l: PermId) -> u32 {
    if has_land(g, p, "Urza's Mine") && has_land(g, p, "Urza's Power Plant") { 3 } else { 1 }
}

/// Urza's Workshop: {C}, or with three or more artifacts {C} for each Urza's land you control
fn workshop_mana(g: &Game, p: PlayerId, _l: PermId) -> u32 {
    if artifacts(g, p) >= 3 {
        let n = g.player(p).lands.iter().filter(|&&l| g.db.get(g.perm(l).card()).has_subtype("urza's")).count();
        (n as u32).max(1)
    } else {
        1
    }
}

// ================================================================== Mishra's Factory and Mishra's Foundry
/// (name, the cost to animate)
const MANLANDS: [(&str, u32); 2] = [("Mishra's Factory", 1), ("Mishra's Foundry", 2)];

pub(crate) fn cost_of_land(g: &Game, l: PermId) -> u32 {
    MANLANDS.iter().find(|m| m.0 == land_name(g, l)).map_or(1, |m| m.1)
}

fn opt(utility: f64, label: String, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Plan { f, arg }) }
}

/// the land becomes a 2/2 Assembly-Worker artifact creature (a token standing in for the land, see `lands::animate`)
pub(crate) fn animate(g: &mut Game, p: PlayerId, l: PermId) -> PermId {
    let m = super::lands::animate(g, p, l, 2, 2, &[], false);
    let x = g.perm_mut(m);
    x.ttypes.push("artifact");
    x.ttypes.push("assembly-worker");
    m
}

/// --- generic-paths (2026-11-01): d is attacked by p: animate untapped Factories and Foundries to block when the
/// attack is dangerous (40% of d's life, or 4+ at 12 life or less), one per attacker that no creature can meet, paid
/// with d's other mana. It was the karn deck's hand AI (`brain::attack_response`), deleted with it; any deck now.
pub fn block_response(g: &mut Game, d: PlayerId, p: PlayerId, atk: &[PermId]) -> Res<bool> {
    let manland = |g: &Game, l: PermId| MANLANDS.iter().any(|m| m.0 == land_name(g, l));
    if crate::human::is_human(g, d) || !g.player(d).lands.iter().any(|&l| manland(g, l)) {
        return Ok(false);
    }
    let incoming: i32 = atk.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).owner == p).map(|&m| epow(g, m)).ssum();
    let life = g.player(d).life;
    if (incoming as f64) < life as f64 * 0.4 && !(life <= 12 && incoming >= 4) {
        return Ok(false);
    }
    let mut done = false;
    let mut blockers = g.creature_field(d).filter(|&&m| g.is_creature(m) && !g.perm(m).tapped).count();
    for l in g.player(d).lands.clone() {
        if blockers >= atk.len() {
            break;
        }
        if !MANLANDS.iter().any(|m| m.0 == land_name(g, l)) || g.perm(l).tapped {
            continue;
        }
        let cost = cost_of_land(g, l);
        if !super::lands::pay_without(g, d, l, cost, "")? {
            continue;
        }
        animate(g, d, l);
        blockers += 1;
        done = true;
    }
    Ok(done)
}

/// {1} / {2}: animate to attack when the way is open and mana is to spare (before combat)
fn manland_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let cost = cost_of_land(g, l);
    if post != Some(false) || g.perm(l).tapped || !super::lands::can_pay_without(g, p, l, cost, "") {
        return Ok(vec![]);
    }
    let pl = g.player(p);
    if pl.land_turn == pl.turns as i32 && pl.lands.last() == Some(&l) {
        return Ok(vec![]); // just played: it would be summoning sick
    }
    let spare = total_mana(g, p, false) as i64 - cost as i64 - 1;
    if !super::lands::open_attack(g, p, 2, false) {
        return Ok(vec![]);
    }
    let u = 1.5 + if spare >= 2 { 0.5 } else { -0.8 };
    Ok(vec![opt(u, format!("animate {}", land_name(g, l)), manland_go, l.0 as i64)])
}

fn manland_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    let cost = cost_of_land(g, l);
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !super::lands::pay_without(g, p, l, cost, "")? {
        return Ok(false);
    }
    if !crate::engine::stack::ability_window_card(g, p, g.perm(l).card(), "becomes a creature", None, None)? {
        return Ok(true);
    }
    animate(g, p, l);
    Ok(true)
}

// ------------------------------------------------------------------ the pumps, in combat
/// a Mishra's Factory / Foundry that an AI seat could tap for its pump now, as an untapped land or as the animated
/// creature (a token standing in for the land): (bonus, mana to pay, whether the target must be attacking).
/// `{T}: target Assembly-Worker creature gets +1/+1` (Factory);
/// `{1}, {T}: target attacking Assembly-Worker creature gets +2/+2` (Foundry).
fn pump_source(g: &Game, q: PlayerId, s: PermId) -> Option<(i32, u32, bool)> {
    let x = g.perm(s);
    if !live(g, s) || x.tapped {
        return None;
    }
    let name = match x.ability_cd() {
        Some(c) if g.player(q).lands.contains(&s) => &*g.db.get(c).name,
        None if x.data.get(crate::state::DataKey::Land).is_some() && x.ttypes.contains(&"assembly-worker") => &*x.name,
        _ => return None,
    };
    let pump = match name {
        "Mishra's Factory" => (1, 0, false),
        "Mishra's Foundry" => (2, 1, true),
        _ => return None,
    };
    (!crate::cardcode::ability_locked(g, s, q)).then_some(pump)
}

fn is_worker(g: &Game, w: PermId) -> bool {
    live(g, w) && g.is_creature(w) && g.perm(w).ttypes.contains(&"assembly-worker")
}

/// what `by` more power and toughness is worth to worker w in its combat with o: it survives a fight it lost (its
/// value), or it now kills a creature it did not (a part of that one's value). First strike and tramplers are not
/// worked through.
fn pump_gain(g: &Game, w: PermId, o: PermId, by: i32) -> f64 {
    let (pw, tw, po, to) = (epow(g, w), etgh(g, w), epow(g, o), etgh(g, o));
    let (dtw, dto) = (g.perm(w).dt, g.perm(o).dt);
    let dies = |t: i32| po >= t || dto;
    let kills = |p: i32| p >= to || dtw;
    let mut v = 0.0;
    if dies(tw) && !dies(tw + by) {
        v += pval(g, w).max(2.0);
    }
    if !kills(pw) && kills(pw + by) {
        v += 0.8 * pval(g, o).max(1.0);
    }
    v
}

/// After blockers are declared (`engine::combat::resolve_blocks`, beside the other combat tricks): an AI seat taps its
/// animated Mishra's Factory / Foundry to pump an Assembly-Worker in the fight when it saves that worker or kills its
/// opponent. The Factory's pump is free; the Foundry's costs {1}, its target must be attacking, and the AI pays only
/// for a gain worth 2 or more. (A Factory that attacked is tapped: it pumps as a blocker, or another Factory or Foundry,
/// still a land, pumps it.)
pub fn combat_pumps(g: &mut Game, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &[(PermId, PermId)]) -> Res {
    for q in [d, p] {
        if crate::human::is_human(g, q) || !g.player(q).alive {
            continue;
        }
        let sources: Vec<PermId> = g.player(q).perms.iter().chain(g.player(q).lands.iter()).copied().collect();
        for s in sources {
            let mut best: Option<(f64, PermId, i32, u32)> = None;
            let Some((by, cost, atk_only)) = pump_source(g, q, s) else { continue };
            let is_land = g.player(q).lands.contains(&s);
            let affordable = |g: &mut Game| {
                cost == 0
                    || if is_land {
                        super::lands::can_pay_without(g, q, s, cost, "")
                    } else {
                        crate::engine::mana::can_pay(g, q, cost, "", false)
                    }
            };
            if g.over || !affordable(g) {
                continue;
            }
            for &(a, b) in assign {
                if !g.perm(a).on_bf || !g.perm(b).on_bf {
                    continue;
                }
                let sides = [(a, b, true, p), (b, a, false, d)];
                for (w, o, attacking, side) in sides {
                    if side != q || !is_worker(g, w) || (atk_only && !(attacking && atk.contains(&w))) {
                        continue;
                    }
                    let v = pump_gain(g, w, o, by);
                    if v >= if cost > 0 { 2.0 } else { 1.0 } && best.is_none_or(|x| v > x.0) {
                        best = Some((v, w, by, cost));
                    }
                }
            }
            let Some((_, w, by, cost)) = best else { continue };
            let what = format!("{} gets +{by}/+{by}", g.perm(w).name);
            if cost > 0
                && !(if is_land {
                    super::lands::pay_without(g, q, s, cost, "")?
                } else {
                    crate::engine::mana::pay(g, q, cost, "", false)?
                })
            {
                continue;
            }
            g.perm_mut(s).tapped = true;
            if !crate::engine::stack::ability_window(g, q, Some(s), &what, None, Some(w))? || !live(g, w) {
                continue;
            }
            let x = g.perm_mut(w);
            x.eot_pt = (x.eot_pt.0 + by, x.eot_pt.1 + by);
            g.bf_ver += 1;
            crate::glog!(g, "    {} taps {} in combat: {what} until end of turn", g.player(q).name, g.perm(s).name);
        }
    }
    Ok(())
}

// ================================================================== the plan
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    if db.id(KARN).is_some() {
        let c = r.card(db, KARN)?;
        c.self_pt = Some(karn_pt);
        c.as_enters = Some(selfpt_as);
        c.upkeep = Some(karn_upkeep);
    }
    if db.id(MIGHTSTONE).is_some() {
        r.card(db, MIGHTSTONE)?.etb = Some(mightstone_etb);
    }
    if db.id("Urza's Mine").is_some() {
        r.card(db, "Urza's Mine")?.dyn_mana_land = Some(mine_mana);
        r.card(db, "Urza's Power Plant")?.dyn_mana_land = Some(plant_mana);
        r.card(db, "Urza's Tower")?.dyn_mana_land = Some(tower_mana);
        r.card(db, "Urza's Workshop")?.dyn_mana_land = Some(workshop_mana);
    }
    for m in MANLANDS.iter() {
        if db.id(m.0).is_some() {
            r.card(db, m.0)?.land_options = Some(manland_options);
        }
    }
    Ok(())
}
