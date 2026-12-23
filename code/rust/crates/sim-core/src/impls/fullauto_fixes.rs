//! T3a (2026-12-11): the AI side of the Full-auto source defects T2 found (`tests/cards_fullauto_verify.rs`).
//!
//! - Stroke of Genius ({X}{2}{U}) and Braingeyser ({X}{U}{U}), "Target player draws X cards": the AI casts them for itself and pays X (a person names the
//!   target and X as for any compiled target-player spell, `human::specs`).
//! - Ulamog's Dreadsire's "Ward—Sacrifice a permanent with mana value 1 or greater" (`engine::ward::pay_ward` and the checks
//!   next to it call in here, as for Valgavoth): a person chooses what to sacrifice or lets the spell or ability be
//!   countered; the AI pays with its least valuable such permanent when that is worth less than the Dreadsire, and
//!   the AI's removal (`removal::legal_targets`) and `ward_affordable` users skip one it cannot pay for; compiled targeted
//!   effects can still aim at it (proposed limit T3-WARD-DSL, open for JD, not accepted).

use crate::cards::CardDb;
use crate::engine::values::{no_sac, pval};
use crate::engine::zones::{die, sac_worth};
use crate::flow::Res;
use crate::hooks::Registry;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

/// PROVISIONAL (untuned by any sim): the AI's Stroke of Genius draws for itself with all its spare mana, keeping this many
/// cards in its library
const STROKE_AI_LIBRARY_KEEP: u32 = 5;

/// the X the AI pays for Stroke of Genius: what it has to spare, capped so five cards are left in its library
fn stroke_x(g: &Game, p: PlayerId, _c: CardId, spare: u32) -> u32 {
    spare.min((g.player(p).library.len() as u32).saturating_sub(STROKE_AI_LIBRARY_KEEP))
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Stroke of Genius")?.cast_x = Some(stroke_x);
    r.card(db, "Braingeyser")?.cast_x = Some(stroke_x); // "target player draws X cards" with no X of its own for the AI
    Ok(())
}

// ================================================================== Ulamog's Dreadsire
/// "Ward—Sacrifice a permanent with mana value 1 or greater", by name
pub const MV_SAC_WARDS: &[&str] = &["Ulamog's Dreadsire"];

/// does `m` have the mana-value sacrifice ward (a pure check): it is one of `MV_SAC_WARDS` (a copy of it too) and has not
/// lost its abilities
pub fn has_mv_sac_ward(g: &Game, m: PermId) -> bool {
    !g.perm(m).neutered && g.perm(m).cd.is_some_and(|c| MV_SAC_WARDS.contains(&&*g.db.get(c).name))
}

/// what `actor` can sacrifice to the ward on `m`: its permanents (lands and abstract Treasure, Food, Clue and Blood are not
/// among them) other than `m` with a mana value of 1 or more, on the battlefield and not phased out. A plain token has no
/// mana value; a token copy of a card has that card's (CR 707.2)
fn mv_fodder(g: &Game, actor: PlayerId, m: PermId) -> Vec<PermId> {
    g.player(actor)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            let p = g.perm(x);
            x != m && p.on_bf && !p.phased && !no_sac(g, x) && crate::engine::values::mana_value(g, x) >= 1
        })
        .collect()
}

/// the AI looks ahead (`ward_affordable`): `actor` has nothing to sacrifice to the ward on `m`
pub fn mv_ward_blocks(g: &Game, actor: PlayerId, m: PermId) -> bool {
    has_mv_sac_ward(g, m) && g.perm(m).owner != actor && mv_fodder(g, actor, m).is_empty()
}

/// `engine::ward::pay_ward`: Ward—Sacrifice a permanent with mana value 1 or greater. False: `actor` does not pay (or can't),
/// and the spell or ability is countered
pub fn mv_sac_ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    if !has_mv_sac_ward(g, m) || g.perm(m).owner == actor {
        return Ok(true);
    }
    let fod = mv_fodder(g, actor, m);
    if fod.is_empty() {
        return Ok(false);
    }
    let name = g.perm(m).cd.map_or_else(|| g.perm(m).name.to_string(), |c| g.db.get(c).name.to_string());
    let x = if crate::human::is_human(g, actor) {
        // the person may let the spell or ability be countered instead
        let labels: Vec<String> = fod
            .iter()
            .map(|&x| crate::human::legal::describe_target(g, actor, crate::human::Target::Perm(x)))
            .collect();
        let prompt = format!("{name}: ward - sacrifice a permanent with mana value 1 or greater, or it is countered");
        let Some(k) =
            crate::human::choices::choose(g, actor, "choose", &prompt, &labels, Some("let it be countered"), None)?
        else {
            return Ok(false);
        };
        fod[k]
    } else {
        // the cheapest one, and only when it is worth less than what the ward guards (Valgavoth's rule)
        let Some(x) = crate::engine::zones::min_by(&fod, |x| sac_worth(g, x)) else { return Ok(false) };
        if sac_worth(g, x) >= pval(g, m) {
            return Ok(false);
        }
        x
    };
    crate::glog!(g, "    {} sacrifices {} for ward", g.player(actor).name, g.perm(x).name);
    die(g, x, "sac")?;
    Ok(true)
}
