//! The Garland deck's plan (`garland`: Dimir, Garland, Royal Kidnapper). Garland himself (enter: an opponent becomes
//! the monarch; whenever an opponent becomes the monarch, steal their creature for as long as they hold the crown;
//! +2/+2 and no sacrifice for creatures you control but don't own) is in `legends.rs`; this module holds what the deck
//! decides around him.
//!
//! - **Never hit the monarch.** Combat damage to the monarch makes the attacker's controller the monarch, which ends
//!   every steal. `attack_targets` removes the monarch from the players the deck attacks (unless the hit is lethal or
//!   nobody else is left).
//! - **Re-crown.** Each entry of Garland crowns a player, so the deck wants him back: `recrown_value` says what
//!   entering again is worth (a better target elsewhere than the creature held now, the crown lost, a steal that has
//!   run a full round). Rescue, Matterbending Mage, Specimen Freighter, All Aboard, Whoosh! and Unsummon read it
//!   (through `best_own_etb`, `blink_value` and `unsummon_options`); the token copies (Relm's Sketching, Echocasting
//!   Symposium) copy him when it is high.
//! - Stats for `--analyze`: `gl_*` counters (steals, rounds held, crown changes, entries, damage by stolen creatures).

use crate::engine::mana::{can_pay_price, cost_of};
use crate::engine::values::{epow, pval, untargetable};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::sym::intern;

pub const KEY: &str = "garland";
pub const GARLAND: &str = "Garland, Royal Kidnapper";

fn stat(g: &mut Game, p: PlayerId, name: &str, n: i64) {
    g.player_mut(p).stat(intern(name), n);
}

/// is permanent m Garland (the commander or a token copy of him)?
pub fn is_garland(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == GARLAND)
}

/// p's Garland on the battlefield (the real card first)
pub fn garland_of(g: &Game, p: PlayerId) -> Option<PermId> {
    let mut best = None;
    for &m in &g.player(p).perms {
        let x = g.perm(m);
        if x.on_bf && !x.phased && is_garland(g, m) && x.owner == p {
            if !x.token {
                return Some(m);
            }
            best = Some(m);
        }
    }
    best
}

/// what stealing from opponent q is worth: the value of the creature Garland's trigger would take
pub fn steal_value(g: &Game, p: PlayerId, q: PlayerId) -> f64 {
    crate::impls::legends::garland_pick(g, p, q).map_or(0.0, |t| pval(g, t))
}

/// the value of the creatures p holds through Garland now
fn held_value(g: &Game, p: PlayerId) -> f64 {
    g.garland_list.iter().filter(|x| x.0 == p && g.perm(x.1).on_bf).map(|x| pval(g, x.1)).sum()
}

/// what entering the battlefield again is worth to p's Garland (0: nothing). Crowning the monarch again does nothing,
/// so the target is another opponent: his best creature against what the steals held now are worth (they end when
/// the crown moves), plus the crown itself when we hold it, plus a full round with one holder (the extra card).
pub fn recrown_value(g: &Game, p: PlayerId) -> f64 {
    if g.player(p).key != KEY {
        return 0.0;
    }
    let mon = g.monarch;
    let cand =
        g.opps(p).filter(|&q| g.player(q).alive && Some(q) != mon).map(|q| steal_value(g, p, q)).fold(0.0, f64::max);
    if cand <= 0.0 {
        return 0.0;
    }
    let held = held_value(g, p);
    let mut v = cand - held - 1.5;
    if mon == Some(p) {
        v += 3.0; // the crown is ours: every steal is over
    }
    if g.garland_list.iter().any(|x| x.0 == p && g.round > x.3) {
        v += 1.0; // a full round with the same holder
    }
    if held == 0.0 && mon.is_some() && mon != Some(p) {
        v += 1.0; // the crown is out there and we take nothing for it
    }
    v.max(0.0)
}

// ------------------------------------------------------------------ attacks
/// the opponents p attacks: never the monarch (combat damage to it takes the crown and ends the steals), unless that
/// hit is lethal or nobody else is left
pub fn attack_targets(g: &Game, p: PlayerId, opps: Vec<PlayerId>) -> Vec<PlayerId> {
    let Some(mon) = g.monarch.filter(|&m| m != p && opps.contains(&m)) else { return opps };
    if opps.len() <= 1 || g.garland_list.iter().all(|x| x.0 != p) && garland_of(g, p).is_none() {
        return opps;
    }
    let power: i32 = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.tapped && !x.noatk && !x.sick
        })
        .map(|&m| crate::engine::damage::amount(g, Some(p), Some(m), mon, epow(g, m).max(0)))
        .sum();
    if crate::engine::life::amount_kills(g, Some(p), mon, power) {
        return opps;
    }
    opps.into_iter().filter(|&q| q != mon).collect()
}

// ------------------------------------------------------------------ casting
/// the deck's cast priority: the bounce and copy cards are held back until entering Garland again is worth it
pub fn garland_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let base = crate::ai::pool::generic_prio(g, p, c);
    let d = g.db.get(c);
    let recrown = matches!(
        &*d.name,
        "Rescue, Pepper Potts"
            | "Matterbending Mage"
            | "Specimen Freighter"
            | "Relm's Sketching"
            | "Echocasting Symposium"
            | "Whoosh!"
            | "Unsummon"
            | "Skycoach Conductor // All Aboard"
            | "Peerless Ropemaster"
    );
    if !recrown || garland_of(g, p).is_none() {
        return base;
    }
    let v = recrown_value(g, p);
    match &*d.name {
        // the creatures are bodies in their own right: a floor of the generic order, more when Garland re-enters
        "Peerless Ropemaster" => {
            if v >= 2.5 && garland_of(g, p).is_some_and(|m| g.perm(m).tapped) {
                base.max(70)
            } else {
                base
            }
        }
        "Rescue, Pepper Potts" | "Matterbending Mage" | "Specimen Freighter" | "Skycoach Conductor // All Aboard" => {
            if v >= 2.0 {
                base.max(70)
            } else {
                base
            }
        }
        // spells that exist for the re-entry
        _ => {
            if v >= 2.0 {
                66
            } else {
                0
            }
        }
    }
}

/// Unsummon (and the like) aimed at our own Garland at the end of an opponent's turn, to cast him again
pub fn unsummon_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.player(p).key != KEY {
        return Ok(vec![]);
    }
    if g.active == Some(p) {
        // our own turn, after combat: a stalled crown is moved on
        let cost = cost_of(g, p, c);
        if post != Some(true) || !can_pay_price(g, p, c, cost.generic(), cost.pips(), false) {
            return Ok(vec![]);
        }
        let Some(_) = own_turn_recrown(g, p, cost.total()) else { return Ok(vec![]) };
        let v = recrown_value(g, p);
        return Ok(vec![Opt {
            utility: v,
            label: format!("{} (bounce Garland, crown stalled)", g.db.get(c).name),
            act: Some(Action::Plan { f: unsummon_go, arg: c.0 as i64 }),
        }]);
    }
    if post.is_some() {
        return Ok(vec![]);
    }
    let Some(m) = garland_of(g, p) else { return Ok(vec![]) };
    let v = recrown_value(g, p);
    let cost = cost_of(g, p, c);
    // the mana for Unsummon and then Garland (4) must be there on our turn: untapped lands now are for Unsummon only
    if v < 2.5 || !can_pay_price(g, p, c, cost.generic(), cost.pips(), false) || g.perm(m).token {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: v,
        label: format!("{} (bounce Garland)", g.db.get(c).name),
        act: Some(Action::Plan { f: unsummon_go, arg: c.0 as i64 }),
    }])
}

fn unsummon_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some(m) = garland_of(g, p) else { return Ok(false) };
    if !g.player(p).hand.contains(&c) || untargetable(g, m) && g.perm(m).owner != p {
        return Ok(false);
    }
    let ctx = crate::state::Ctx { target: Some(m), ..crate::state::Ctx::default() };
    let cost = cost_of(g, p, c);
    crate::engine::cast::put_mana_record(g, (cost.total(), true)); // priced by the option, not taken from a source
    crate::engine::cast::cast_card(g, p, c, "hand", ctx)
}

/// (bookkeeping) Garland entered under p: cast from the hand or the command zone, or a token copy
pub fn entered(g: &mut Game, p: PlayerId, m: PermId) {
    if g.player(p).key != KEY {
        return;
    }
    stat(g, p, "gl_entries", 1);
    if g.perm(m).token {
        stat(g, p, "gl_copies", 1);
    } else {
        stat(g, p, "gl_casts", 1);
    }
}

/// (bookkeeping) the monarch changed hands
pub fn crown_moved(g: &mut Game, new: PlayerId) {
    for i in 0..g.players.len() {
        let id = g.players[i].id;
        if g.players[i].key == KEY && g.players[i].alive {
            stat(g, id, "gl_crown_changes", 1);
            if new == id {
                stat(g, id, "gl_we_monarch", 1);
            }
        }
    }
}

pub fn register(r: &mut Registry, db: &crate::cards::CardDb) -> Result<(), String> {
    r.card(db, "Unsummon")?.hand_options = Some(unsummon_options);
    Ok(())
}

/// m is a Garland under the Garland deck's seat (other decks that happen to run the card keep their old behaviour)
pub fn is_my_garland(g: &Game, m: PermId) -> bool {
    is_garland(g, m) && g.player(g.perm(m).owner).key == KEY
}

/// Peerless Ropemaster's enter trigger ("return up to one target tapped creature") in the Garland deck: our own Garland,
/// tapped from attacking, when entering again is worth it; None leaves the usual choice (an opposing tapped creature)
pub fn ropemaster_target(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    if g.player(p).key != KEY || g.perm(src).cd.is_none_or(|c| &*g.db.get(c).name != "Peerless Ropemaster") {
        return None;
    }
    let m = garland_of(g, p).filter(|&m| g.perm(m).tapped && !g.perm(m).token)?;
    (recrown_value(g, p) >= 2.5).then_some(m)
}

/// after combat on our own turn: the crown has sat with one holder for a full round (the steals are stale), entering
/// again is worth it, and the mana for the bounce spell (`spell_mana`) and Garland's own cost is there. Returns Garland.
pub fn own_turn_recrown(g: &Game, p: PlayerId, spell_mana: u32) -> Option<PermId> {
    if g.player(p).key != KEY || g.active != Some(p) {
        return None;
    }
    let m = garland_of(g, p).filter(|&m| !g.perm(m).token)?;
    let stalled = g.garland_list.iter().any(|x| x.0 == p && g.round > x.3);
    if !stalled || recrown_value(g, p) < 2.5 {
        return None;
    }
    let cost = g.perm(m).cd.map_or(4, |_| crate::engine::values::mv_of(g, m));
    (crate::engine::mana::total_mana(g, p, false) >= spell_mana + cost).then_some(m)
}
