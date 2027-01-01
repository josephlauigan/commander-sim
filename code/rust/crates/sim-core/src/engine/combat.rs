//! Combat (Python's `ais.py` "combat" section): who can block whom, splitting an attack between players, attack
//! triggers, blocks and combat damage, attack taxes and caps, planeswalker attacks, and the combat phase itself.
//!
//! The choices the heuristic AI makes here (which player to attack, which creatures stay home, chump blocks) are
//! `ai.rs`'s; the look-ahead's attack plan comes in M4.

use crate::ai;
use crate::ai::hand_key; // --- phase4-hand-off
use crate::cardcode;
use crate::cards::Types;
use crate::engine::chars::card_types;
use crate::engine::hooks::{self, fire_trigger};
use crate::engine::life::{check_state, gain, lose_life, prevents_damage};
use crate::engine::life::{mark, marked, unmark};
use crate::engine::mana::{can_pay, pay};
use crate::engine::repl;
use crate::engine::stack::{step_priority, trigger_window};
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::Res;
use crate::hooks::{Call, Event};
use crate::ids::{PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

/// does permanent m have keyword k (printed, granted until end of turn, or from a static ability)
pub fn kw(g: &Game, m: PermId, k: &str) -> bool {
    crate::dsl::has_kw(g, m, k)
}

/// does p's attacker `a` deal its excess over a blocker to the player
pub fn tramples(g: &Game, p: PlayerId, a: PermId) -> bool {
    g.player(p).trample || has(g, p, Tag::Uprising) || card_tag(g, a, Tag::Trample) || kw(g, a, "trample")
}

/// --- c3: the poison counters attacker `a` gives a player it connects with: infect (its power) and toxic N, twice with
/// double strike. 0 for a creature that deals plain damage.
pub fn poison_hit(g: &Game, a: PermId) -> i32 {
    let infect = if kw(g, a, "infect") { epow(g, a).max(0) } else { 0 };
    let n = infect.saturating_add(crate::impls::tymna_cards::toxic_of(g, a));
    n.saturating_mul(if double_strike(g, a) { 2 } else { 1 })
}

/// --- c3: how close poison brings d to losing: the share of d's remaining poison (10 minus what d has) the attackers
/// `atk` would give, 0.0 when they give none (Melira's player can't get any)
pub fn poison_share(g: &Game, d: PlayerId, atk: &[PermId]) -> f64 {
    if !crate::engine::repl::poison_ok(g, d) {
        return 0.0;
    }
    let n: i32 = atk.iter().map(|&m| poison_hit(g, m)).ssum();
    if n == 0 { 0.0 } else { n as f64 / (10 - g.player(d).poison as i32).max(1) as f64 }
}

pub fn double_strike(g: &Game, m: PermId) -> bool {
    kw(g, m, "double strike")
}

pub fn first_strike(g: &Game, m: PermId) -> bool {
    kw(g, m, "first strike") || kw(g, m, "double strike")
}

/// Fiery Emancipation: damage from pl's sources is tripled (once per copy); --- Tiers 4/5 (winota): Angrath's
/// Marauders doubles it (once per copy)
pub fn fiery(g: &Game, pl: PlayerId) -> i32 {
    // --- Tiers 4/5 (urdragon): Twinflame Tyrant doubles damage to opponents and their permanents (once per copy)
    fiery_any(g, pl).saturating_mul(2i32.saturating_pow(in_play(g, pl, crate::impls::t45_urdragon::TYRANT)))
}

/// the part of `fiery` that also applies to damage to pl and pl's own permanents
pub fn fiery_any(g: &Game, pl: PlayerId) -> i32 {
    // saturating: a runaway count of copies must not wrap (the callers multiply it saturating too)
    3i32.saturating_pow(in_play(g, pl, "Fiery Emancipation")).saturating_mul(2i32.saturating_pow(in_play(
        g,
        pl,
        "Angrath's Marauders",
    )))
}

fn in_play(g: &Game, pl: PlayerId, name: &str) -> u32 {
    g.player(pl)
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased && crate::engine::chars::abilities_on(g, m) && card_name(g, m) == Some(name))
        .count() as u32
}

fn untapped_creatures(g: &Game, q: PlayerId) -> impl Iterator<Item = PermId> + '_ {
    g.player(q).perms.iter().copied().filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased)
}

/// has m deathtouch and damage to deal with it? Zero damage is no damage: it destroys nothing (CR 702.2b, 704.5h)
pub fn deathtouch_bites(g: &Game, m: PermId) -> bool {
    deathtouch(g, m) && epow(g, m) > 0
}

/// does m have deathtouch now: its own (`Perm::dt`, which a transform or an effect may take away), or a granted
/// "deathtouch" keyword
pub fn deathtouch(g: &Game, m: PermId) -> bool {
    g.perm(m).dt || crate::engine::chars::granted_keyword(g, m, "deathtouch")
}

/// q's untapped creatures that could block attacker a, kill it and survive
pub fn good_blockers(g: &Game, q: PlayerId, a: PermId, p: PlayerId) -> Vec<PermId> {
    untapped_creatures(g, q)
        .filter(|&b| {
            can_block(g, b, a)
                && (epow(g, b).saturating_mul(fiery(g, q)) >= etgh(g, a) || deathtouch_bites(g, b))
                && !(epow(g, a).saturating_mul(fiery(g, p)) >= etgh(g, b) || deathtouch_bites(g, a))
        })
        .collect()
}

pub fn blockable(g: &Game, q: PlayerId, a: PermId) -> bool {
    untapped_creatures(g, q).any(|b| can_block(g, b, a))
}

pub fn can_block(g: &Game, b: PermId, a: PermId) -> bool {
    let (xb, xa) = (g.perm(b), g.perm(a));
    let cb = xb.cd.map(|c| g.db.get(c));
    let ca = xa.cd.map(|c| g.db.get(c));
    if cb.is_some_and(|d| d.tag(Tag::Noblock)) {
        return false;
    }
    if !g.auras.is_empty() && cardcode::locked(g, b, "pacify") {
        return false; // Arrest, Luminous Bonds
    }
    if ca.is_some_and(|d| d.has_kw("unblockable_shadow")) || cb.is_some_and(|d| d.has_kw("unblockable_shadow")) {
        return false; // shadow
    }
    if g.dsl_on {
        if kw(g, b, "cant_block") || kw(g, a, "unblockable") {
            return false;
        }
        if kw(g, a, "flying")
            && !(xb.fly || kw(g, b, "flying") || kw(g, b, "reach") || cb.is_some_and(|d| d.tag(Tag::Reach)))
        {
            return false;
        }
    }
    if cardcode::evasion_blocked(g, b, a) {
        return false;
    }
    if xa.eot_kw.contains(&"haste_blockers") && !has_haste(g, b) {
        return false; // Speed, Young Avenger: only creatures with haste can block it
    }
    if cardcode::granted_kw(g, a, "forestwalk")
        && crate::impls::lands::controlled(g, xb.owner).any(|l| crate::impls::t3_marwyn::is_forest(g, l))
    // Yavimaya: every land
    {
        return false;
    }
    if ca.is_some_and(|d| d.tag(Tag::Swampwalk))
        && crate::impls::lands::controlled(g, xb.owner).any(|l| {
            matches!(&*g.db.get(g.perm(l).card()).name, "Swamp" | "Watery Grave" | "Blood Crypt" | "Overgrown Tomb")
        })
    {
        return false; // Sheoldred, Whispering One: swampwalk
    }
    // (printed or granted, by an Aura or for the turn, whether or not a compiled ability is in the game; asked only
    // where a flyer makes it matter)
    let reach = || cb.is_some_and(|d| d.tag(Tag::Reach)) || kw(g, b, "reach");
    let (a_fly, b_fly) =
        (xa.fly && !crate::impls::cloud::loses_flying(g, a), xb.fly && !crate::impls::cloud::loses_flying(g, b));
    if a_fly && !b_fly && !reach() && !(g.player(xb.owner).elspeth_emblem && g.is_creature(b)) {
        return false;
    }
    if xa.eot_kw.contains(&"flying") && !(xb.fly || reach() || xb.eot_kw.contains(&"flying")) {
        return false; // Iron Man
    }
    if cardcode::ring_unblockable(g, b, a) {
        return false; // the Ring, level 1
    }
    if protected_from(g, a, colors_of(g, b)) {
        return false; // protection: can't be blocked by that colour
    }
    if crate::impls::tymna_cards::colour_unblockable(g, b, a) {
        return false; // Skrelv: can't be blocked by creatures of the chosen colour this turn
    }
    true
}

/// "granted or printed haste, and Lightning Greaves / Swiftfoot Boots"
pub fn has_haste(g: &Game, m: PermId) -> bool {
    if kw(g, m, "haste") || crate::impls::t12_lathril::emblem_haste(g, m) {
        return true; // --- Tiers 1/2 (lathril): Tyvar Kell's emblem
    }
    g.player(g.perm(m).owner).perms.iter().any(|&e| {
        g.perm(e).attached == Some(m) && g.perm(e).cd.is_some_and(|c| g.db.get(c).tags.str(Tag::Prot) == Some("boots"))
    })
}

/// CR 302.6: can creature m not use a {T} or {Q} ability now (its mana abilities included) because of summoning sickness?
/// True only for a creature its controller has not controlled continuously since the turn began (`sick`) that has no
/// haste of any kind (`has_haste`: printed, granted by a static ability such as The Fire Crystal's, Equipment, Lightning
/// Greaves / Swiftfoot Boots, Tyvar's emblem) and no "as though it had haste" for abilities (Shang-Chi, Tyvar Kell:
/// `t6_legends1b::ability_haste`; Thousand-Year Elixir: `t45_krenko::elixir`). A noncreature permanent never is.
/// A read: it never changes `sick`, so haste that ends this turn leaves the creature sick again.
pub fn tap_sick(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.sick
        && g.is_creature(m)
        && !has_haste(g, m)
        && !crate::impls::t6_legends1b::ability_haste(g, x.owner)
        && !crate::impls::t45_krenko::elixir(g, x.owner)
}

/// the creatures the AI would attack with now, each with its power: those that can, less the ones it keeps home for
/// their abilities
pub fn ai_attackers(g: &Game, p: PlayerId) -> Vec<(PermId, i32)> {
    let haste_all = g.player(p).haste_all;
    let mut atk: Vec<(PermId, i32)> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter_map(|m| {
            let x = g.perm(m);
            let can = g.is_creature(m) && !x.tapped && !x.phased && (!x.sick || haste_all || has_haste(g, m));
            if !can {
                return None;
            }
            let power = epow(g, m);
            ((!x.noatk || power >= 3 || vig_utility(g, p, m)) // pumped dorks attack (casual speed)
                && (power > 0 || crate::impls::eldrazi_core::must_attack(g, m)) // CR 508.1d: still has to
                && !kw(g, m, "defender") // CR 702.3b: a Wall of Omens pumped to power 3 or more still can't attack
                && !crate::impls::mine::ring_loot_decks(g, p, m))
            .then_some((m, power))
        })
        .collect();
    if !g.auras.is_empty() {
        atk.retain(|a| !cardcode::locked(g, a.0, "pacify")); // Arrest
    }
    if chasm(g, p) {
        atk.clear(); // Glacial Chasm: creatures you control can't attack
    }
    atk
}

/// (generic mana per attacker, max attackers or None) for p attacking d
pub fn attack_restrictions(g: &Game, p: PlayerId, d: PlayerId) -> (i32, Option<i32>) {
    let tax: i32 = hooks::hooked(g, Event::AttackTax)
        .iter()
        .map(|(src, imp)| (imp.attack_tax.unwrap())(g, *src, p, d).unwrap_or(0))
        .sum();
    let cap = hooks::hooked(g, Event::AttackCap)
        .iter()
        .filter_map(|(src, imp)| (imp.attack_cap.unwrap())(g, *src, p, d))
        .min();
    (tax, cap)
}

/// Ghostly Prison-style taxes and Crawlspace-style caps: attack with the best creatures that are allowed and worth
/// their tax
pub fn attack_limits(g: &mut Game, p: PlayerId, d: PlayerId, atk: Vec<PermId>) -> Res<Vec<PermId>> {
    let (tax, cap) = attack_restrictions(g, p, d);
    let mut atk = atk;
    atk.retain(|&a| !crate::impls::t0_anikthea::flyer_barred(g, a, d)); // Sandwurm Convergence
    crate::ai::guards::keep_in_library(g, p, &mut atk);
    atk.sort_by_key(|&m| -epow(g, m)); // stable
    let moc: Vec<PermId> = atk.iter().copied().filter(|&m| card_name(g, m) == Some("Master of Cruelties")).collect();
    if let Some(&mc) = moc.first()
        && atk.len() > 1
    {
        // Master of Cruelties attacks alone
        let others: i32 = atk.iter().filter(|&&m| m != mc).map(|&m| epow(g, m)).ssum();
        let life = g.player(d).life;
        atk = if life > 1 && life > others { vec![mc] } else { atk.into_iter().filter(|&m| m != mc).collect() };
    }
    if let Some(c) = cap {
        atk.truncate(c.max(0) as usize);
    }
    if tax > 0 && crate::human::is_human(g, p) {
        return human_attack_tax(g, p, d, tax, atk);
    }
    if tax > 0 {
        let worth: Vec<PermId> =
            atk.iter().copied().filter(|&m| epow(g, m) >= tax || (g.perm(m).is_cmd && epow(g, m) >= 3)).collect();
        let mut k = 0;
        while k < worth.len() && can_pay(g, p, (tax * (k as i32 + 1)) as u32, "", false) {
            k += 1;
        }
        atk = worth[..k].to_vec();
        if !atk.is_empty() {
            let total = tax * atk.len() as i32;
            if !pay(g, p, total as u32, "", false)?.checked() {
                return Ok(vec![]);
            }

            crate::glog!(g, "  {} pays {} to attack {} with {}", g.player(p).name, total, g.player(d).name, atk.len());
            g.player_mut(p).stat("attack_tax_paid", total as i64);
        }
    }
    Ok(atk)
}

/// A person's attackers into a tax: they decide whether to pay, from floating mana and untapped sources (the pool
/// has emptied since the main phase), with no "worth its tax" filter. When they can pay for all of them it is one
/// yes/no; when they can pay for only some (atk is sorted by power), they pick which creatures attack, up to what they
/// can afford; the log says when some or all don't.
fn human_attack_tax(g: &mut Game, p: PlayerId, d: PlayerId, tax: i32, atk: Vec<PermId>) -> Res<Vec<PermId>> {
    let n = atk.len();
    let k = ((crate::human::mana::available(g, p) / tax as u32) as usize).min(n);
    let taxes: Vec<String> = hooks::hooked(g, Event::AttackTax)
        .iter()
        .filter(|(src, imp)| (imp.attack_tax.unwrap())(g, *src, p, d).unwrap_or(0) > 0)
        .filter_map(|(src, _)| card_name(g, *src).map(String::from))
        .collect();
    let (who, by) = (g.player(p).name, g.player(d).name);
    let what = format!("attacking {by} ({})", taxes.join(", "));
    if k == 0 {
        crate::glog!(g, "  {who} can't pay {{{tax}}} a creature for {what}: no attack");
        return Ok(vec![]);
    }
    let atk = if k < n {
        // they can pay for only k of the n: the person picks which creatures attack
        let mut left = atk.clone();
        let mut chosen: Vec<PermId> = vec![];
        while chosen.len() < k {
            let prompt = format!(
                "Attack {by} ({}): {{{tax}}} a creature, you can pay for {k} of {n}. Which creature attacks? ({} of up to {k})",
                taxes.join(", "),
                chosen.len() + 1
            );
            match crate::human::cards::pick_perm(g, p, "choose", &prompt, &left, Some("no more attackers"))? {
                Some(m) => {
                    left.retain(|&x| x != m);
                    chosen.push(m);
                }
                None => break,
            }
            if left.is_empty() {
                break;
            }
        }
        let all = atk;
        all.into_iter().filter(|m| chosen.contains(m)).collect::<Vec<_>>()
    } else {
        atk
    };
    if atk.is_empty() {
        crate::glog!(g, "  {who} picks no attackers for {what}: no attack");
        return Ok(vec![]);
    }
    let k = atk.len();
    let what = if k < n { format!("{what} with {k} of {n} creatures") } else { format!("{what} with {n}") };
    let total = tax * k as i32;
    if !crate::human::choices::pay_tax(g, p, total as u32, &what)? {
        crate::glog!(g, "  {who} doesn't pay {{{total}}} for {what}: no attack");
        return Ok(vec![]);
    }
    g.player_mut(p).stat("attack_tax_paid", total as i64);
    Ok(atk)
}

/// --- c3: the creatures a tax (Ghostly Prison, Propaganda) or a cap (Crawlspace) kept off their defender attack
/// another opponent instead of staying home. A player facing a tax does not stop the table's whole army: the
/// creatures that cannot be paid for go at the opponent with the lowest tax (then the lowest life), the ones a good
/// blocker there would eat stay home as before. `dropped`: (the defender it was dropped from, the attacker).
fn redirect_dropped(
    g: &mut Game,
    p: PlayerId,
    dropped: &[(PlayerId, PermId)],
    kept: &mut Vec<(PlayerId, Vec<PermId>)>,
) -> Res {
    let from: Vec<PlayerId> = dropped.iter().map(|x| x.0).collect();
    let mut pool: Vec<PermId> = dropped.iter().map(|x| x.1).filter(|&m| g.perm(m).on_bf && !g.perm(m).tapped).collect();
    if pool.is_empty()
        || pool
            .iter()
            .chain(kept.iter().flat_map(|x| x.1.iter()))
            .any(|&m| card_name(g, m) == Some("Master of Cruelties"))
    {
        return Ok(()); // attacks alone: the rest stays home
    }
    pool.sort_by_key(|&m| -epow(g, m)); // stable
    pool.dedup();
    let mut targets: Vec<(i32, i32, PlayerId)> = vec![];
    for q in g.opps(p).collect::<Vec<_>>() {
        if from.contains(&q) || !g.player(q).alive || shielded(g, q) {
            continue;
        }
        let (tax, cap) = attack_restrictions(g, p, q);
        if cap.is_none() {
            targets.push((tax, g.player(q).life, q));
        }
    }
    targets.sort();
    for (tax, _, q) in targets {
        let go: Vec<PermId> = pool.iter().copied().filter(|&a| good_blockers(g, q, a, p).is_empty()).collect();
        if go.is_empty() {
            continue;
        }
        let go = if tax > 0 { attack_limits(g, p, q, go)? } else { go };
        if go.is_empty() {
            continue;
        }
        pool.retain(|m| !go.contains(m));
        crate::glog!(
            g,
            "  {} sends {} more creature(s) at {} (kept off their first defender by a tax)",
            g.player(p).name,
            go.len(),
            g.player(q).name
        );
        match kept.iter_mut().find(|x| x.0 == q) {
            Some(x) => x.1.extend(go),
            None => kept.push((q, go)),
        }
        if pool.is_empty() {
            break;
        }
    }
    Ok(())
}

/// --- c3: the power of the creatures p can send at q: all of them, but for a tax (as many as the mana pays for,
/// biggest first) or a cap on attackers
pub fn sendable_power(g: &Game, p: PlayerId, q: PlayerId, pows: &[i32]) -> i32 {
    let mut n = pows.len();
    if g.hooks.is_empty() {
        return pows.iter().copied().ssum();
    }
    let (tax, cap) = attack_restrictions(g, p, q);
    if let Some(c) = cap {
        n = n.min(c.max(0) as usize);
    }
    if tax > 0 {
        n = n.min((crate::engine::mana::total_mana(g, p, false) / tax as u32) as usize);
    }
    let mut sorted = pows.to_vec();
    sorted.sort_by_key(|&x| -x);
    sorted.iter().take(n).copied().ssum()
}

/// The AI's attackers may go at different players, as in a real game: [(defending player, attackers)]. Everything
/// starts at d; an attacker moves when that clearly helps (a player the attack can kill outright, away from a bad
/// block, a held-back attacker somewhere safe). Python's `split_attack`.
pub fn split_attack(
    g: &Game,
    p: PlayerId,
    d: PlayerId,
    atk: &[PermId],
    held: &[PermId],
) -> Vec<(PlayerId, Vec<PermId>)> {
    let others: Vec<PlayerId> = g.opps(p).filter(|&q| q != d && g.player(q).alive && !shielded(g, q)).collect();
    if others.is_empty() || (atk.is_empty() && held.is_empty()) {
        return vec![(d, atk.to_vec())];
    }
    let hooked = !g.hooks.is_empty();
    let tax = |q: PlayerId| if hooked { attack_restrictions(g, p, q).0 } else { 0 };
    let hit = |a: PermId| {
        let n = crate::engine::damage::amount(g, Some(p), Some(a), d, epow(g, a).max(0));
        n.saturating_mul(if double_strike(g, a) { 2 } else { 1 })
    };
    // `to`: where each attacker goes, in the order Python's dict keeps (attackers first, then held ones as moved)
    let mut to: Vec<(PermId, PlayerId)> = atk.iter().map(|&a| (a, d)).collect();
    let dest = |to: &[(PermId, PlayerId)], a: PermId| to.iter().find(|x| x.0 == a).map(|x| x.1);
    // of those d can't block, as few as kill it stay on d, when they can
    let mut d_kill: Vec<PermId> = atk.iter().copied().filter(|&a| !blockable(g, d, a)).collect();
    d_kill.sort_by_key(|&a| std::cmp::Reverse(hit(a)));
    let mut have = 0;
    let enough = d_kill.iter().position(|&a| {
        have += hit(a);
        crate::engine::life::amount_kills(g, Some(p), d, have)
    });
    d_kill.truncate(enough.map_or(0, |i| i + 1));
    let mut by_life = others.clone();
    by_life.sort_by_key(|&q| g.player(q).life);
    for q in by_life {
        // finish a player off
        if tax(q) > tax(d) {
            continue;
        }
        let mut free: Vec<PermId> = atk
            .iter()
            .chain(held)
            .copied()
            .filter(|&a| dest(&to, a).unwrap_or(d) == d && !blockable(g, q, a) && !d_kill.contains(&a) && hit(a) > 0)
            .collect();
        free.sort_by_key(|&a| std::cmp::Reverse(hit(a)));
        if !crate::engine::life::amount_kills(g, Some(p), q, free.iter().map(|&a| hit(a)).ssum()) {
            continue;
        }
        let mut need = 0;
        for a in free {
            if crate::engine::life::amount_kills(g, Some(p), q, need) {
                break;
            }
            match to.iter_mut().find(|x| x.0 == a) {
                Some(x) => x.1 = q,
                None => to.push((a, q)),
            }
            need += hit(a);
        }
    }
    let mut risky: Vec<PermId> =
        atk.iter().copied().filter(|&a| dest(&to, a) == Some(d) && !good_blockers(g, d, a, p).is_empty()).collect();
    risky.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
    let mut eaters: Vec<PermId> = risky.iter().flat_map(|&a| good_blockers(g, d, a, p)).collect();
    eaters.sort();
    eaters.dedup();
    let safest = |a: PermId, qs: &[PlayerId]| {
        // not blockable there first, then the biggest threat
        qs.iter().copied().max_by(|&x, &y| {
            (!blockable(g, x, a), threat(g, p, x)).partial_cmp(&(!blockable(g, y, a), threat(g, p, y))).unwrap()
        })
    };
    for &a in risky.iter().take(eaters.len()) {
        // away from a bad block (each blocker stops only one attacker)
        let safe: Vec<PlayerId> =
            others.iter().copied().filter(|&q| tax(q) <= tax(d) && good_blockers(g, q, a, p).is_empty()).collect();
        if let Some(q) = safest(a, &safe) {
            to.iter_mut().find(|x| x.0 == a).unwrap().1 = q;
        }
    }
    for &a in held {
        // held back from d: somewhere it's safe
        if dest(&to, a).is_some() {
            continue;
        }
        let safe: Vec<PlayerId> =
            others.iter().copied().filter(|&q| tax(q) == 0 && good_blockers(g, q, a, p).is_empty()).collect();
        if let Some(q) = safest(a, &safe) {
            to.push((a, q));
        }
    }
    let mut groups = vec![];
    for q in std::iter::once(d).chain(others.iter().copied()) {
        let xs: Vec<PermId> = to.iter().filter(|x| x.1 == q).map(|x| x.0).collect();
        if !xs.is_empty() {
            groups.push((q, xs));
        }
    }
    if groups.is_empty() { vec![(d, vec![])] } else { groups }
}

// ------------------------------------------------------------------ attack triggers
const ATTACK_TRIGGER_TAGS: [Tag; 7] =
    [Tag::Witchking, Tag::Archon, Tag::Titan, Tag::Tokatk, Tag::Suntitan, Tag::Necromancer, Tag::Kylox];

fn attack_imp(t: &crate::cards::Tags) -> f64 {
    for (k, v) in
        [(Tag::Archon, 7.0), (Tag::Kylox, 6.0), (Tag::Witchking, 5.0), (Tag::Necromancer, 4.0), (Tag::Suntitan, 4.0)]
    {
        if t.has(k) {
            return v;
        }
    }
    3.0
}

/// p attacked d with atk: attack triggers (once per copy: Isshin). Returns the new attacking creatures.
pub fn attack_triggers(g: &mut Game, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    crate::impls::t0_captain::note_attack(g, p, d); // Avenge, Heroic Return
    // --- Tier 3 (marwyn): who attacked this turn ("for each attacking Elf you control", Embercleave's cost)
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    if pl.attacking != Some(st) {
        pl.attackers.clear();
    }
    pl.attacking = Some(st);
    for &m in atk {
        if !pl.attackers.contains(&m) {
            pl.attackers.push(m);
        }
    }
    let inline = (has(g, p, Tag::Rabble)
        || has(g, p, Tag::Marchesa)
        || atk.iter().any(|&m| {
            let x = g.perm(m);
            ATTACK_TRIGGER_TAGS.iter().any(|&t| card_tag(g, m, t))
                || equipped(g, m, Tag::Animist)
                || ["dethrone", "battle cry", "mentor"].iter().any(|k| kw(g, m, k))
                || crate::impls::t0_zurgo::has_myriad(g, m, false)
                || (x.token && (x.ttypes.contains(&"pest") || x.data.get(DataKey::Land).is_some()))
        })
        || g.player(p)
            .perms
            .iter()
            .any(|&m| !g.perm(m).phased && (kw(g, m, "exalted") || card_name(g, m) == Some("Legion Loyalty"))))
    .then_some(p);
    let copies = hooks::listener_copies(g, Event::Attack, "attack", inline);
    let passes = 1 + copies.iter().copied().max().unwrap_or(0);
    let mut new = vec![];
    // one attack event: no queued trigger of it resolves before every pass has triggered (CR 603.3), so a creature a
    // queued trigger puts onto the battlefield (Kaalia's Angel) is not a listener of a later pass. Held only when there
    // is a later pass. The inline payloads in `attack_triggers_once` (Sun Titan, Necromancer, Kylox, ...) and run-now
    // hooks still act during their pass, before its dispatch: what they put in hears this attack (existing gap).
    let hold = passes > 1;
    if hold {
        g.resolving += 1;
    }
    let mut r = Ok(());
    for k in 0..passes {
        // each pass after the first is a repeat of the triggers
        match attack_triggers_once(g, p, atk, d, k, &copies) {
            Ok(v) => new.extend(v),
            Err(e) => {
                r = Err(e);
                break;
            }
        }
        if g.over {
            break;
        }
    }
    if hold {
        g.resolving -= 1;
    }
    r?;
    if hold && g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        g.new_attackers.clear();
        crate::engine::stack::flush_triggers(g)?;
        new.append(&mut g.new_attackers); // the attacking tokens the held triggers made
    }
    if !g.over {
        new.extend(crate::impls::t45_winota::gy_attack(g, p, atk)?); // --- Tiers 4/5 (winota): Phoenix Chick
    }
    check_state(g)?;
    // each joins the attack once: one already attacking, or handed back twice, would deal its damage again
    let mut joined = vec![];
    for x in new {
        if !atk.contains(&x) && !joined.contains(&x) && g.perm(x).tapped && g.perm(x).on_bf && g.perm(x).owner == p {
            joined.push(x);
        }
    }
    Ok(joined)
}

fn attack_triggers_once(
    g: &mut Game,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    pass: i32,
    copies: &[i32],
) -> Res<Vec<PermId>> {
    let repeat = pass > 0;
    let own_pass = copies[p.0 as usize] >= pass;
    let mut new = vec![];
    for &m in if own_pass { atk } else { &[] } {
        // (a token has no card: only what an Equipment on it triggers)
        let cd = g.perm(m).cd;
        let t = cd.map(|c| g.db.get(c).tags.clone()).unwrap_or_default();
        let name = cd.map(|c| g.db.get(c).name.to_string()).unwrap_or_default();
        let mut skip_animist = false;
        // Isshin's later passes are additional instances too: source extras apply only to the original.
        for k in 0..1 + if repeat { 0 } else { crate::engine::stack::extra_for(g, m) } {
            let (face, card) = crate::engine::zones::attack_targets(g, p, d, &t)?; // chosen as it goes on the stack
            if ATTACK_TRIGGER_TAGS.iter().any(|&k| t.has(k))
                && !trigger_window(g, p, Some(m), "attacks", Some(attack_imp(&t)))?
            {
                skip_animist |= k == 0;
                continue;
            }
            if t.has(Tag::Witchking) {
                edict(g, d, true)?;
            }
            let black = crate::cards::Colors::from_letters("B");
            if let Some(q) = face.filter(|&q| crate::engine::values::may_target_player(g, p, q, black)) {
                archon_attack(g, p, q)?;
            }
            if t.has(Tag::Titan) {
                make_tokens(
                    g,
                    p,
                    Tokens {
                        types: vec!["zombie"],
                        color: crate::engine::zones::maker_colors(&t),
                        ..Tokens::new(2, 2)
                    },
                )?;
            }
            if let Some(n) = t.int(Tag::Tokatk) {
                let att = name.starts_with("Adeline");
                let n = if att { g.opps(p).count() as u32 } else { n.max(0) as u32 };
                let color = crate::engine::zones::maker_colors(&t);
                let types = if att { vec!["human"] } else { vec!["soldier"] };
                let spec = Tokens { types, attacking: att, sick: true, lifelink: !att, color, ..Tokens::new(n, 1) };
                let made = make_tokens(g, p, spec)?;
                if att && crate::human::is_human(g, p) {
                    crate::human::gaps_t2::route_adeline(g, p, &made)?; // practice mode: one token per opponent, player or walker
                } else if att {
                    // "for each opponent, a token tapped and attacking that player or a planeswalker they control": the AI
                    // sends one token at each opponent's player (all of them went at the main defender before)
                    let opps: Vec<PlayerId> = g.opps(p).collect();
                    for (j, &t) in made.iter().enumerate() {
                        if !opps.is_empty() {
                            g.atk_targets.push((t, opps[j % opps.len()]));
                        }
                    }
                }
                new.extend(made);
            }
            if t.has(Tag::Suntitan)
                && let Some(c) = card
            {
                sun_titan_return(g, p, c)?;
            }
            if t.has(Tag::Necromancer)
                && let Some(c) = card
            {
                new.extend(cardcode::necromancer_attack(g, p, m, c)?); // an attacking token copy of a graveyard creature
            }
            if t.has(Tag::Kylox) {
                // sacrifice tokens, cast the instants and sorceries among the top X for free
                let toks: Vec<PermId> = g
                    .player(p)
                    .perms
                    .iter()
                    .copied()
                    .filter(|&x| g.perm(x).token && g.is_creature(x) && !atk.contains(&x))
                    .collect();
                let x: i32 = toks.iter().map(|&x| epow(g, x)).ssum();
                for &tk in &toks {
                    die(g, tk, "sac")?;
                }
                let n = (x.max(0) as usize).min(g.player(p).library.len());
                let top: Vec<_> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
                for c in top {
                    let d2 = g.db.get(c);
                    let spell = d2.instant || d2.sorcery;
                    let draws = d2.tags.int(Tag::Draw);
                    let (name, instant) = (d2.name.to_string(), d2.instant);
                    if spell && crate::engine::cast::pay_free_resolving(g, p, c, "copy")?.ok() {
                        // a named copy goes on the stack, where it can be countered (a counter skips the draw)
                        crate::impls::mine::cast_copy_with(g, p, None, Some(&name), instant, 4.0, &mut |g, who| {
                            match draws {
                                Some(k) => draw(g, who, k.max(0) as u32, false),
                                None => Ok(()),
                            }
                        })?;
                    }
                    g.player_mut(p).exile.push(c);
                }
            }
        }
        if !skip_animist {
            let animists: Vec<_> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&e| {
                    let x = g.perm(e);
                    x.on_bf && !x.phased && !x.neutered && x.attached == Some(m) && card_tag(g, e, Tag::Animist)
                })
                .collect();
            for e in animists {
                for _ in 0..1 + if repeat { 0 } else { crate::engine::stack::extra_for(g, e) } {
                    land_ramp(g, p, 1, true)?; // Sword of the Animist: the Equipment's trigger
                }
            }
        }
    }
    let rab = find(g, p, Tag::Rabble);
    if own_pass && !rab.is_empty() && trigger_window(g, p, Some(rab[0]), "a Citizen per attacker", None)? {
        let color = crate::engine::zones::maker_colors(&g.db.get(g.perm(rab[0]).card()).tags);
        // Rabble Rousing: one Citizen per attacker
        make_tokens(g, p, Tokens { types: vec!["citizen"], color, ..Tokens::new((rab.len() * atk.len()) as u32, 1) })?;
    }
    if g.dsl_on {
        g.new_attackers.clear();
        let fired = crate::dsl::Fired {
            attackers: atk.to_vec(),
            defender: Some(d),
            player: Some(p),
            repeat,
            ..Default::default()
        };
        crate::dsl::fire_where(g, "attack", fired, &|_, q| copies[q.0 as usize] >= pass)?;
        new.append(&mut g.new_attackers); // attacking tokens its triggers made
    }
    if own_pass {
        crate::impls::cloud::plan_milestone(g, p, atk); // the cloud deck's plan online
        new.extend(crate::impls::cloud::jocasta_attack(g, p, atk)?); // Jocasta returns from the graveyard attacking
        new.extend(cardcode::keyword_attack(g, p, atk, d)?);
        new.extend(crate::impls::t0_zurgo::attack_keywords(g, p, atk, d)?); // t0-zurgo: myriad, attack counts
    }
    if !g.hooks.is_empty() {
        g.new_attackers.clear();
        hooks::fire_trigger_where(
            g,
            Event::Attack,
            Call::Attack { p, atk: atk.to_vec(), d },
            &|g, s| copies[g.perm(s).owner.0 as usize] >= pass,
            repeat,
        )?;
        new.append(&mut g.new_attackers);
    }
    Ok(new)
}

/// Archon of Cruelty's attack trigger
pub fn archon_attack(g: &mut Game, p: PlayerId, d: PlayerId) -> Res {
    edict(g, d, false)?;
    let n = crate::engine::values::hand_count(g, d) as u64;
    if crate::human::is_human(g, d) {
        crate::engine::cast::discard_worst(g, d, 1)?; // practice mode: the person chooses the card
    } else if n > 0 {
        let i = g.rng.below(n) as usize;
        discard_index(g, d, i)?;
    }
    lose_life(g, d, 3, Some(p), "drain", None)?;
    gain(g, p, 3)?;
    draw(g, p, 1, false)
}

// ------------------------------------------------------------------ blocks and damage
/// p's attack on d: blocks, then combat damage. Returns the attackers that connected. Python's `resolve_combat`.
pub fn resolve_combat(g: &mut Game, p: PlayerId, atk: &[PermId], d: PlayerId, unbl: &[PermId]) -> Res<Vec<PermId>> {
    let mut tot = 0;
    let r = resolve_combat_inner(g, p, atk, d, unbl, &mut tot, None);
    log_attack(g, p, d, atk.len(), tot);
    r
}

/// how many of d's creatures block, from the AI's rules: kill and survive, trade, chump (Python's inline blocks)
pub fn ai_blocks(
    g: &Game,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    unbl: &[PermId],
    rng: &mut crate::rng::Rng,
) -> Vec<(PermId, PermId)> {
    let blockers: Vec<PermId> = untapped_creatures(g, d).collect();
    // --- c3: infect damage is poison counters, not life
    let life_dmg = |m: PermId| {
        if kw(g, m, "infect") { 0 } else { epow(g, m).saturating_mul(if double_strike(g, m) { 2 } else { 1 }) }
    };
    let mut incoming: i32 = atk.iter().map(|&m| life_dmg(m)).ssum();
    let (fd, fp) = (fiery(g, d), fiery(g, p));
    // --- c3: infect and toxic attackers threaten d's poison, not its life: ten counters end the game as forty life do
    let mut poison_in: i32 =
        if crate::engine::repl::poison_ok(g, d) { atk.iter().map(|&m| poison_hit(g, m)).ssum() } else { 0 };
    let poison_left = (10 - g.player(d).poison as i32).max(1) as f64;
    // Eldrazi Monument (either side): an indestructible creature is not killed by a block or by damage (the gates are
    // computed once, before any loop and before any random draw)
    let (mon_p, mon_d) = (crate::impls::marchesa::monument_live(g, p), crate::impls::marchesa::monument_live(g, d));
    let mut assign = vec![];
    let mut used: Vec<PermId> = vec![];
    let mut order = atk.to_vec();
    order.sort_by_cached_key(|&m| -epow(g, m)); // stable
    // each blocker's size and value read once: each reads the whole board, and the plan changes none of them
    let seen: indexmap::IndexMap<PermId, (i32, i32, f64)> =
        blockers.iter().map(|&b| (b, (epow(g, b), etgh(g, b), pval(g, b)))).collect();
    let (bp, bt, bv) = (|b: PermId| seen[&b].0, |b: PermId| seen[&b].1, |b: PermId| seen[&b].2);
    for a in order {
        if unbl.contains(&a) || !g.perm(a).on_bf {
            continue;
        }
        let cands: Vec<PermId> =
            blockers.iter().copied().filter(|b| !used.contains(b) && can_block(g, *b, a)).collect();
        if cands.is_empty() {
            continue;
        }
        if kw(g, a, "menace") && cands.len() < 2 {
            continue; // menace: two blockers or none
        }
        let (ap, at) = (epow(g, a), etgh(g, a));
        // wither and infect put -1/-1 counters, which kill an indestructible creature (evaluated only under a Monument)
        let counters = |m: PermId| kw(g, m, "infect") || kw(g, m, "wither");
        let counters_a = mon_d && counters(a);
        let good: Vec<PermId> = cands
            .iter()
            .copied()
            .filter(|&b| {
                ((bp(b).saturating_mul(fd) >= at || deathtouch_bites(g, b))
                    && !(mon_p && !counters(b) && indestructible(g, a)))
                    && !((ap.saturating_mul(fp) >= bt(b) || deathtouch_bites(g, a))
                        && !(mon_d && !counters_a && indestructible(g, b)))
            })
            .collect();
        // Eldrazi Monument: an indestructible blocker loses nothing and stops the damage (trample still goes through
        // by the excess, as for any blocker): no random draw
        let safe: Vec<PermId> = if mon_d && !counters_a {
            cands.iter().copied().filter(|&b| indestructible(g, b)).collect() // (-1/-1 counters would still kill it)
        } else {
            vec![]
        };
        let b = if let Some(b) = min_by(&good, bv) {
            b
        } else if let Some(b) = min_by(&safe, bv) {
            b
        } else {
            let trade: Vec<PermId> = cands
                .iter()
                .copied()
                .filter(|&b| {
                    (bp(b).saturating_mul(fd) >= at
                        || deathtouch_bites(g, b)
                        || card_name(g, b) == Some("Defiant Vanguard"))
                        && !(mon_p && !counters(b) && indestructible(g, a))
                })
                .collect();
            if !trade.is_empty() && pval(g, a) >= trade.iter().map(|&x| bv(x)).fold(f64::INFINITY, f64::min) {
                min_by(&trade, bv).unwrap()
            } else if shielded(g, d) {
                continue; // the damage is prevented anyway: no chump blocks
            } else if (ap >= 2 || poison_hit(g, a) > 0) && {
                let chump = ai::chump_prob_poison(g, d, incoming, poison_in as f64 / poison_left);
                match g.chump_policy {
                    None => rng.random() < chump,
                    Some(always) => always || chump > 0.999, // 0.999: it dies if it does not
                }
            } {
                let mut cs = cands.clone();
                // --- plan-files-3: or a plan's `commander_chumps_to_live`
                if crate::ai::plan_data::commander_chumps_to_live(g, d) && incoming < g.player(d).life {
                    cs.retain(|&x| !g.perm(x).is_cmd); // a commander that is the engine chumps only to live
                    if cs.is_empty() {
                        continue;
                    }
                }
                min_by(&cs, bv).unwrap()
            } else {
                continue;
            }
        };
        assign.push((a, b));
        used.push(b);
        incoming -= life_dmg(a).min(incoming);
        poison_in -= poison_hit(g, a).min(poison_in);
        if kw(g, a, "menace") {
            // the second blocker is spent; only the first fights
            if let Some(second) = min_by(&cands.iter().copied().filter(|&x| x != b).collect::<Vec<_>>(), bv) {
                used.push(second);
            }
        }
    }
    assign
}

fn resolve_combat_inner(
    g: &mut Game,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    unbl: &[PermId],
    tot: &mut i32,
    pending: Option<&mut Vec<DamageCombat>>,
) -> Res<Vec<PermId>> {
    step_priority(g, "attackers", Some(d), atk)?; // the declare attackers step's priority
    if g.end_combat {
        return Ok(vec![]); // Mandate of Peace: the combat phase ended
    }
    let atk: Vec<PermId> = atk.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).owner == p).collect();
    if g.over || !g.player(d).alive {
        return Ok(vec![]);
    }
    let assign = if crate::goldfish::is_inert(g, d) {
        vec![] // --- scion: an inert goldfish seat never blocks
    } else if crate::human::is_human(g, d) {
        crate::human::combat::human_blocks(g, p, &atk, d, unbl)? // the person declares blockers
    } else {
        let mut rng = std::mem::replace(&mut g.rng, crate::rng::Rng::from_u64(0));
        let mut assign = ai_blocks(g, p, &atk, d, unbl, &mut rng);
        g.rng = rng;
        crate::ai::ismcts::note_blocks(g, &atk, d, unbl, &assign); // --- phase4-search-b: the survey
        if let Some(a2) = crate::ai::ismcts::choose_blocks(g, p, &atk, d, unbl, &assign) {
            assign = a2; // --- phase4-search-b: blocks by search (AI_SEARCH_B)
        }
        crate::impls::cloud::force_blocks(g, d, &atk, unbl, &mut assign); // Magitek Scythe: must be blocked if able
        assign
    };
    resolve_blocks_inner(g, p, atk, d, assign, tot, pending)
}

/// --- phase4-search-b: p's attack on d once d's blocks are declared (`assign`): the blocks' card code, then
/// combat damage (the second half of `resolve_combat_inner`, also a block playout's start). Returns the attackers that
/// connected.
pub fn resolve_blocks(
    g: &mut Game,
    p: PlayerId,
    atk: Vec<PermId>,
    d: PlayerId,
    assign: Vec<(PermId, PermId)>,
    tot: &mut i32,
) -> Res<Vec<PermId>> {
    resolve_blocks_inner(g, p, atk, d, assign, tot, None)
}

// Every combat keeps its damage until every defender has declared blocks: damage steps belong to the whole combat.
struct DamageCombat {
    d: PlayerId,
    atk: Vec<PermId>,
    assign: Vec<(PermId, PermId)>,
    ringblk: Vec<PermId>,
    to_walker: Vec<(PermId, PermId)>,
}
/// the combat damage steps of one combat phase, and what they have done so far
struct DamageStep {
    first: bool,
    first_strikers: Vec<PermId>,
    /// (source, creature it dealt damage to), both steps together (Dread Slaver)
    hurt: Vec<(PermId, PermId)>,
}
impl DamageStep {
    fn hits(&self, g: &Game, m: PermId) -> bool {
        if self.first {
            self.first_strikers.contains(&m)
        } else {
            !self.first_strikers.contains(&m) || double_strike(g, m)
        }
    }
}

/// what the part of an attacker's damage that goes past its blocker (all of it when unblocked) was declared at. It stays
/// fixed (CR 506.4c): a planeswalker or battle that is gone takes nothing, and nothing goes to the player instead.
#[derive(Clone, Copy)]
enum Aim {
    Player,
    Walker(PermId),
    Battle(PermId),
    Nothing,
}

/// one attacker's part of a damage step, decided before any damage of the step is dealt (CR 510.1, 510.2)
struct Strike {
    combat: usize,
    a: PermId,
    b: Option<PermId>,
    /// what a deals to a creature, and to which one (its blocker, or the one damage is redirected to)
    to_b: Option<(PermId, i32)>,
    /// what the blocker deals, and to which creature
    to_a: Option<(PermId, i32)>,
    /// a's damage past its blocker, before the changes its recipient makes
    past: i32,
    aim: Aim,
    lifelink: (bool, bool),
}

/// what one damage step has dealt so far
#[derive(Default)]
struct Dealt {
    /// (source, creature, amount)
    creatures: Vec<(PermId, PermId, i32)>,
    /// creatures a deathtouch source dealt damage to
    touched: Vec<PermId>,
    /// creatures with a Pariah whose damage was redirected to them
    hosts: Vec<PermId>,
    /// sources whose Umezawa's Jitte has triggered in this step
    jitted: Vec<PermId>,
    /// (planeswalker or battle) that was dealt damage, and its defender
    objects: Vec<(PermId, usize)>,
}

/// can combat damage from `src` be dealt to the creature `to` (not fogged, not prevented, no protection)
pub(crate) fn damage_lands(g: &Game, src: PermId, to: PermId) -> bool {
    !(g.fog == Some(g.turn_stamp()) && !g.unpreventable())
        && !repl::source_prevented(g, src)
        && !repl::no_damage(g, to)
        && !crate::impls::t0_giada::combat_proof(g, to)
        && !protected_from(g, to, colors_of(g, src))
        && !cardcode::prot_vs(g, to, src)
}

/// `n` damage from `src`, a source of `from`'s, to a permanent or player of `to`'s, after the effects that change it
/// the combat damage these attackers would really deal to d, double strikers twice: for "would this attack kill"
pub(crate) fn dealt_by(g: &Game, atk: &[PermId], d: PlayerId) -> i32 {
    atk.iter()
        .map(|&a| {
            if crate::engine::damage::source_prevented(g, Some(a), true) {
                return 0;
            }
            crate::engine::damage::amount(g, Some(g.perm(a).owner), Some(a), d, epow(g, a).max(0))
                .saturating_mul(if double_strike(g, a) { 2 } else { 1 })
        })
        .ssum()
}

fn scaled(g: &Game, n: i32, src: PermId, from: PlayerId, to: PlayerId) -> i32 {
    crate::engine::damage::amount(g, Some(from), Some(src), to, n)
}

/// the creature that takes the damage meant for `m`: `m`, or the one Heroic Sacrifice sends it to
fn taker(g: &Game, m: PermId) -> PermId {
    crate::impls::t0_captain::sac_active(g, g.perm(m).owner).unwrap_or(m)
}

fn jitte_once(g: &mut Game, dealt: &mut Dealt, src: PermId) -> Res {
    if !dealt.jitted.contains(&src) {
        dealt.jitted.push(src);
        crate::impls::kr_model::jitte_hits(g, src, 1)?; // Umezawa's Jitte: once for each damage step it dealt damage in
    }
    Ok(())
}

/// `amount` combat damage from `src` to the creature `to`, dealt now: -1/-1 counters for wither and infect, else marked
/// until the step's state-based actions (CR 510.2: nothing dies before all of it is dealt)
fn hurt_creature(g: &mut Game, step: &mut DamageStep, dealt: &mut Dealt, src: PermId, to: PermId, amount: i32) -> Res {
    if amount <= 0 || !g.perm(to).on_bf {
        return Ok(());
    }
    if kw(g, src, "wither") || kw(g, src, "infect") {
        repl::put_counters(g, g.perm(src).owner, to, -amount);
    } else {
        mark(g, to, amount);
    }
    if crate::engine::life::has_deathtouch(g, src) {
        dealt.touched.push(to);
    }
    step.hurt.push((src, to));
    dealt.creatures.push((src, to, amount));
    jitte_once(g, dealt, src)?; // before anything dies
    crate::impls::t0_captain::hawk_hurt(g, src, to); // Hawkeye
    Ok(())
}

/// the decisions of one attacker: who deals how much to whom, as things stand when the step begins
fn decide_strike(
    g: &Game,
    p: PlayerId,
    combat: usize,
    c: &DamageCombat,
    a: PermId,
    step: &DamageStep,
    planned: &mut Vec<(PermId, i32)>,
) -> Res<Option<Strike>> {
    let d = c.d;
    let x = g.perm(a);
    if !x.on_bf || x.phased || x.owner != p || g.out_of_combat.contains(&a) {
        return Ok(None); // removed from combat
    }
    let blocker = c.assign.iter().find(|x| x.0 == a).map(|x| x.1);
    // a blocker that left, phased out or changed controller deals and takes nothing; its attacker stays blocked
    let b = blocker
        .filter(|&b| g.perm(b).on_bf && !g.perm(b).phased && g.perm(b).owner == d && !g.out_of_combat.contains(&b));
    let a_hits = step.hits(g, a);
    let b_hits = b.is_some_and(|b| step.hits(g, b));
    if !a_hits && !b_hits {
        return Ok(None);
    }
    let mut ap = if a_hits { epow(g, a).max(0) } else { 0 };
    if repl::source_prevented(g, a) || repl::dovin(g, a) {
        ap = 0; // Old Fat Spider's chapter II, Dovin's lock
    }
    let tr = tramples(g, p, a);
    let (mut assign_b, past) = match (blocker, b) {
        (None, _) => (0, ap),
        (Some(_), None) => (0, if tr { ap } else { 0 }),
        (Some(_), Some(b)) if !tr => {
            let _ = b;
            (ap, 0)
        }
        (Some(_), Some(b)) => {
            // trample: lethal damage to the blocker (1 with deathtouch, CR 702.2c), counting what it already has and
            // what is assigned to it in this step; the rest goes past it
            let had = marked(g, b).saturating_add(planned.iter().filter(|x| x.0 == b).map(|x| x.1).ssum());
            let mut lethal = etgh(g, b).saturating_sub(had).max(0);
            if crate::engine::life::has_deathtouch(g, a) {
                lethal = lethal.min(1);
            }
            let to_b = ap.min(lethal);
            (to_b, ap - to_b)
        }
    };
    let mut past = past;
    if let Some(b) = b {
        // --- card-models-3: Zilortha, Apex of Ikoria: a non-Human may assign its damage as though unblocked
        let whole = scaled(g, ap, a, p, d);
        let dies = whole > 0
            && (whole >= etgh(g, b).saturating_sub(marked(g, b)) || crate::engine::life::has_deathtouch(g, a))
            && damage_lands(g, a, b);
        if crate::impls::card_models3::zilortha_unblocked(g, p, a, b, dies) {
            (assign_b, past) = (0, ap);
        }
        planned.push((b, assign_b));
    }
    let strike_on = |src: PermId, to: PermId, n: i32| -> Res<Option<(PermId, i32)>> {
        if n <= 0 {
            return Ok(None);
        }
        let to = taker(g, to); // Heroic Sacrifice
        let n = if damage_lands(g, src, to) {
            crate::engine::damage::chosen_amount(g, Some(g.perm(src).owner), Some(src), g.perm(to).owner, n)?
        } else {
            0
        };
        Ok((n > 0).then_some((to, n)))
    };
    let to_b = b.map(|b| strike_on(a, b, assign_b)).transpose()?.flatten();
    let to_a = b.filter(|_| b_hits).map(|b| strike_on(b, a, epow(g, b).max(0))).transpose()?.flatten();
    let aim = match c.to_walker.iter().find(|x| x.0 == a) {
        None => Aim::Player,
        Some(&(_, w)) => {
            let y = g.perm(w);
            if !y.on_bf || y.phased {
                Aim::Nothing
            } else if y.owner == d && y.loyalty.is_some() {
                Aim::Walker(w)
            } else if y.owner == p && crate::impls::card_models3::defense(g, w) > 0 {
                Aim::Battle(w)
            } else {
                Aim::Nothing
            }
        }
    };
    let lifelink =
        (crate::engine::life::has_lifelink(g, a), b.is_some_and(|b| crate::engine::life::has_lifelink(g, b)));
    Ok(Some(Strike { combat, a, b, to_b, to_a, past, aim, lifelink }))
}

/// one combat damage step for every defender: all damage is decided, then all of it is dealt (CR 510.2), then the
/// state-based actions (deaths, planeswalkers and battles, redirected damage) happen together, then the triggers
fn resolve_damage(
    g: &mut Game,
    p: PlayerId,
    combats: &[DamageCombat],
    step: &mut DamageStep,
    last: bool,
    totals: &mut [i32],
) -> Res<Vec<PermId>> {
    let live: Vec<bool> = combats.iter().map(|c| !g.over && g.player(c.d).alive && !g.end_combat).collect();
    let mut planned = vec![];
    let mut strikes = vec![];
    for (i, c) in combats.iter().enumerate().filter(|x| live[x.0]) {
        for &a in &c.atk {
            if let Some(s) = decide_strike(g, p, i, c, a, step, &mut planned)? {
                strikes.push(s);
            }
        }
    }
    let mut conn: Vec<Vec<PermId>> = vec![vec![]; combats.len()];
    let mut judged: Vec<Vec<PermId>> = vec![vec![]; combats.len()]; // --- cloud-gaps: Judgment of Alexander
    let mut dealt = Dealt::default();
    g.resolving += 1; // combat damage is dealt at once: its triggers wait
    let batch = crate::engine::removal::batch_begin(g); // and what it kills dies at once
    let r = (|| -> Res {
        for s in &strikes {
            let i = s.combat;
            deal_strike(g, p, &combats[i], s, step, &mut dealt, &mut totals[i], &mut conn[i], &mut judged[i])?;
        }
        // "whenever this creature is dealt damage", with all of it (before anything dies)
        let mut hit: Vec<PermId> = vec![];
        for &(_, to, _) in &dealt.creatures {
            if !hit.contains(&to) {
                hit.push(to);
                let n: i32 = dealt.creatures.iter().filter(|x| x.1 == to).map(|x| x.2).ssum();
                crate::impls::t0_giada::damaged(g, to, n)?;
            }
        }
        damage_deaths(g, p, combats, step, &dealt)?;
        for (i, c) in combats.iter().enumerate().filter(|x| live[x.0]) {
            crate::impls::cloud::judgment_strike(g, c.d, &judged[i])?;
        }
        for (i, c) in combats.iter().enumerate().filter(|x| live[x.0]) {
            if last {
                for &b in &c.ringblk {
                    if g.perm(b).on_bf {
                        die(g, b, "sac")?; // the Ring, level 3: blockers are sacrificed
                    }
                }
                cardcode::vanguard_blocks(g, &c.assign)?; // Defiant Vanguard: at end of combat
                crate::impls::alela::wall_return(g, &c.assign)?; // Wall of Junk: back to its owner's hand
            }
            if !conn[i].is_empty() && has(g, p, Tag::Facebreaker) {
                let n = find(g, p, Tag::Facebreaker).len() as i32;
                add_treasure(g, p, n)?; // Professional Face-Breaker
            }
        }
        if last {
            g.blocking.clear();
            g.block_pairs.clear();
        }
        check_state(g)
    })();
    crate::engine::removal::batch_end(g, batch);
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
        check_state(g)?;
    }
    Ok(conn.concat())
}

/// deals one attacker's part of the step: its damage, its blocker's, and what their damage triggers
#[allow(clippy::too_many_arguments)]
fn deal_strike(
    g: &mut Game,
    p: PlayerId,
    c: &DamageCombat,
    s: &Strike,
    step: &mut DamageStep,
    dealt: &mut Dealt,
    tot: &mut i32,
    conn: &mut Vec<PermId>,
    judged: &mut Vec<PermId>,
) -> Res {
    let (a, d) = (s.a, c.d);
    let (la, lb) = s.lifelink;
    // what a has dealt in this step: one Cecil trigger and one lifelink event for all of it (CR 119.9, 702.15e)
    let mut total = 0;
    let mut connected = None;
    if let Some((to, n)) = s.to_b {
        hurt_creature(g, step, dealt, a, to, n)?;
        total += n;
    }
    if let (Some(b), Some((to, n))) = (s.b, s.to_a) {
        hurt_creature(g, step, dealt, b, to, n)?;
        crate::impls::newcards_b::cecil_deals(g, b, n)?; // Cecil, Dark Knight: Darkness
        crate::engine::life::lifelink(g, b, lb, n)?;
        crate::impls::common::host_dealt(g, b, n)?; // Spirit Link, The Aetherspark
    }
    let mut dmg = s.past;
    if g.fog == Some(g.turn_stamp()) && !g.unpreventable() {
        dmg = 0; // Spore Frog and other fogs
    }
    if repl::source_prevented(g, a) {
        dmg = 0;
    }
    if dmg > 0 {
        match s.aim {
            Aim::Walker(w) if damage_lands(g, a, w) => {
                let dmg = crate::engine::damage::chosen_amount(g, Some(p), Some(a), g.perm(w).owner, dmg)?;
                crate::engine::damage::lose_loyalty(g, w, dmg);
                dealt.objects.push((w, s.combat));
                *tot = tot.saturating_add(dmg);
                total = total.saturating_add(dmg);
                let l = g.perm(w).loyalty.unwrap_or(0);
                crate::glog!(g, "    {} deals {} to {} (loyalty {})", g.perm(a).name, dmg, g.perm(w).name, l);
                jitte_once(g, dealt, a)?;
            }
            Aim::Battle(w) if damage_lands(g, a, w) => {
                let dmg = crate::engine::damage::chosen_amount(g, Some(p), Some(a), g.perm(w).owner, dmg)?;
                crate::impls::card_models3::battle_mark(g, a, w, dmg); // --- card-models-3: a battle
                dealt.objects.push((w, s.combat));
                total = total.saturating_add(dmg);
                jitte_once(g, dealt, a)?;
            }
            Aim::Walker(_) | Aim::Battle(_) => {} // the damage is prevented
            Aim::Nothing => {}
            Aim::Player => {
                let before = conn.len();
                let amount = hit_player(g, p, s, d, dmg, step, dealt, tot, conn, judged)?;
                total = total.saturating_add(amount);
                connected = (conn.len() > before && amount > 0).then_some(amount);
            }
        }
    }
    // lifelink, then Cecil's Darkness (a flip here gives the other face's lifelink later)
    crate::engine::life::lifelink(g, a, la, total)?;
    crate::impls::common::host_dealt(g, a, total)?; // Spirit Link, The Aetherspark
    crate::impls::newcards_b::cecil_deals(g, a, total)?;
    if let Some(amount) = connected {
        after_connect(g, p, a, d, amount)?; // commander damage, the Army, the Ring, the Swords
    }
    Ok(())
}

/// an attacker's damage past its blocker to the defending player, with everything that redirects or prevents it and
/// everything it triggers. Returns the damage that was dealt (CR 702.15b, 903.10a: what lifelink and commander damage see)
#[allow(clippy::too_many_arguments)]
fn hit_player(
    g: &mut Game,
    p: PlayerId,
    s: &Strike,
    d: PlayerId,
    dmg: i32,
    step: &mut DamageStep,
    dealt: &mut Dealt,
    tot: &mut i32,
    conn: &mut Vec<PermId>,
    judged: &mut Vec<PermId>,
) -> Res<i32> {
    let a = s.a;
    let base = dmg;
    if base <= 0 || !g.player(d).alive {
        return Ok(0);
    }
    // redirected to a creature: Heroic Sacrifice, then Pariah. Judged with the rest of the step's damage
    let sac = crate::impls::t0_captain::sac_active(g, d);
    let host = if sac.is_some() { sac } else { crate::impls::t12_lightpaws::pariah_of(g, d).map(|x| x.1) };
    if let Some(h) = host {
        let n = if damage_lands(g, a, h) {
            crate::engine::damage::chosen_amount(g, Some(p), Some(a), g.perm(h).owner, dmg)?
        } else {
            0
        };
        if sac.is_some() {
            hurt_creature(g, step, dealt, a, h, n)?;
        } else if crate::impls::t12_lightpaws::pariah_take(g, d, n) {
            if crate::engine::life::has_deathtouch(g, a) {
                dealt.touched.push(h);
            }
            dealt.hosts.push(h);
            dealt.creatures.push((a, h, n));
            step.hurt.push((a, h));
            jitte_once(g, dealt, a)?;
            crate::impls::t0_captain::hawk_hurt(g, a, h);
        }
        return Ok(n);
    }
    // --- Tiers 1/2 (kaalia-sythis): Serra's Emissary (protection from creatures)
    if prevents_damage(g, d, Some(p)) || crate::impls::t12_kaalia_sythis::emissary_shields(g, d) {
        // protection / Glacial Chasm: no damage, lifelink, commander damage or triggers
        if crate::impls::cloud::judgment_shield(g, d, Some(p)) {
            judged.push(a); // its damage strikes back
        }
        g.player_mut(d).stat("dmg_prevented", base as i64);
        crate::glog!(g, "    {} combat damage from {} to {} is prevented", base, g.perm(a).name, g.player(d).name);
        return Ok(0);
    }
    if card_name(g, a) == Some("Szadek, Lord of Secrets") {
        // instead: +1/+1 counters, and they mill that many
        repl::put_plus(g, a, base);
        mill(g, d, base as usize)?;
        crate::glog!(g, "    Szadek: {} +1/+1 counters, {} mills {}", base, g.player(d).name, base);
        return Ok(0);
    }
    // --- c3: infect (Blightsteel Colossus, Skithiryx): poison counters instead of life loss, and still combat
    // damage dealt to the player: the "deals combat damage to a player" triggers, lifelink and commander
    // damage follow below (they were skipped for infect). No creature -1/-1 counters here: blocked damage is
    // plain damage.
    let prev = g.damage_src.replace(a);
    let r = crate::engine::life::lose_life_dealt(g, d, base, Some(p), "combat", None);
    g.damage_src = prev;
    let amount = r?;
    if amount <= 0 {
        return Ok(0);
    }
    conn.push(a);
    *tot = tot.saturating_add(amount);
    jitte_once(g, dealt, a)?; // Umezawa's Jitte: combat damage to the player
    crate::impls::tymna_cards::toxic_hit(g, a, d); // toxic: compiled, Mite tokens, granted by Skrelv
    if g.dsl_on {
        let fired = crate::dsl::Fired { attacker: Some(a), defender: Some(d), dmg: Some(amount), ..Default::default() };
        crate::dsl::fire(g, "combat_damage", fired)?;
    }
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::CombatDamage, Call::CombatDamage { p, a, d, dmg: amount })?;
        crate::impls::noncombat_damage::combat_dealt(g, p, a, d, amount)?;
    }
    if cardcode::has_combat_damage_cards(g, p, a) {
        // Insight, emblems
        let act = crate::hooks::TrigAct::CombatCards { p, a, d, dmg: amount };
        let mut t = crate::hooks::Trigger::new(p, Some(a), act);
        t.known = true;
        t.name = Some("combat damage abilities");
        crate::engine::stack::queue_triggers(g, vec![t])?;
    }
    if g.monarch == Some(d) {
        cardcode::become_monarch(g, p)?;
    }
    if card_tag(g, a, Tag::Hellkite) {
        // Hellkite Tyrant gains control of all artifacts that player controls: creatures, lands and the Treasures,
        // Food, Clues and Blood kept as counts (they are gained, not created: Visitor replaces none of them)
        crate::engine::control::steal_token_artifacts(g, p, d);
        let arts: Vec<PermId> = g
            .player(d)
            .perms
            .iter()
            .chain(&g.player(d).lands)
            .copied()
            .filter(|&x| !g.perm(x).phased && card_types(g, x).has(Types::ARTIFACT))
            .collect();
        for x in arts {
            if g.player(d).perms.contains(&x) || g.player(d).lands.contains(&x) {
                crate::impls::kr_weaponry::control_changed(g, x);
                crate::engine::control::gain_control(g, p, x, crate::engine::control::Duration::Permanent);
            }
        }
    }
    Ok(amount)
}

/// what follows an attacker's combat damage to a player once its lifelink is counted: commander damage, the Army and
/// Ring triggers, the Swords
fn after_connect(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId, amount: i32) -> Res {
    if g.perm(a).is_cmd {
        crate::engine::values::add_cmd_dmg(g, d, p, a, amount);
    }
    if g.perm(a).army {
        crate::impls::mine::army_hit_milestone(g, p); // reports: with or without Sauron out
        for _ in 0..crate::engine::values::sources(g, p, Tag::Sauron).len() {
            cardcode::ring_tempt(g, p)?; // Sauron: an Army's combat damage tempts
        }
    }
    cardcode::ring_damage(g, p, a, d)?; // the Ring, level 4: each opponent loses 3
    let swords: Vec<_> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&e| {
            let x = g.perm(e);
            x.on_bf && !x.phased && !x.neutered && x.attached == Some(a) && card_tag(g, e, Tag::Sword)
        })
        .collect();
    for e in swords {
        for _ in 0..1 + crate::engine::stack::extra_for(g, e) {
            let n = crate::engine::values::hand_count(g, d) as u64;
            if crate::human::is_human(g, d) {
                crate::engine::cast::discard_worst(g, d, 1)?; // practice mode: the person chooses the card
            } else if n > 0 {
                let i = g.rng.below(n) as usize;
                discard_index(g, d, i)?;
            }
            for l in g.player(p).lands.clone() {
                g.perm_mut(l).tapped = false;
            }
        }
    }
    Ok(())
}

/// lethal damage, deathtouch damage or no toughness left: how the step's state-based actions take `m`
fn lethal(g: &Game, touched: &[PermId], m: PermId) -> Option<&'static str> {
    let x = g.perm(m);
    if !x.on_bf || x.phased || !g.is_creature(m) {
        return None;
    }
    let tgh = etgh(g, m);
    if tgh <= 0 {
        return Some("sba");
    }
    let dmg = marked(g, m).saturating_add(crate::impls::t12_lightpaws::pariah_damage(g, m));
    ((dmg > 0 && dmg >= tgh) || touched.contains(&m)).then_some("destroy")
}

/// the state-based actions after a damage step, together (CR 704.3): creatures with lethal damage (redirected damage
/// included), planeswalkers with no loyalty, defeated battles
fn damage_deaths(g: &mut Game, p: PlayerId, combats: &[DamageCombat], step: &mut DamageStep, dealt: &Dealt) -> Res {
    let mut hit: Vec<PermId> = vec![];
    for &(_, to, _) in &dealt.creatures {
        if !hit.contains(&to) {
            hit.push(to);
        }
    }
    let mut touched = dealt.touched.clone();
    // Heroic Sacrifice's creature first: what its death gives is read before the others die
    let mut sacrificed = vec![];
    for q in 0..g.players.len() {
        let q = PlayerId(q as u8);
        if let Some(t) = crate::impls::t0_captain::sac_active(g, q)
            && hit.contains(&t)
            && let Some(cause) = lethal(g, &touched, t)
        {
            let plus = g.perm(t).plus;
            die(g, t, cause)?;
            if !g.perm(t).on_bf {
                sacrificed.push((q, t, plus));
            }
        }
    }
    loop {
        let dying: Vec<(PermId, &str)> =
            hit.iter().filter_map(|&m| lethal(g, &touched, m).map(|cause| (m, cause))).collect();
        let mut died = false;
        for (m, cause) in dying {
            if !g.perm(m).on_bf {
                continue;
            }
            for &(src, to) in &step.hurt {
                if to == m {
                    crate::impls::sephfs_cards::slaver_mark(g, src, m); // Dread Slaver
                }
            }
            die(g, m, cause)?;
            if !g.perm(m).on_bf {
                died = true;
            } else if !indestructible(g, m) {
                // regenerated or otherwise saved: the damage is removed from it
                unmark(g, m);
                touched.retain(|&x| x != m);
                crate::impls::t12_lightpaws::pariah_forgive(g, m);
            }
        }
        if !died {
            break; // (a death can lower another's toughness below its damage)
        }
    }
    // Sword of Kaldra's trigger exiles what it damaged: after the deaths (undying and dies triggers have seen them)
    for &(src, to, _) in &dealt.creatures {
        if g.perm(to).on_bf {
            cardcode::kaldra_exile(g, src, to)?;
        }
    }
    for &(w, i) in &dealt.objects {
        if !g.perm(w).on_bf {
            continue;
        }
        if g.perm(w).loyalty.is_some_and(|l| l <= 0) && g.perm(w).owner == combats[i].d {
            leave(g, w)?;
            to_zone_card(g, w, Zone::Gy);
            let name = g.perm(w).name;
            *g.player_mut(combats[i].d).lost_names.entry(name).or_insert(0) += 1;
        } else if g.perm(w).owner == p && g.perm(w).loyalty.is_none() && crate::impls::card_models3::defense(g, w) <= 0
        {
            crate::impls::card_models3::battle_defeated(g, p, w)?;
        }
    }
    for (q, t, plus) in sacrificed {
        crate::impls::t0_captain::sac_payoff(g, q, t, plus)?;
    }
    for &m in &hit {
        // Hercules: the damage dealt to him in this step, if he survived it
        let n: i32 = dealt.creatures.iter().filter(|x| x.1 == m).map(|x| x.2).ssum();
        crate::impls::t0_captain::hercules_damaged(g, m, n);
    }
    Ok(())
}

/// the combat damage of one combat phase, for every defender at once: the first-strike step when anyone has first or
/// double strike (state-based actions, triggers and priority follow it), then the regular step
fn damage_steps(g: &mut Game, p: PlayerId, combats: &[DamageCombat], totals: &mut [i32]) -> Res<Vec<PermId>> {
    let mut step = DamageStep { first: true, first_strikers: vec![], hurt: vec![] };
    let mut attackers = vec![];
    let mut blockers = vec![];
    for c in combats {
        for &a in &c.atk {
            attackers.push(a);
            if first_strike(g, a) {
                step.first_strikers.push(a);
            }
        }
        for &(a, b) in &c.assign {
            blockers.push(b);
            if first_strike(g, b) || crate::impls::t45_krenko::sting_first_strike(g, b, a) {
                step.first_strikers.push(b);
            }
            if crate::impls::t45_krenko::sting_first_strike(g, a, b) {
                step.first_strikers.push(a);
            }
        }
    }
    let split = !step.first_strikers.is_empty();
    let mut conn = vec![];
    for first in if split { &[true, false][..] } else { &[false][..] } {
        step.first = *first;
        g.step_fired.clear();
        g.blocking = blockers.clone();
        let sources = crate::impls::library_out::fblthp_sources(g, p);
        let connected = resolve_damage(g, p, combats, &mut step, !*first, totals)?;
        crate::impls::library_out::fblthp_damage_step(g, p, &sources, &connected)?;
        conn.extend(connected);
        if g.over || !g.player(p).alive || g.end_combat {
            break;
        }
        if *first && g.humans.any() {
            // CR 510.3: priority before the regular combat damage
            step_priority(g, "first_strike", None, &attackers)?;
            if g.over || !g.player(p).alive || g.end_combat {
                break;
            }
        }
    }
    g.blocking.clear();
    g.block_pairs.clear();
    Ok(conn)
}

fn log_attack(g: &mut Game, p: PlayerId, d: PlayerId, n: usize, damage: i32) {
    crate::glog!(
        g,
        "  {} attacks {} with {} creature(s): {} damage (life now {})",
        g.player(p).name,
        g.player(d).name,
        n,
        damage,
        g.player(d).life
    );
}

fn resolve_blocks_inner(
    g: &mut Game,
    p: PlayerId,
    mut atk: Vec<PermId>,
    d: PlayerId,
    mut assign: Vec<(PermId, PermId)>,
    tot: &mut i32,
    pending: Option<&mut Vec<DamageCombat>>,
) -> Res<Vec<PermId>> {
    cardcode::blocks_hooks(g, p, &atk, d, &mut assign)?; // card code that changes blocks
    for &(a, b) in &assign.clone() {
        // flanking: a blocker without flanking gets -1/-1
        if g.perm(b).on_bf && kw(g, a, "flanking") && !kw(g, b, "flanking") {
            let x = g.perm_mut(b);
            x.eot_pt = (x.eot_pt.0 - 1, x.eot_pt.1 - 1);
            if etgh(g, b) <= 0 {
                die(g, b, "sba")?;
            }
        }
    }
    g.blocking.extend(assign.iter().map(|x| x.1).filter(|b| !g.out_of_combat.contains(b)));
    g.block_pairs.extend_from_slice(&assign);
    let ringblk: Vec<PermId> =
        assign.iter().filter(|&&(a, b)| cardcode::ring_blocked(g, p, a, b)).map(|x| x.1).collect();
    let to_walker =
        if crate::human::is_human(g, p) { g.human_walker_atk.clone() } else { walker_attacks(g, p, &atk, d, &assign) };
    cardcode::defend_hooks(g, p, &mut atk, d, &mut assign)?; // Aetherize, Yawgmoth, Kor Haven, ninjutsu ...
    if g.end_combat {
        g.blocking.clear();
        g.block_pairs.clear();
        return Ok(vec![]); // --- card-models-3: Mandate of Peace, cast once the blockers were declared
    }
    g.unblocked.extend(atk.iter().copied().filter(|&a| !assign.iter().any(|x| x.0 == a)));
    crate::impls::tymna_partners::combat_trick(g, p, &atk, &assign)?; // thrasios, kraum: Blossoming Defense, Dark Endurance
    crate::impls::karn::combat_pumps(g, p, &atk, d, &assign)?; // Mishra's Factory / Foundry pumps
    crate::impls::kr_model::jitte_combat(g, p, &atk, d, &assign)?; // Umezawa's Jitte: counters used in a fight
    crate::impls::karn_cards::hellkite_pump_lethal(g, p, &atk, d, &assign, &to_walker)?; // Steel Hellkite: {2}: +1/+0
    crate::impls::kr_weaponry::weaponry_pump_lethal(g, p, &atk, d, &assign, &to_walker)?; // Thran Weaponry's loop, for lethal
    if g.humans.any() {
        step_priority(g, "blockers", Some(d), &atk)?; // practice mode: the declare blockers step's priority
        if g.end_combat {
            g.blocking.clear();
            g.block_pairs.clear();
            return Ok(vec![]);
        }
    }
    let blocker_of = |assign: &[(PermId, PermId)], a: PermId| assign.iter().find(|x| x.0 == a).map(|x| x.1);
    if !shielded(g, d)
        && !g.player(d).life_locked
        && g.db.id(TEFERIS_PROTECTION).is_some_and(|c| g.player(d).hand.contains(&c))
        && g.humans.get(d).is_none()
    {
        let unbl_dmg: Vec<(PermId, i32)> = atk
            .iter()
            .copied()
            .filter(|&a| {
                g.perm(a).on_bf
                    && blocker_of(&assign, a).is_none_or(|b| !g.perm(b).on_bf || g.perm(b).owner != d)
                    && !to_walker.iter().any(|x| x.0 == a)
            })
            .map(|a| {
                let n = crate::engine::damage::amount(g, Some(p), Some(a), d, epow(g, a).max(0));
                (a, n.saturating_mul(if double_strike(g, a) { 2 } else { 1 }))
            })
            .collect();
        let lethal = crate::engine::life::amount_kills(g, Some(p), d, unbl_dmg.iter().map(|x| x.1).ssum())
            || unbl_dmg
                .iter()
                .any(|&(a, x)| g.perm(a).is_cmd && crate::engine::values::cmd_dmg_by(g, d, p, a) + x >= 21);
        if lethal {
            last_chance(g, d)?; // lethal coming: Teferi's Protection
        }
    }
    let damage = DamageCombat { d, atk, assign, ringblk, to_walker };
    if let Some(pending) = pending {
        pending.push(damage);
        return Ok(vec![]);
    }
    damage_steps(g, p, std::slice::from_ref(&damage), std::slice::from_mut(tot))
}

/// Pool games: send unblocked attackers at d's most valuable planeswalker when that's worth more than the face
/// damage (enough to kill it, or it's near its ultimate)
pub fn walker_attacks(
    g: &Game,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    assign: &[(PermId, PermId)],
) -> Vec<(PermId, PermId)> {
    let ws: Vec<PermId> = g
        .player(d)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            !g.perm(m).phased
                && g.perm(m).loyalty.is_some_and(|l| l != 0)
                && crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER)
        })
        .collect();
    let battles = crate::impls::card_models3::battles_for(g, p, d); // --- card-models-3: the Sieges d protects
    if ws.is_empty() && battles.is_empty() {
        return vec![];
    }
    let mut free: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&a| !assign.iter().any(|x| x.0 == a) && g.perm(a).on_bf && g.perm(a).owner == p)
        .collect();
    free.sort_by_key(|&a| epow(g, a)); // stable
    if free.is_empty() {
        return vec![];
    }
    if g.player(d).life as f64 <= free.iter().map(|&a| epow(g, a)).ssum() as f64 * 1.2 {
        return vec![]; // lethal on the player instead
    }
    let mut out: Vec<(PermId, PermId)> = vec![];
    let mut order = ws;
    // the most dangerous walkers first (closest to an ultimate, then value)
    order.sort_by(|&a, &b| {
        (cardcode::ult_pressure(g, b), pval(g, b)).partial_cmp(&(cardcode::ult_pressure(g, a), pval(g, a))).unwrap()
    });
    let order: Vec<PermId> = battles.iter().copied().chain(order).collect(); // a battle first: defeating it pays off
    for w in order {
        let battle = battles.contains(&w);
        if !battle && pval(g, w) < 4.0 && cardcode::ult_pressure(g, w) < 0.6 {
            continue;
        }
        let mut need = if battle { crate::impls::card_models3::defense(g, w) } else { g.perm(w).loyalty.unwrap_or(0) };
        let wanderer = card_name(g, w) == Some("The Eternal Wanderer"); // no more than one creature can attack it
        let mut cap = if wanderer { 1 } else { 99 };
        let mut avail: Vec<PermId> = free.iter().copied().filter(|a| !out.iter().any(|x| x.0 == *a)).collect();
        if wanderer {
            avail.reverse();
        }
        let hit =
            |a: PermId| epow(g, a).saturating_mul(if double_strike(g, a) { 2 } else { 1 }).saturating_mul(fiery(g, p));
        let sent = out.len();
        for a in avail {
            if need <= 0 || cap <= 0 {
                break;
            }
            cap -= 1;
            out.push((a, w));
            need = need.saturating_sub(hit(a));
        }
        // damage past what it takes is lost: the biggest it can do without stays on the player
        let mut k = out.len();
        while k > sent {
            k -= 1;
            let without = need.saturating_add(hit(out[k].0));
            if without <= 0 {
                need = without;
                out.remove(k);
            }
        }
    }
    out
}

/// The Ozolith: at the beginning of combat on your turn, move its counters onto a creature (the Army first)
pub fn ozolith_move(g: &mut Game, p: PlayerId) {
    let k = g.player(p).ozolith_counters;
    if k == 0 || !has(g, p, Tag::Ozolith) {
        return;
    }
    let cr: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
    if cr.is_empty() {
        return;
    }
    let tgt = army_of(g, p)
        .unwrap_or_else(|| max_by(&cr, |m| if g.perm(m).noatk { 0.0 } else { 1000.0 } + epow(g, m) as f64).unwrap());
    repl::put_plus(g, tgt, k);
    g.player_mut(p).ozolith_counters = 0;
    g.player_mut(p).stat("ozolith_moves", 1);
    crate::glog!(g, "  The Ozolith moves {} counters onto {}", k, g.perm(tgt).name);
}

/// A safety cap on the combat phases of one turn (additional combat phases are otherwise unlimited: Godo + Helm of the
/// Host makes one per hasty token). Never reached in a real game; hitting it is logged.
const MAX_COMBATS: u32 = 200;

/// p's combat phase (and extra combats). Python's `combat`.
pub fn combat(g: &mut Game, p: PlayerId) -> Res {
    if crate::human::is_human(g, p) {
        crate::human::triggers_t1::ozolith_move(g, p)?; // the person picks the creature (or none)
    } else {
        ozolith_move(g, p);
    }
    g.player_mut(p).haste_all = false;
    let mut ncomb = 0;
    while ncomb < MAX_COMBATS && !g.over && g.player(p).alive {
        ncomb += 1;
        g.player_mut(p).combat_no = ncomb;
        if g.opps(p).next().is_none() {
            return Ok(());
        }
        step_priority(g, "combat", None, &[])?;
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        g.end_combat = false;
        if !g.hooks.is_empty() {
            // beginning of combat, every player's combat, before attackers (Sting, the Glinting Dagger)
            fire_trigger(g, Event::EachCombat, Call::Player { p })?;
            if g.over || !g.player(p).alive {
                return Ok(());
            }
        }
        if g.player(p).emblems.contains(&"liliana_waker") {
            // Liliana, Waker of the Dead's emblem: a creature card from a graveyard, with haste (Tier 3 Tergrid)
            crate::impls::t3_korvold::liliana_emblem(g, p)?;
            if g.over || !g.player(p).alive {
                return Ok(());
            }
        }
        if g.player(p).emblems.contains(&"tezzeret_cc") {
            // Tezzeret, Cruel Captain's emblem: three +1/+1 counters on an artifact (a noncreature one becomes a Robot)
            crate::impls::t6_godo::tez_emblem(g, p)?;
            if g.over || !g.player(p).alive {
                return Ok(());
            }
        }
        if !g.hooks.is_empty() && ncomb == 1 {
            fire_trigger(g, Event::Crew, Call::Player { p })?;
        }
        if crate::impls::t6_stax::attack_lock(g) {
            crate::glog!(g, "  creatures can't attack this turn (kicked Orim's Chant)");
            break;
        }
        let human = crate::human::is_human(g, p);
        if human && !g.hooks.is_empty() {
            // practice mode: the beginning of combat comes before attackers are declared (Ardenn moving Equipment,
            // Helm of the Host ...). The tokens its triggers make have haste: the person declares them like the rest.
            for m in cardcode::combat_start(g, p)? {
                if g.perm(m).on_bf {
                    g.perm_mut(m).sick = false;
                }
            }
        }
        let human_groups = if human {
            // practice mode: the person declares attackers (they may attack several players)
            match crate::human::combat::human_attack(g, p, ncomb)? {
                None => break,
                Some(r) => Some(r),
            }
        } else {
            None
        };
        let (mut d, mut groups) = if let Some(gs) = human_groups {
            // the main defending player (attack triggers name it)
            let mut best = gs[0].0;
            let mut n = 0;
            for (q, xs) in &gs {
                if xs.len() > n {
                    n = xs.len();
                    best = *q;
                }
            }
            (best, gs)
        } else {
            let mut atk: Vec<PermId> = ai_attackers(g, p).into_iter().map(|a| a.0).collect();
            if atk.is_empty() {
                break;
            }
            // "attacks each combat if able" (Ulamog's Crusher): in the declaration whenever it can attack
            let must: Vec<PermId> =
                atk.iter().copied().filter(|&m| crate::impls::eldrazi_core::must_attack(g, m)).collect();
            let plan = if ncomb == 1 && !crate::impls::library_out::fblthp_armed_now(g, p) {
                ai::choose_attack(g, p)?
            } else {
                None
            }; // the look-ahead's plan (M4)
            let none_plan = plan.is_some_and(|x| x.1 == "none");
            if none_plan && must.is_empty() {
                break;
            }
            let all_atk = atk.clone();
            let pool = all_atk.clone(); // every creature that could attack (Tymna's spread)
            let last_turn = g.doomed_turn == Some(p); // p loses at its end step: nothing is worth holding back
            let d = match plan {
                _ if none_plan => ai::choose_defender(g, p), // the plan holds everything back but what must attack
                Some((i, _)) => i,
                None => ai::choose_defender(g, p),
            };
            let groups = if none_plan {
                vec![(d, must.clone())]
            } else if plan.is_some_and(|x| x.1 == "all") {
                // --- plan-files-3: the plan's stay-home rules (no rules: unchanged)
                let all_atk = if last_turn { all_atk } else { crate::ai::plan_data::stay_home(g, p, all_atk, d) };
                vec![(d, all_atk)] // everything at one player
            } else {
                if ncomb == 1 && !last_turn {
                    atk = ai::filter_attackers(g, p, atk);
                }
                let pre = atk.clone();
                if !last_turn {
                    atk = ai::attack_filter(g, p, atk, d); // outside decks' own filter
                }
                let held: Vec<PermId> = pre.into_iter().filter(|m| !atk.contains(m)).collect();
                split_attack(g, p, d, &atk, &held)
            };
            let groups = crate::impls::tymna_partners::spread(g, p, groups, &pool); // thrasios, kraum only
            let mut groups = crate::impls::library_out::fblthp_groups(g, p, groups, &pool);
            if !none_plan {
                // a creature that must attack joins the declaration, and an annihilator creature that survives any block
                crate::impls::eldrazi_core::force_attackers(g, d, &mut groups, &must, &pool);
            }
            (d, groups)
        };
        let declared: Vec<PermId> = groups.iter().flat_map(|x| x.1.iter().copied()).collect();
        let mut kept = vec![];
        let mut dropped: Vec<(PlayerId, PermId)> = vec![]; // --- c3: attackers a tax or cap kept off their defender
        for (gd, xs) in groups.clone() {
            // each defending player's taxes and restrictions
            let cand0: Vec<PermId> = declared
                .iter()
                .copied()
                .filter(|m| xs.contains(m) || !groups.iter().any(|(q, ys)| *q != gd && ys.contains(m)))
                .collect();
            let mut xs = xs;
            if !g.hooks.is_empty() {
                let before = xs.clone();
                xs = attack_limits(g, p, gd, xs)?;
                if !human {
                    let (tax, cap) = attack_restrictions(g, p, gd);
                    if tax > 0 || cap.is_some() {
                        dropped.extend(before.into_iter().filter(|m| !xs.contains(m)).map(|m| (gd, m)));
                    }
                }
                if attack_restrictions(g, p, gd).0 == 0 && gd == d {
                    xs = cardcode::forced_attackers(g, p, xs, &cand0)?;
                }
                xs = cardcode::annex_life(g, p, gd, xs)?;
            }
            if !xs.is_empty() {
                kept.push((gd, xs));
            }
        }
        if !dropped.is_empty() {
            redirect_dropped(g, p, &dropped, &mut kept)?;
        }
        groups = kept;
        crate::impls::t0_zurgo::goad_attackers(g, p, &mut groups, d)?; // t0-zurgo: goaded creatures attack
        if !groups.iter().any(|x| x.0 == d)
            && let Some(first) = groups.first()
        {
            d = first.0;
        }
        let mut atk: Vec<PermId> = groups.iter().flat_map(|x| x.1.iter().copied()).collect();
        g.atk_targets = groups.iter().flat_map(|(q, xs)| xs.iter().map(move |&m| (m, *q))).collect(); // t0-zurgo
        if !g.hooks.is_empty() && !atk.is_empty() && !human {
            // beginning of combat (Helm of the Host): the AI's, after it picks its attackers (a person's fired above)
            let new = cardcode::combat_start(g, p)?;
            for m in new {
                if !atk.contains(&m) {
                    atk.push(m);
                    if let Some(gr) = groups.iter_mut().find(|x| x.0 == d) {
                        gr.1.push(m);
                    }
                    g.atk_targets.push((m, d));
                }
            }
        }
        if atk.is_empty() {
            break;
        }
        let mut unbl = vec![];
        let army = army_of(g, p);
        let st = g.turn_stamp();
        for &m in &atk {
            let x = g.perm(m);
            if x.army && equipped(g, m, Tag::Cloak) {
                unbl.push(m);
            }
            if x.data.get(DataKey::Unbl) == Some(&Val::Stamp(st)) {
                unbl.push(m); // Rogue's Passage, activated by a person
            }
            if g.player(p).unbl_all == Some(st) {
                unbl.push(m); // Venser, the Sojourner's -1
            }
        }
        if let Some(a) = army
            && !human
            && atk.contains(&a)
            && !unbl.contains(&a)
            && epow(g, a) >= 5
        {
            let cands: Vec<_> = g
                .player(p)
                .lands
                .iter()
                .copied()
                .filter(|&l| g.db.get(g.perm(l).card()).tag(Tag::Passage) && !g.perm(l).tapped)
                .collect();
            let mut passage = None;
            for l in cands {
                let name = g.db.get(g.perm(l).card()).name.to_string();
                if !blocked(g, p, &name) {
                    passage = Some(l);
                    break;
                }
            }
            if let Some(l) = passage {
                g.perm_mut(l).tapped = true;
                if can_pay(g, p, 4, "", false) && pay(g, p, 4, "", false)?.checked() {
                    unbl.push(a);
                } else {
                    g.perm_mut(l).tapped = false;
                }
            }
        }
        for &m in &atk {
            if !(g.perm(m).vig || kw(g, m, "vigilance")) {
                g.perm_mut(m).tapped = true;
                crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
                crate::impls::t3_marwyn::on_tapped(g, m)?; // --- Tier 3 (marwyn): Dionus, Legolas
            }
        }
        g.out_of_combat.clear();
        g.unblocked.clear();
        g.in_combat = atk.clone();
        let new = attack_triggers(g, p, &atk, d)?; // once for the whole attack, naming the main defender
        atk.extend(&new);
        g.in_combat.extend(new.iter().copied()); // newly attacking tokens; a regenerated attacker stays out
        crate::impls::t0_zurgo::route_new_attackers(g, p, &atk, &new, d, &mut groups)?; // t0-zurgo: tokens attack their own player
        cardcode::ring_attack(g, p, &atk)?; // the Ring, level 2: loot
        cardcode::hand_attack(g, p, &atk, d)?;
        if g.over || !groups.iter().any(|x| g.player(x.0).alive) {
            g.in_combat.clear();
            g.unblocked.clear();
            continue;
        }
        let mut conn = vec![];
        g.blocking.clear();
        g.block_pairs.clear();
        let r = (|| -> Res {
            // every defending player declares blocks, then all combat damage is dealt together (CR 509.1, 510.2)
            let mut pending = vec![];
            let mut declared = vec![]; // (defender, attackers, its place in `pending`)
            for (gd, xs) in &groups {
                if g.over || !g.player(p).alive || !g.player(*gd).alive || g.end_combat {
                    continue;
                }
                let at = pending.len();
                resolve_combat_inner(g, p, xs, *gd, &unbl, &mut 0, Some(&mut pending))?;
                declared.push((*gd, xs.len(), (pending.len() > at).then_some(at)));
            }
            let mut totals = vec![0; pending.len()];
            conn.extend(damage_steps(g, p, &pending, &mut totals)?);
            for (gd, n, at) in declared {
                log_attack(g, p, gd, n, at.map_or(0, |i| totals[i]));
            }
            Ok(())
        })();
        let r = r.and_then(|_| crate::impls::t0_zurgo::end_of_combat(g, p)); // t0-zurgo: myriad tokens are exiled
        let r = r.and_then(|_| crate::impls::kr_weaponry::end_of_combat(g, p)); // Thran Weaponry: a held-back Key ends the pump
        g.in_combat.clear();
        g.unblocked.clear();
        if g.end_combat {
            g.end_combat = false; // the attackers and blockers are out of combat; later combat phases still happen
            g.blocking.clear();
            g.block_pairs.clear();
        }
        r?;
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        if g.player(p).extra_combats > 0 {
            // extra combat phases granted by card abilities
            g.player_mut(p).extra_combats -= 1;
            untap_creatures(g, p);
            continue;
        }
        if !human && crate::impls::t3_lines::assault_again(g, p, ncomb, &conn)? {
            untap_creatures(g, p); // --- t3 lines: Aggravated Assault for the Tier 3 Aurelia deck
            continue;
        }
        break;
    }
    if ncomb >= MAX_COMBATS {
        crate::glog!(g, "  combat cap of {} phases reached", MAX_COMBATS);
        g.player_mut(p).extra_combats = 0;
    }
    g.end_combat = false;
    let pl = g.player_mut(p);
    pl.haste_all = false;
    pl.trample = false;
    Ok(())
}

/// --- casual speed: an outside deck's utility creature (a mana ability or an engine kept home) with vigilance
/// attacks: attacking doesn't tap it, so it still taps for mana and blocks (Giada, Font of Hope: 2/2 flying,
/// vigilance, lifelink, never attacked)
fn vig_utility(g: &Game, p: PlayerId, m: PermId) -> bool {
    !ai::is_main(hand_key(g, p)) && (g.perm(m).vig || kw(g, m, "vigilance"))
}

fn untap_creatures(g: &mut Game, p: PlayerId) {
    for m in g.player(p).perms.clone() {
        if g.is_creature(m) {
            g.perm_mut(m).tapped = false;
        }
    }
}

/// an activated ability of `name` is shut off by Disruptor Flute (counts it for the reports)
pub fn blocked(g: &mut Game, p: PlayerId, name: &str) -> bool {
    if stopped(g, name) {
        g.player_mut(p).stat("flute_blocked", 1);
        return true;
    }
    false
}
