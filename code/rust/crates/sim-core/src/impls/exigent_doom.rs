//! Emrakul, the Exigent Doom ({10}, 12/12 flying, trample). Design: `/tmp/handoff/opus-lili-exigent-design.md`.
//!
//! - **Data**: the override replaces the autotagger's tags (`dork = "C"` and `noatk`, read from the quoted "{T}: Add {C}{C}"
//!   of its last ability): it is not a mana source and it attacks.
//! - **"When you cast this spell, untap all lands you control"**: `self_cast`, a trigger on the stack
//!   (`trigger_window_card`), independent of the spell: a countered Emrakul still untaps them. Every cast triggers it: from
//!   the hand, from exile, free (Buster Sword), from the top of the library (Mystic Forge); a card put onto the battlefield
//!   (Quicksilver Amulet) does not. A land with a stun counter loses a counter instead of untapping (rule 122.1g).
//! - **"Ward-Sacrifice three permanents"**: `engine/ward.rs` (`SAC_WARDS`): lands and abstract tokens count; the AI pays when
//!   the cost is below what Emrakul is worth to it and does not aim at it with fewer than three to give, a person chooses.
//! - **"{3}, Exile this card from your hand: Target land gains '{T}: Add {C}{C}' until this card is cast from exile. You may
//!   cast this card for as long as it remains exiled."** An activated ability of a card in the hand, at instant speed (not
//!   a mana ability: it targets and uses the stack; Pithing Needle stops it). The cost, `{3}` and the exile, is paid on
//!   activation; the card waits in the real exile zone as an object with `ExileObj::may_cast` (the permission belongs to the
//!   object: it dies with it, a card exiled again by something else is not castable). As the ability resolves the land gets
//!   `DataKey::ExigentGrant` (`engine/mana.rs` reads it: the land also taps for {C}{C}, painless, unrestricted); if the
//!   target land is gone then, or is no longer a legal target (shroud, also on the controller's own land; an opponent's
//!   hexproof), the ability does nothing, and the card stays exiled with no permission (both sentences are the ability's
//!   effect). An opponent's land with ward is paid for as the ability resolves (`ward::pay_ward`): unpaid, the same
//!   (the cost, the exile and the {3}, stays paid). The grant ends when THIS object is cast from exile (`grant_ends`, called by
//!   `generic_paths::warp_leaves_exile` after the cost is paid, so the granted land can pay for Emrakul itself); the land's
//!   data goes with the land if it leaves. A card that leaves exile any other way leaves the grant on the land for good.
//! - **Casting from exile**: `generic_paths::exile_options` (the AI) and `warped_in_exile` / `check_cast_warp` (a person,
//!   zone `warp`): its mana cost, a creature's timing, `castable(.., "lib")` (Drannith Magistrate).
//!
//! The AI's numbers are PROVISIONAL (named consts, to be tuned from the paired run).

use super::t6_stax::needle_stops;
use super::vondam_elspeth::may_target;
use crate::cards::CardDb;
use crate::engine::mana::{can_pay, can_pay_spell, cost_of, pay, total_mana_spell};
use crate::engine::pool::Restr;
use crate::engine::stack::{ability_run, trigger_window_card};
use crate::engine::values::hand_proper;
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry};
use crate::human::{choices, is_human, legal};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

pub const EXIGENT: &str = "Emrakul, the Exigent Doom";
/// the label of the hand ability (`human/alt.rs` knows an activated ability of a card in the hand by "exile this card")
pub const LABEL: &str = "{3}, exile this card: target land gains \"{T}: Add {C}{C}\"";

// ------------------------------------------------------------------ the AI's numbers (all PROVISIONAL)
/// PROVISIONAL: the cast priority when it can be paid (the untap refunds the lands, so it is cast first in the turn)
pub const EXIGENT_PRIO: i32 = 70;
/// PROVISIONAL: the AI exiles Emrakul from its hand only when it is at least this many mana short of casting it now
pub const EXIGENT_SHORT: i32 = 4;
/// PROVISIONAL: the utility of the exile ability (above 0: the mana is otherwise unspent)
pub const EXIGENT_UTIL: f64 = 2.5;
/// PROVISIONAL: what a land's own {T} ability is worth against the 1 or 2 mana the grant adds
pub const EXIGENT_UTILITY_LAND: f64 = 1.5;
/// lands the AI never gives the grant: Urza's Saga is sacrificed at chapter III, Command Beacon sacrifices itself, Eye of
/// Ugin's {T} is its tutor
const NEVER_LANDS: [&str; 3] = ["Urza's Saga", "Command Beacon", "Eye of Ugin"];
/// lands whose {T} ability matters more than the mana
const UTILITY_LANDS: [&str; 7] =
    ["Mutavault", "Hall of Echoes", "War Room", "Rogue's Passage", "Inventors' Fair", "Buried Ruin", "Karn's Bastion"];

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

// ================================================================== the cast trigger
/// "When you cast this spell, untap all lands you control." A land with a stun counter loses one instead of untapping.
fn self_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if !trigger_window_card(g, p, c, "untap all lands you control")? {
        return Ok(());
    }
    for l in g.player(p).lands.clone() {
        if !g.perm(l).tapped {
            continue;
        }
        let stun = g.perm(l).data.int(DataKey::Stun);
        if stun > 0 {
            g.perm_mut(l).data.set(DataKey::Stun, Val::Int(stun - 1));
        } else {
            g.perm_mut(l).tapped = false;
        }
    }
    crate::glog!(g, "    {} untaps all their lands (Emrakul)", g.player(p).name);
    Ok(())
}

/// the cast priority: first in the turn once it can be paid (the untap makes the lands pay for the rest of the turn)
fn prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let (gn, pips) = cost_of(g, p, c);
    if can_pay_spell(g, p, c, gn, &pips, false) { EXIGENT_PRIO } else { 0 }
}

// ================================================================== the grant
/// the lands a person may target: any land on the battlefield that p may target (shroud stops p's own land too; hexproof
/// only an opponent's)
fn target_lands(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.lands.iter().copied())
        .filter(|&l| live(g, l) && may_target(g, p, l))
        .collect()
}

/// what the grant adds to land l: 2 less the unrestricted mana it already makes (0: nothing, Urza's Tower with Tron)
fn grant_gain(g: &Game, p: PlayerId, l: PermId) -> i32 {
    let d = g.db.get(g.perm(l).card());
    let own = if d.mana_restr != Restr::None {
        0 // Mishra's Workshop: artifact spells only
    } else {
        crate::cardcode::dyn_mana_land(g, p, l).map_or_else(|| d.tags.int(Tag::Amt).unwrap_or(1), |n| n as i32)
    };
    2 - own.clamp(0, 2)
}

/// the AI's land: one of its own with the most to gain; never a land it needs for its own ability
fn ai_land(g: &Game, p: PlayerId) -> Option<PermId> {
    let mut best: Option<(PermId, f64)> = None;
    for &l in &g.player(p).lands {
        if !live(g, l) || exigent_granted(g, l) || !may_target(g, p, l) {
            continue;
        }
        let name = &*g.db.get(g.perm(l).card()).name;
        if NEVER_LANDS.contains(&name) {
            continue;
        }
        let gain = grant_gain(g, p, l) as f64;
        let score = gain - if UTILITY_LANDS.contains(&name) { EXIGENT_UTILITY_LAND } else { 0.0 };
        if score > 0.0 && best.is_none_or(|b| score > b.1) {
            best = Some((l, score));
        }
    }
    best.map(|b| b.0)
}

fn exigent_granted(g: &Game, l: PermId) -> bool {
    crate::engine::mana::exigent_grant(g, l)
}

/// the grants on land l, one for each exile object that gave it (each ends on its own: CR 611.2a). One grant is stored
/// as itself (player, exile object), more as a list of them
fn grants(g: &Game, l: PermId) -> Vec<Val> {
    match g.perm(l).data.get(DataKey::ExigentGrant) {
        Some(Val::List(v)) if matches!(v.first(), Some(Val::List(_))) => v.clone(),
        Some(one) => vec![one.clone()],
        None => vec![],
    }
}

fn set_grants(g: &mut Game, l: PermId, mut all: Vec<Val>) {
    match all.len() {
        0 => {
            g.perm_mut(l).data.remove(DataKey::ExigentGrant);
        }
        1 => g.perm_mut(l).data.set(DataKey::ExigentGrant, all.remove(0)),
        _ => g.perm_mut(l).data.set(DataKey::ExigentGrant, Val::List(all)),
    }
}

/// the grant on every land that has it from the exile object `id` of p's: gone (the card was cast from exile)
pub fn grant_ends(g: &mut Game, p: PlayerId, id: crate::engine::exile::ExileId) {
    let key = Val::List(vec![Val::Player(p), Val::Int(id.0 as i64)]);
    // (an animated land is its creature record until it goes back)
    let lands: Vec<PermId> =
        g.players.iter().flat_map(|q| q.lands.iter().copied()).chain(g.animated.iter().map(|a| a.1)).collect();
    for l in lands {
        let mut left = grants(g, l);
        let had = left.len();
        left.retain(|x| *x != key);
        if left.len() < had {
            set_grants(g, l, left);
        }
    }
    g.bf_ver += 1;
}

/// the ability as it resolves: the card gets its permission and the land its ability, if the land is still a legal target;
/// otherwise nothing (the card stays exiled, with no permission)
pub fn grant_resolves(g: &mut Game, p: PlayerId, id: crate::engine::exile::ExileId, land: PermId) -> Res {
    // a land animated in response is the same object: its creature record
    let land = g.animated.iter().find(|a| a.2 == land).map_or(land, |a| a.1);
    let is_land =
        |g: &Game| g.players.iter().any(|q| q.lands.contains(&land)) || g.animated.iter().any(|a| a.1 == land);
    if !live(g, land) || !is_land(g) {
        crate::glog!(g, "    the target land is gone: Emrakul's ability does nothing");
        return Ok(());
    }
    if !may_target(g, p, land) {
        crate::glog!(g, "    the target land is no longer legal: Emrakul's ability does nothing");
        return Ok(());
    }
    // an opponent's land with ward: the ability is countered unless the ward is paid (the cost stays paid)
    if !crate::engine::ward::pay_ward(g, p, land)? {
        return Ok(());
    }
    g.player_mut(p).exile.set_may_cast(id);
    let mut all = grants(g, land);
    all.push(Val::List(vec![Val::Player(p), Val::Int(id.0 as i64)]));
    set_grants(g, land, all);
    g.bf_ver += 1;
    crate::glog!(
        g,
        "    {} gains \"{{T}}: Add {{C}}{{C}}\"; {} may cast Emrakul from exile",
        g.perm(land).name,
        g.player(p).name
    );
    Ok(())
}

// ================================================================== the hand ability
fn quicksilver_up(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && !x.tapped && !x.neutered && x.ability_name(&g.db) == "Quicksilver Amulet"
    })
}

/// does another card in p's hand want the mana: a nonland card p can pay for now that its deck's AI would play
/// (`card_utility`), or, at the end-of-turn window, an instant or flash card only
fn competes(g: &Game, p: PlayerId, c: CardId, at_eot: bool) -> bool {
    let s = crate::ai::brain::Situation::new(g, p);
    g.player(p).hand.iter().any(|&x| {
        let d = g.db.get(x);
        if x == c || d.land || (at_eot && !(d.instant || d.tag(Tag::Flash))) {
            return false;
        }
        let (gn, pips) = cost_of(g, p, x);
        can_pay_spell(g, p, x, gn, &pips, d.tag(Tag::Convoke))
            && (!g.cast_checks() || crate::engine::cast::castable(g, p, x, "hand"))
            && crate::ai::brain::card_utility(g, p, &s, x).is_some()
    })
}

/// the AI's use: from its real hand, with the {3} spare, only when Emrakul is far from castable (`EXIGENT_SHORT`), in the
/// end-of-turn window or its own second main phase when nothing else wants the mana, and not while a Quicksilver Amulet is
/// up (the cheaper way to put it in needs the card in hand)
fn ai_wants(g: &Game, p: PlayerId, c: CardId, post: Option<bool>) -> Option<PermId> {
    let at_eot = post.is_none();
    if !(at_eot || (post == Some(true) && g.active == Some(p))) || !can_pay(g, p, 3, "", false) {
        return None;
    }
    let (gn, pips) = cost_of(g, p, c);
    let need = (gn + pips.chars().count() as u32) as i32;
    if need - (total_mana_spell(g, p, c, false) as i32) < EXIGENT_SHORT || quicksilver_up(g, p) {
        return None;
    }
    if competes(g, p, c, at_eot) {
        return None;
    }
    ai_land(g, p)
}

fn hand_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !hand_proper(g, p).contains(&c) || needle_stops(g, EXIGENT) || !can_pay(g, p, 3, "", false) {
        return Ok(vec![]);
    }
    // a person is offered it whenever it is legal (the AI's judgement is for the AI)
    if !is_human(g, p) && (post == Some(false) || ai_wants(g, p, c, post).is_none()) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: EXIGENT_UTIL,
        label: LABEL.into(),
        act: Some(Action::Plan { f: exile_go, arg: c.0 as i64 }),
    }])
}

/// pay {3}, exile the card from the hand, and put the ability on the stack aimed at the land (the AI's choice, or a
/// person's, asked before anything is paid); the rest happens as it resolves
fn exile_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !hand_proper(g, p).contains(&c) || needle_stops(g, EXIGENT) || !can_pay(g, p, 3, "", false) {
        return Ok(false);
    }
    let land = if is_human(g, p) {
        let lands = target_lands(g, p);
        if lands.is_empty() {
            // no land p may target: nothing is paid and nothing happens (backed out, as a cancel is: `alt::run`)
            crate::glog!(g, "  {} has no land to target for Emrakul's ability", g.player(p).name);
            return Ok(true);
        }
        let labels: Vec<String> =
            lands.iter().map(|&l| legal::describe_target(g, p, crate::human::Target::Perm(l))).collect();
        let prompt = "Emrakul, the Exigent Doom: which land gains \"{T}: Add {C}{C}\"?";
        match choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? {
            Some(k) => lands[k],
            None => return Ok(false), // cancelled: nothing is paid
        }
    } else {
        let Some(l) = ai_land(g, p) else { return Ok(false) };
        l
    };
    if !pay(g, p, 3, "", false)? {
        return Ok(false);
    }
    let pl = g.player_mut(p);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(false) };
    pl.hand.remove(i);
    let id = pl.exile.add(c, None);
    crate::glog!(
        g,
        "  {} exiles {} from their hand: {} gains {{T}}: Add {{C}}{{C}}",
        g.player(p).name,
        g.db.get(c).name,
        g.perm(land).name
    );
    ability_run(g, p, None, Some(c), "target land gains {T}: Add {C}{C}", Some(4.0), Some(land), |g| {
        grant_resolves(g, p, id, land)
    })?;
    crate::engine::life::check_state(g)?;
    Ok(true)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, EXIGENT)?;
    c.self_cast = Some(self_cast);
    c.prio = Some(prio);
    c.hand_options = Some(hand_options);
    Ok(())
}
