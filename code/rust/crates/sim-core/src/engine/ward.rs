//! Ward (rule 702.21): "Whenever this permanent becomes the target of a spell or ability an opponent controls, counter
//! that spell or ability unless that player pays [the ward cost]."
//!
//! `pay_ward` is the one place every ward is paid: ward {N} (a card's own, `CardDef::ward`, and Sheltered by Ghosts'),
//! Sauron's "sacrifice a legendary artifact or creature", Hexing Squelcher's "pay 2 life", Prismari's "pay 5 life",
//! Valgavoth's "sacrifice three nonland permanents", and "sacrifice N permanents" (lands and abstract tokens included:
//! `SAC_WARDS`, Emrakul, the Exigent Doom). It is called where a targeted effect lands on its target: every
//! removal kind (`removal::apply_removal_rest`: destroy, exile, bounce, damage, -X/-X, tuck ...), the steal effects
//! (`control::steal`), and the targeted tap effects. The AI pays when it can afford it (a spell it chose to cast at a
//! warded target was priced with the ward in `removal_options`); a person is asked.

use crate::cardcode;
use crate::engine::mana::{can_pay, pay};
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::Res;
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

/// `actor`'s spell or ability targets permanent `m`: the one call every targeted effect makes (a removal's is inside
/// `removal::apply_removal`). `m` "becomes the target" (`became_target`; a Phantasmal Image is sacrificed) and its ward
/// is paid. False if a ward on it counters the spell or ability (the effect does not happen), true if there is no ward
/// or it was paid. Targeting your own permanent never wards. A spell or ability is one object (`Game::new_object`):
/// code that runs one outside the stack and the trigger queue opens it with `Game::as_new_object`.
pub fn pay_ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    became_target(g, actor, m)?;
    ward_cost(g, actor, m)
}

/// "Whenever this becomes the target of a spell or ability an opponent controls" (Tenured Concocter, Cactarantula),
/// once for each spell or ability
pub fn became_target(g: &mut Game, actor: PlayerId, m: PermId) -> Res {
    if actor == g.perm(m).owner {
        return Ok(());
    }
    let object = i64::from(g.object.0);
    if object != 0 {
        if remembered(g, m, DataKey::AimSeen).contains(&Val::Int(object)) {
            return Ok(());
        }
        remember(g, m, DataKey::AimSeen, object);
    }
    crate::impls::bites::becomes_target(g, m, actor)?;
    crate::impls::green_cards::becomes_target(g, m, actor)
}

/// the spells and abilities a mark on m remembers (`AimSeen`, `WardSeen`): every one, because any number may target m
/// while another is still waiting to be carried out
fn remembered(g: &Game, m: PermId, key: DataKey) -> &[Val] {
    match g.perm(m).data.get(key) {
        Some(Val::List(v)) => v,
        _ => &[],
    }
}

fn remember(g: &mut Game, m: PermId, key: DataKey, object: i64) {
    let mut v = remembered(g, m, key).to_vec();
    v.push(Val::Int(object));
    g.perm_mut(m).data.set(key, Val::List(v));
}

/// `pay_ward` without "becomes the target", for the removal, which says that before anyone may protect `m`
pub(crate) fn ward_cost(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    // a Phantasmal Image is sacrificed whoever targets it, its own controller included
    if crate::impls::t6_copies::image_targeted(g, m)? && !g.perm(m).on_bf {
        return Ok(false);
    }
    let object = i64::from(g.object.0);
    let seen = actor != g.perm(m).owner && object != 0;
    if seen {
        let seen = remembered(g, m, DataKey::WardSeen);
        if seen.contains(&Val::Int(object)) {
            return Ok(true); // paid as this spell or ability targeted it
        }
        if seen.contains(&Val::Int(-object)) {
            return Ok(false);
        }
    }
    let prev = g.pay_for.take();
    let result = g.keep_object(|g| pay_ward_inner(g, actor, m));
    g.pay_for = prev;
    if seen && let Ok(paid) = result {
        remember(g, m, DataKey::WardSeen, if paid { object } else { -object });
    }
    result
}

fn pay_ward_inner(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    let owner = g.perm(m).owner;
    if actor == owner || !g.perm(m).on_bf {
        return Ok(true);
    }
    let name = g.perm(m).name;
    let countered = |g: &mut Game| {
        crate::glog!(g, "    ward counters the effect on {}", name);
        Ok(false)
    };
    // ward {N}
    let ward = own_ward(g, m) + cardcode::aura_ward(g, m);
    if ward > 0 {
        if crate::human::is_human(g, actor) {
            let prompt = format!("{}: ward {{{ward}}}: pay it or the spell or ability is countered?", shown(g, m));
            if !crate::human::mana::pay_tax_ask(g, actor, ward, "ward", Some(prompt))? {
                return countered(g);
            }
        } else {
            if !can_pay(g, actor, ward, "", false) {
                return countered(g);
            }
            pay(g, actor, ward, "", false)?;
        }
    }
    let own = !g.perm(m).neutered; // a permanent that lost its abilities has none of its card's wards
    if own && card_tag(g, m, Tag::Sauron) {
        // Sauron's ward: sacrifice a legendary artifact or creature
        let legs = ward_legends(g, actor);
        if crate::human::is_human(g, actor) && !legs.is_empty() {
            // the person may let the spell be countered instead
            let labels: Vec<String> = legs
                .iter()
                .map(|&x| crate::human::legal::describe_target(g, actor, crate::human::Target::Perm(x)))
                .collect();
            let prompt =
                format!("{}: ward - sacrifice a legendary artifact or creature, or it is countered", shown(g, m));
            let Some(k) =
                crate::human::choices::choose(g, actor, "choose", &prompt, &labels, Some("let it be countered"), None)?
            else {
                return countered(g);
            };
            die(g, legs[k], "sac")?;
        } else {
            let Some(x) = min_by(&legs, |x| pval(g, x)) else { return countered(g) };
            die(g, x, "sac")?;
        }
    }
    // --- Tiers 4/5 (krenko): Hexing Squelcher's "Ward—Pay 2 life" (on itself and its controller's other creatures)
    if !crate::impls::t45_krenko::life_ward(g, actor, m)? {
        return countered(g);
    }
    // --- scion: Prismari, the Inspiration's "Ward—Pay 5 life" (Scion as a copy of it too)
    if !crate::impls::t6_scion::prismari_ward(g, actor, m)? {
        return countered(g);
    }
    // --- Tiers 1/2 (kaalia-sythis): Valgavoth, Terror Eater's "Ward—Sacrifice three nonland permanents"
    if !crate::impls::t12_kaalia_sythis::sac_ward(g, actor, m)? {
        return countered(g);
    }
    // --- ulamog: Ulamog's Dreadsire's "Ward—Sacrifice a permanent with mana value 1 or greater"
    if !crate::impls::fullauto_fixes::mv_sac_ward(g, actor, m)? {
        return countered(g);
    }
    // "Ward—Sacrifice N permanents" (SAC_WARDS)
    if let Some(n) = sac_ward_n(g, m)
        && !pay_sac_ward(g, actor, m, n)?
    {
        return countered(g);
    }
    Ok(true)
}

/// the card's own ward {N}: none for a permanent that lost its abilities
fn own_ward(g: &Game, m: PermId) -> u32 {
    let x = g.perm(m);
    x.ability_cd().filter(|_| !x.neutered).map_or(0, |c| g.db.get(c).ward)
}

/// the name of what m shows (a land permanent has no name of its own)
fn shown(g: &Game, m: PermId) -> String {
    g.perm(m).cd.map_or_else(|| g.perm(m).name.to_string(), |c| g.db.get(c).name.to_string())
}

/// Does `m` have a ward of any kind (a pure check, nothing is paid): ward {N} (the card's own and an Aura's), Sauron's
/// "sacrifice a legendary artifact or creature", Hexing Squelcher's "pay 2 life", Prismari's "pay 5 life" and Valgavoth's
/// "sacrifice three nonland permanents": the wards `pay_ward` pays
pub fn has_ward(g: &Game, m: PermId) -> bool {
    own_ward(g, m) + cardcode::aura_ward(g, m) > 0
        || (!g.perm(m).neutered && card_tag(g, m, Tag::Sauron))
        || crate::impls::t45_krenko::has_life_ward(g, m)
        || crate::impls::t6_scion::has_life_ward(g, m)
        || crate::impls::t12_kaalia_sythis::has_sac_ward(g, m)
        || crate::impls::fullauto_fixes::has_mv_sac_ward(g, m)
        || sac_ward_n(g, m).is_some()
}

/// Can `actor` pay for a spell or ability that targets `m` (the AI's look-ahead): no ward, or one it can afford now
/// (`extra` more mana is spent first). Covers ward {N} (the card's own and an Aura's), Sauron's "sacrifice a legendary
/// artifact or creature" and Valgavoth's "sacrifice three nonland permanents", the same wards `removal::legal_targets`
/// skips; the life wards (Hexing Squelcher, Prismari) are not checked.
pub fn ward_affordable(g: &Game, actor: PlayerId, m: PermId, extra_generic: u32, pips: &str) -> bool {
    if g.perm(m).owner == actor {
        return true;
    }
    let ward = own_ward(g, m) + cardcode::aura_ward(g, m);
    if ward > 0 && !can_pay(g, actor, extra_generic + ward, pips, false) {
        return false;
    }
    if !g.perm(m).neutered && card_tag(g, m, Tag::Sauron) && ward_legends(g, actor).is_empty() {
        return false;
    }
    !crate::impls::t12_kaalia_sythis::ward_blocks(g, actor, m)
        && !sac_ward_blocks(g, actor, m)
        && !crate::impls::fullauto_fixes::mv_ward_blocks(g, actor, m)
}

// ================================================================== Ward—Sacrifice N permanents
/// The cards with "Ward—Sacrifice N permanents" (any permanents, lands and Treasure, Food, Clue and Blood tokens included),
/// by name, with N. Ulamog, the Defiler's "Ward—Sacrifice two permanents" is one more row (its code is not built yet).
/// Valgavoth's nonland version is `t12_kaalia_sythis::sac_ward`.
pub const SAC_WARDS: &[(&str, usize)] = &[("Emrakul, the Exigent Doom", 3)];

/// PROVISIONAL: what the AI counts as lost with a token it sacrifices (a Treasure is worth the most: it is mana)
const WARD_TOKEN_WORTH: [(&str, f64); 4] = [("Food", 0.3), ("Blood", 0.3), ("Clue", 0.6), ("Treasure", 1.0)];
/// PROVISIONAL: what a land the AI sacrifices to a ward counts as lost, while it keeps more than `WARD_KEEP_LANDS`
const WARD_LAND_WORTH: f64 = 1.5;
/// PROVISIONAL: the AI sacrifices no land to a ward that would leave it fewer lands than this
pub const WARD_KEEP_LANDS: usize = 4;

/// N, if m has a sacrifice-N-permanents ward
pub fn sac_ward_n(g: &Game, m: PermId) -> Option<usize> {
    if g.perm(m).neutered {
        return None;
    }
    let name = g.perm(m).ability_name(&g.db);
    SAC_WARDS.iter().find(|w| w.0 == name).map(|w| w.1)
}

/// one thing a ward can take: a permanent (a land too) or an abstract token (the engine counts Treasures, Food, Clues and
/// Blood as numbers on the player, not as permanents)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fodder {
    Perm(PermId),
    Token(&'static str),
}

fn token_count(g: &Game, p: PlayerId, kind: &str) -> u32 {
    let pl = g.player(p);
    match kind {
        "Food" => pl.foods,
        "Blood" => pl.bloods,
        "Clue" => pl.clues,
        _ => pl.treasures,
    }
}

/// every permanent p can sacrifice to a ward (lands included, a creature land once) and each token it has, one entry each
pub fn sac_fodder(g: &Game, p: PlayerId) -> Vec<Fodder> {
    let pl = g.player(p);
    let mut out: Vec<Fodder> = vec![];
    for &m in pl.perms.iter().chain(pl.lands.iter()) {
        if g.perm(m).on_bf && !g.perm(m).phased && !no_sac(g, m) && !out.contains(&Fodder::Perm(m)) {
            out.push(Fodder::Perm(m));
        }
    }
    for (kind, _) in WARD_TOKEN_WORTH {
        for _ in 0..token_count(g, p, kind).min(100) {
            out.push(Fodder::Token(kind));
        }
    }
    out
}

/// can `actor` not pay m's sacrifice ward (fewer things to sacrifice than it asks): the AI does not aim at it
pub fn sac_ward_blocks(g: &Game, actor: PlayerId, m: PermId) -> bool {
    g.perm(m).owner != actor && sac_ward_n(g, m).is_some_and(|n| sac_fodder(g, actor).len() < n)
}

pub fn fodder_name(g: &Game, actor: PlayerId, f: Fodder) -> String {
    match f {
        Fodder::Perm(x) => crate::human::legal::describe_target(g, actor, crate::human::Target::Perm(x)),
        Fodder::Token(k) => format!("a {k} token"),
    }
}

/// what the AI counts as lost with one token of this kind (a Treasure is worth the most: it is mana)
pub fn token_worth(kind: &str) -> f64 {
    WARD_TOKEN_WORTH.iter().find(|w| w.0 == kind).map_or(1.0, |w| w.1)
}

/// what the AI loses with f: a token's worth, a nonland permanent's `sac_worth`, a land's `WARD_LAND_WORTH`; and the order it
/// gives them up in (tokens, then nonland permanents, then lands: a land only while it keeps more than `WARD_KEEP_LANDS`,
/// else it comes last at a cost that makes the AI decline)
fn fodder_rank(g: &Game, actor: PlayerId, f: Fodder, lands_left: usize) -> (u8, f64) {
    match f {
        Fodder::Token(k) => (0, token_worth(k)),
        Fodder::Perm(x) if g.player(actor).lands.contains(&x) => {
            (2, WARD_LAND_WORTH + if lands_left > WARD_KEEP_LANDS { 0.0 } else { 100.0 })
        }
        Fodder::Perm(x) => (1, sac_worth(g, x)),
    }
}

/// the AI's `n` cheapest things to sacrifice (tokens, then nonland permanents, then lands) and what they cost; None if there
/// are fewer than n
fn ai_fodder(g: &Game, actor: PlayerId, n: usize) -> Option<(Vec<Fodder>, f64)> {
    let mut left = sac_fodder(g, actor);
    let mut lands_left = g.player(actor).lands.len();
    let (mut chosen, mut cost) = (vec![], 0.0);
    for _ in 0..n {
        let mut best: Option<(usize, (u8, f64))> = None;
        for (i, &f) in left.iter().enumerate() {
            let k = fodder_rank(g, actor, f, lands_left);
            if best.is_none_or(|b| k.0 < b.1.0 || (k.0 == b.1.0 && k.1 < b.1.1)) {
                best = Some((i, k));
            }
        }
        let (i, k) = best?;
        let f = left.remove(i);
        if matches!(f, Fodder::Perm(x) if g.player(actor).lands.contains(&x)) {
            lands_left -= 1;
        }
        chosen.push(f);
        cost += k.1;
    }
    Some((chosen, cost))
}

/// actor sacrifices f
fn sacrifice_fodder(g: &mut Game, actor: PlayerId, f: Fodder) -> Res {
    match f {
        Fodder::Token(k) => {
            let pl = g.player_mut(actor);
            match k {
                "Food" => pl.foods = pl.foods.saturating_sub(1),
                "Blood" => pl.bloods = pl.bloods.saturating_sub(1),
                "Clue" => pl.clues = pl.clues.saturating_sub(1),
                _ => pl.sac_treasure(),
            }
            if !g.hooks.is_empty() {
                crate::engine::hooks::fire_trigger(
                    g,
                    crate::hooks::Event::Sacrifice,
                    crate::hooks::Call::Sacrifice { p: actor, what: crate::hooks::Sacrificed::Token(k) },
                )?;
            }
        }
        Fodder::Perm(x) if g.player(actor).lands.contains(&x) && !g.is_creature(x) => {
            let cd = g.perm(x).real_card();
            let went = crate::engine::turn::remove_land(g, actor, x, Some(Zone::Gy));
            if !g.hooks.is_empty() {
                let what = crate::hooks::Call::Sacrifice { p: actor, what: crate::hooks::Sacrificed::Card(cd) };
                crate::engine::hooks::fire_trigger_for_land(g, x, crate::hooks::Event::Sacrifice, what)?;
                if went {
                    crate::engine::hooks::fire_trigger_for_land(
                        g,
                        x,
                        crate::hooks::Event::LandGy,
                        crate::hooks::Call::Cards { p: actor, cards: vec![cd] },
                    )?;
                }
            }
        }
        Fodder::Perm(x) => die(g, x, "sac")?,
    }
    Ok(())
}

/// actor sacrifices everything a ward or an annihilator trigger asked for at once (`why` for the log: "for ward", "to
/// annihilator"; CR 701.21a: sacrifice; CR 601.2h: the cost is paid as one payment, one event; CR 603.10a: a permanent that
/// leaves with the others sees them leave). One batch of its own, and the triggers wait until all have left. A Blood
/// Artist or Zulaport Cutthroat counts the deaths that happen while it is still on the battlefield (`zones::die`), so the
/// permanents that watch others die go last and see all the rest, whatever order they were picked in.
pub fn sacrifice_all(g: &mut Game, actor: PlayerId, mut chosen: Vec<Fodder>, why: &str) -> Res {
    chosen
        .sort_by_key(|f| matches!(f, Fodder::Perm(x) if card_tag(g, *x, Tag::Bartist) || card_tag(g, *x, Tag::Drain)));
    for &f in &chosen {
        crate::glog!(g, "    {} sacrifices {} {why}", g.player(actor).name, fodder_name(g, actor, f));
    }
    g.batch += 1;
    let prev_batch = g.cur_batch.replace(g.batch);
    g.resolving += 1;
    let done = chosen.iter().try_for_each(|&f| sacrifice_fodder(g, actor, f));
    g.resolving -= 1;
    g.cur_batch = prev_batch;
    done?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// Ward—Sacrifice n permanents, paid by `actor` for the spell or ability that targets m. False: it is not paid (it cannot
/// be, the person lets it be countered, or the AI judges m not worth what it would lose), so the spell or ability is
/// countered. The AI pays only when the cost is below what it values m at (`pval`), as for Valgavoth's.
fn pay_sac_ward(g: &mut Game, actor: PlayerId, m: PermId, n: usize) -> Res<bool> {
    if crate::human::is_human(g, actor) {
        let mut left = sac_fodder(g, actor);
        let mut chosen = vec![];
        for i in 0..n {
            if left.is_empty() {
                return Ok(false);
            }
            let labels: Vec<String> = left.iter().map(|&f| fodder_name(g, actor, f)).collect();
            let prompt =
                format!("{}: ward - sacrifice {n} permanents ({} of {n}), or it is countered", shown(g, m), i + 1);
            let Some(k) =
                crate::human::choices::choose(g, actor, "choose", &prompt, &labels, Some("let it be countered"), None)?
            else {
                return Ok(false);
            };
            chosen.push(left.remove(k));
        }
        sacrifice_all(g, actor, chosen, "for ward")?;
        return Ok(true);
    }
    let Some((chosen, cost)) = ai_fodder(g, actor, n) else { return Ok(false) };
    if cost >= pval(g, m) {
        return Ok(false);
    }
    sacrifice_all(g, actor, chosen, "for ward")?;
    Ok(true)
}
