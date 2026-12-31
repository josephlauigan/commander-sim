//! Combat (Python's `ais.py` "combat" section): who can block whom, splitting an attack between players, attack
//! triggers, blocks and combat damage, attack taxes and caps, planeswalker attacks, and the combat phase itself.
//!
//! The choices the heuristic AI makes here (which player to attack, which creatures stay home, chump blocks) are
//! `ai.rs`'s; the look-ahead's attack plan comes in M4.

use crate::ai;
use crate::ai::hand_key; // --- phase4-hand-off
use crate::cardcode;
use crate::cards::Types;
use crate::engine::hooks::{self, fire_trigger};
use crate::engine::life::{check_state, gain, lose_life, prevents_damage};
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

/// the damage a creature deals to another creature in its damage steps, [first step, second step]: `total` is its power
/// times its strikes. With double strike (`ds`, an even `total`) it strikes twice with half each, unless the first hit
/// removes its foe (`kills_first(first)`: lethal damage to a creature that is not indestructible, deathtouch, or counters
/// that take its toughness to 0), which leaves nothing for the second step. `scale` turns an amount into what is dealt
/// (Fiery Emancipation, Stagger, Gisela).
fn strikes(total: i32, ds: bool, kills_first: impl Fn(i32) -> bool, scale: impl Fn(i32) -> i32) -> [i32; 2] {
    if ds && total > 0 && total % 2 == 0 {
        let first = scale(total / 2);
        [first, if kills_first(first) { 0 } else { first }]
    } else {
        [scale(total), 0]
    }
}

/// adds `dmg` to the lifelink gains of one attacker: one, or one for each of its two damage steps
fn carry(c: &mut [i32; 2], dmg: i32, twice: bool) {
    if twice {
        c[0] = c[0].saturating_add(dmg / 2);
        c[1] = c[1].saturating_add(dmg / 2);
    } else {
        c[0] = c[0].saturating_add(dmg);
    }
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
    let count = |name: &str| {
        g.player(pl)
            .perms
            .iter()
            .filter(|&&m| !g.perm(m).phased && !g.perm(m).neutered && card_name(g, m) == Some(name))
            .count() as u32
    };
    // --- Tiers 4/5 (urdragon): Twinflame Tyrant doubles it too (once per copy)
    // saturating: a runaway count of copies must not wrap (the callers multiply it saturating too)
    3i32.saturating_pow(count("Fiery Emancipation"))
        .saturating_mul(2i32.saturating_pow(count("Angrath's Marauders")))
        .saturating_mul(2i32.saturating_pow(count(crate::impls::t45_urdragon::TYRANT)))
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
        && g.player(xb.owner).lands.iter().any(|&l| crate::impls::t3_marwyn::is_forest(g, l))
    // Yavimaya: every land
    {
        return false;
    }
    if ca.is_some_and(|d| d.tag(Tag::Swampwalk))
        && g.player(xb.owner).lands.iter().any(|&l| {
            matches!(&*g.db.get(g.perm(l).card()).name, "Swamp" | "Watery Grave" | "Blood Crypt" | "Overgrown Tomb")
        })
    {
        return false; // Sheoldred, Whispering One: swampwalk
    }
    let reach = cb.is_some_and(|d| d.tag(Tag::Reach));
    let (a_fly, b_fly) =
        (xa.fly && !crate::impls::cloud::loses_flying(g, a), xb.fly && !crate::impls::cloud::loses_flying(g, b));
    if a_fly && !b_fly && !reach && !(g.player(xb.owner).elspeth_emblem && g.is_creature(b)) {
        return false;
    }
    if xa.eot_kw.contains(&"flying") && !(xb.fly || reach || xb.eot_kw.contains(&"flying")) {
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
            if !pay(g, p, total as u32, "", false)? {
                return Ok(vec![]); // the tax unpaid: no attack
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
    let hit =
        |a: PermId| epow(g, a).saturating_mul(if double_strike(g, a) { 2 } else { 1 }).saturating_mul(fiery(g, p));
    // `to`: where each attacker goes, in the order Python's dict keeps (attackers first, then held ones as moved)
    let mut to: Vec<(PermId, PlayerId)> = atk.iter().map(|&a| (a, d)).collect();
    let dest = |to: &[(PermId, PlayerId)], a: PermId| to.iter().find(|x| x.0 == a).map(|x| x.1);
    let d_kill: Vec<PermId> = atk.iter().copied().filter(|&a| !blockable(g, d, a)).collect();
    let d_dies = d_kill.iter().map(|&a| hit(a)).ssum() >= g.player(d).life;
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
            .filter(|&a| {
                dest(&to, a).unwrap_or(d) == d && !blockable(g, q, a) && !(d_dies && d_kill.contains(&a)) && hit(a) > 0
            })
            .collect();
        free.sort_by_key(|&a| std::cmp::Reverse(hit(a)));
        if free.iter().map(|&a| hit(a)).ssum() < g.player(q).life {
            continue;
        }
        let mut need = 0;
        for a in free {
            if need >= g.player(q).life {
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
    Ok(new.into_iter().filter(|&x| g.perm(x).tapped && g.perm(x).on_bf && g.perm(x).owner == p).collect())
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
        let Some(c) = g.perm(m).cd else { continue };
        let t = g.db.get(c).tags.clone();
        let name = g.db.get(c).name.to_string();
        let mut skip_animist = false;
        // Isshin's later passes are additional instances too: source extras apply only to the original.
        for k in 0..1 + if repeat { 0 } else { crate::engine::stack::extra_for(g, m) } {
            if ATTACK_TRIGGER_TAGS.iter().any(|&k| t.has(k))
                && !trigger_window(g, p, Some(m), "attacks", Some(attack_imp(&t)))?
            {
                skip_animist |= k == 0;
                continue;
            }
            if t.has(Tag::Witchking) {
                edict(g, d, true)?;
            }
            if t.has(Tag::Archon) && g.player(d).alive {
                archon_attack(g, p, d)?;
            }
            if t.has(Tag::Titan) {
                make_tokens(g, p, Tokens::new(2, 2))?;
            }
            if let Some(n) = t.int(Tag::Tokatk) {
                let att = name.starts_with("Adeline");
                let n = if att { g.opps(p).count() as u32 } else { n.max(0) as u32 };
                let made =
                    make_tokens(g, p, Tokens { attacking: att, sick: !att, lifelink: !att, ..Tokens::new(n, 1) })?;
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
            if t.has(Tag::Suntitan) {
                sun_titan(g, p, m)?;
            }
            if t.has(Tag::Necromancer) {
                new.extend(cardcode::necromancer_attack(g, p, m)?); // an attacking token copy of a graveyard creature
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
                    if d2.instant || d2.sorcery {
                        let draws = d2.tags.int(Tag::Draw);
                        let (name, instant) = (d2.name.to_string(), d2.instant);
                        // a named copy goes on the stack, where it can be countered (a counter skips the draw)
                        crate::impls::mine::cast_copy_with(
                            g,
                            p,
                            None,
                            Some(&name),
                            instant,
                            4.0,
                            &mut |g| match draws {
                                Some(k) => draw(g, p, k.max(0) as u32, false),
                                None => Ok(()),
                            },
                        )?;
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
        make_tokens(g, p, Tokens::new((rab.len() * atk.len()) as u32, 1))?; // Rabble Rousing: one Citizen per attacker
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
    let d = if crate::human::is_human(g, p) {
        crate::human::choices::target_opponent(g, p, "Archon of Cruelty attacks")? // the person picks the opponent
    } else {
        d
    };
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
    crate::glog!(
        g,
        "  {} attacks {} with {} creature(s): {} damage (life now {})",
        g.player(p).name,
        g.player(d).name,
        atk.len(),
        tot,
        g.player(d).life
    );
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
    order.sort_by_key(|&m| -epow(g, m)); // stable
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
                ((epow(g, b).saturating_mul(fd) >= at || deathtouch_bites(g, b))
                    && !(mon_p && !counters(b) && indestructible(g, a)))
                    && !((ap.saturating_mul(fp) >= etgh(g, b) || deathtouch_bites(g, a))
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
        let b = if let Some(b) = min_by(&good, |x| pval(g, x)) {
            b
        } else if let Some(b) = min_by(&safe, |x| pval(g, x)) {
            b
        } else {
            let trade: Vec<PermId> = cands
                .iter()
                .copied()
                .filter(|&b| {
                    (epow(g, b).saturating_mul(fd) >= at
                        || deathtouch_bites(g, b)
                        || card_name(g, b) == Some("Defiant Vanguard"))
                        && !(mon_p && !counters(b) && indestructible(g, a))
                })
                .collect();
            if !trade.is_empty() && pval(g, a) >= trade.iter().map(|&x| pval(g, x)).fold(f64::INFINITY, f64::min) {
                min_by(&trade, |x| pval(g, x)).unwrap()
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
                min_by(&cs, |x| pval(g, x)).unwrap()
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
            if let Some(second) = min_by(&cands.iter().copied().filter(|&x| x != b).collect::<Vec<_>>(), |x| pval(g, x))
            {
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

// Only a combat with Fblthp needs to defer damage until every defender has declared blocks.
struct DamageCombat {
    d: PlayerId,
    atk: Vec<PermId>,
    assign: Vec<(PermId, PermId)>,
    ringblk: Vec<PermId>,
    to_walker: Vec<(PermId, PermId)>,
}
struct DamageStep {
    first: bool,
    first_strikers: Vec<PermId>,
    marked: Vec<(PermId, i32)>,
}
impl DamageStep {
    fn hits(&self, g: &Game, m: PermId) -> bool {
        if self.first {
            self.first_strikers.contains(&m)
        } else {
            !self.first_strikers.contains(&m) || double_strike(g, m)
        }
    }
    fn marked(&self, m: PermId) -> i32 {
        self.marked.iter().filter(|x| x.0 == m).map(|x| x.1).ssum()
    }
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
    g.blocking = assign.iter().map(|x| x.1).collect();
    g.blocked = assign.iter().map(|x| x.0).collect();
    let ringblk: Vec<PermId> =
        assign.iter().filter(|&&(a, b)| cardcode::ring_blocked(g, p, a, b)).map(|x| x.1).collect();
    let to_walker =
        if crate::human::is_human(g, p) { g.human_walker_atk.clone() } else { walker_attacks(g, p, &atk, d, &assign) };
    cardcode::defend_hooks(g, p, &mut atk, d, &mut assign)?; // Aetherize, Yawgmoth, Kor Haven, ninjutsu ...
    if g.end_combat {
        g.blocking.clear();
        g.blocked.clear();
        return Ok(vec![]); // --- card-models-3: Mandate of Peace, cast once the blockers were declared
    }
    crate::impls::tymna_partners::combat_trick(g, p, &atk, &assign)?; // thrasios, kraum: Blossoming Defense, Dark Endurance
    crate::impls::karn::combat_pumps(g, p, &atk, d, &assign)?; // Mishra's Factory / Foundry pumps
    crate::impls::kr_model::jitte_combat(g, p, &atk, d, &assign)?; // Umezawa's Jitte: counters used in a fight
    crate::impls::karn_cards::hellkite_pump_lethal(g, p, &atk, d, &assign, &to_walker)?; // Steel Hellkite: {2}: +1/+0
    crate::impls::kr_weaponry::weaponry_pump_lethal(g, p, &atk, d, &assign, &to_walker)?; // Thran Weaponry's loop, for lethal
    if g.humans.any() {
        step_priority(g, "blockers", Some(d), &atk)?; // practice mode: the declare blockers step's priority
        if g.end_combat {
            g.blocking.clear();
            g.blocked.clear();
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
            .map(|a| (a, epow(g, a).saturating_mul(if double_strike(g, a) { 2 } else { 1 })))
            .collect();
        let lethal = unbl_dmg.iter().map(|x| x.1).ssum() >= g.player(d).life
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
    resolve_damage(g, p, &damage, tot, None)
}

fn resolve_damage(
    g: &mut Game,
    p: PlayerId,
    damage: &DamageCombat,
    tot: &mut i32,
    mut damage_step: Option<&mut DamageStep>,
) -> Res<Vec<PermId>> {
    let DamageCombat { d, atk, assign, ringblk, to_walker } = damage;
    let d = *d;
    let blocker_of = |assign: &[(PermId, PermId)], a: PermId| assign.iter().find(|x| x.0 == a).map(|x| x.1);
    let mut judged: Vec<PermId> = vec![]; // --- cloud-gaps: creatures whose damage Judgment of Alexander prevented
    let mut conn = vec![];
    g.resolving += 1; // combat damage is dealt at once: its triggers wait
    let r = (|| -> Res {
        for &a in atk {
            if !g.perm(a).on_bf
                || !g.player(d).alive
                || (damage_step.is_some() && (g.perm(a).phased || g.perm(a).owner != p))
            {
                continue;
            }
            let a_hits = damage_step.as_ref().is_none_or(|step| step.hits(g, a));
            let b_hits = blocker_of(assign, a)
                .is_some_and(|b| g.perm(b).on_bf && damage_step.as_ref().is_none_or(|step| step.hits(g, b)));
            if !a_hits && !b_hits {
                continue;
            }
            // lifelink gains of this attacker, one per damage step: what its damage to a blocker, a planeswalker, a battle or
            // a creature it is redirected to adds up to, gained with its damage to the player in the same step
            // (CR 119.9, 702.15e: one source, one event), or on its own after it; `la0` is its lifelink as the step began
            let (la0, twice_ok) =
                (crate::engine::life::has_lifelink(g, a), damage_step.is_none() && double_strike(g, a));
            let twice_ok = twice_ok && blocker_of(&assign, a).is_none();
            let mut ll_carry = [0i32; 2];
            let mut ap = epow(g, a).saturating_mul(if damage_step.is_none() && double_strike(g, a) { 2 } else { 1 });
            if !a_hits || repl::source_prevented(g, a) || repl::dovin(g, a) {
                ap = 0; // Old Fat Spider's chapter II, Dovin's lock
            }
            let fs = crate::impls::kuja::flare_star(g, Some(a)); // Trance Kuja: a Wizard's damage is doubled
            let (ap_raw, ap) = (ap, ap.saturating_mul(fs));
            let tr = tramples(g, p, a);
            // Umezawa's Jitte: the damage steps already counted for `a` (its damage to a blocker): one damage step is
            // one trigger, however many recipients (trample into the player, a planeswalker or a battle) it has
            let mut jit_cov = [false; 2];
            let mut dmg = match blocker_of(&assign, a) {
                None => ap,
                Some(b) if !(g.perm(b).on_bf && g.perm(b).owner == d) => {
                    if tr { ap } else { 0 } // its blocker is gone: still blocked (trample: all to the player)
                }
                Some(b) => {
                    let (bt, at) = (
                        etgh(g, b).saturating_sub(damage_step.as_ref().map_or(0, |step| step.marked(b))),
                        etgh(g, a).saturating_sub(damage_step.as_ref().map_or(0, |step| step.marked(a))),
                    );
                    let blocker_power = |g: &Game| if b_hits { epow(g, b) } else { 0 };
                    let t0 = crate::impls::t0_giada::combat_proof;
                    let gs = crate::impls::t3_aurelia::gisela_scale; // Gisela, Blade of Goldnight
                    // what is dealt, after what scales and prevents it: deathtouch needs some of it
                    let on_a = || {
                        gs(
                            g,
                            p,
                            blocker_power(g)
                                .saturating_mul(crate::impls::kuja::flare_star(g, Some(b)))
                                .saturating_mul(fiery(g, d))
                                .saturating_mul(crate::engine::life::stagger_mult(g, p)),
                        )
                    };
                    let mut a_dies = (damage_step.is_none() || blocker_power(g) > 0)
                        && (on_a() >= if damage_step.is_some() { at } else { etgh(g, a) }
                            || deathtouch(g, b) && on_a() > 0)
                        && !protected_from(g, a, colors_of(g, b))
                        && !repl::no_damage(g, a)
                        && !t0(g, a);
                    if repl::source_prevented(g, b) {
                        a_dies = false;
                    }
                    let on_b = || {
                        gs(g, d, ap.saturating_mul(fiery(g, p)).saturating_mul(crate::engine::life::stagger_mult(g, d)))
                    };
                    let mut b_dies = (damage_step.is_none() || ap > 0)
                        && (on_b() >= bt || deathtouch(g, a) && on_b() > 0)
                        && !protected_from(g, b, colors_of(g, a))
                        && !repl::no_damage(g, b)
                        && !t0(g, b);
                    if cardcode::prot_vs(g, a, b) {
                        a_dies = false; // protection from creatures / Demons and Dragons
                    }
                    if cardcode::prot_vs(g, b, a) {
                        b_dies = false;
                    }
                    let (dealt_a, dealt_b) = (on_a(), on_b()); // what each deals the other, as scaled
                    if b_dies && crate::impls::t0_captain::sac_creature(g, d, b, ap) {
                        b_dies = false; // Heroic Sacrifice: the damage goes to the chosen creature
                    }
                    if let Some(step) = damage_step.as_ref() {
                        let s = usize::from(!step.first);
                        let fogged = g.fog == Some(g.turn_stamp()) && !g.unpreventable();
                        for (src, to, amount) in [(a, b, ap), (b, a, blocker_power(g))] {
                            if amount > 0
                                && !fogged
                                && !repl::source_prevented(g, src)
                                && !repl::no_damage(g, to)
                                && !t0(g, to)
                                && !protected_from(g, to, colors_of(g, src))
                                && !cardcode::prot_vs(g, to, src)
                            {
                                let mut cover = [false; 2];
                                crate::impls::kr_model::jitte_steps(g, src, &mut cover, &[s])?;
                                if src == a {
                                    jit_cov = cover;
                                }
                            }
                        }
                    } else {
                        jit_cov = crate::impls::kr_model::jitte_pair(g, a, b)?;
                    } // Umezawa's Jitte, before anything dies
                    let (fa, fb) = (first_strike(g, a), first_strike(g, b));
                    // --- Tiers 4/5 (krenko): Sting, the Glinting Dagger (blocking or blocked by a Goblin or Orc)
                    let sting = crate::impls::t45_krenko::sting_first_strike;
                    let (fa, fb) = (fa || sting(g, a, b), fb || sting(g, b, a));
                    let (only_a, only_b) = (damage_step.is_none() && fa && !fb, damage_step.is_none() && fb && !fa);
                    // a creature first strike destroys deals nothing in the second step, whatever its damage is (CR 510.4,
                    // 704.5g); one that outlives being destroyed (indestructible, umbra armor) does, unless wither or
                    // infect counters take its toughness away
                    let outlives = |g: &Game, x: PermId, src: PermId, dealt: i32| {
                        !((kw(g, src, "wither") || kw(g, src, "infect")) && dealt >= etgh(g, x))
                            && (crate::engine::values::indestructible(g, x)
                                || crate::impls::common::umbra_armored(g, x))
                    };
                    let mut a_struck = only_b && a_dies && !outlives(g, a, b, dealt_a);
                    let mut b_struck = only_a && b_dies && !outlives(g, b, a, dealt_b);
                    // --- card-models-3: Zilortha, Apex of Ikoria: a non-Human may assign its damage as though unblocked
                    let zil = crate::impls::card_models3::zilortha_unblocked(g, p, a, b, b_dies);
                    // Sword of Kaldra exiles what it damages: a first striker's exile lands before the other side deals
                    let mut sides = [(a, b), (b, a)];
                    if only_b {
                        sides.swap(0, 1);
                    }
                    for (src, to) in sides {
                        let power = match src == a {
                            true if a_struck => 0,
                            true => ap,
                            false if b_struck => 0,
                            false => blocker_power(g),
                        };
                        if power > 0 && g.perm(to).on_bf && cardcode::kaldra_exile(g, src, to)? {
                            if to == b {
                                (b_dies, b_struck) = (false, b_struck || only_a);
                            } else {
                                (a_dies, a_struck) = (false, a_struck || only_b);
                            }
                        }
                    }
                    if a_struck {
                        b_dies = false;
                    }
                    if b_struck {
                        a_dies = false;
                    }
                    let blocker_power = |g: &Game| if b_struck { 0 } else { blocker_power(g) };
                    let ap = if a_struck { 0 } else { ap };
                    let excess =
                        if tr && !a_struck { (ap_raw.saturating_sub(bt)).max(0).saturating_mul(fs) } else { 0 };
                    let dmg = if zil && !a_struck {
                        b_dies = false;
                        ap
                    } else {
                        excess
                    };
                    if ap > 0 && !repl::no_damage(g, b) {
                        crate::impls::newcards_b::cecil_deals(g, a, ap)?; // Cecil, Dark Knight: Darkness
                    }
                    if blocker_power(g) > 0 && !repl::no_damage(g, a) {
                        crate::impls::newcards_b::cecil_deals(g, b, blocker_power(g))?;
                    }
                    if ap > 0 && !repl::no_damage(g, b) && !t0(g, b) && !repl::source_prevented(g, b) {
                        crate::impls::t0_giada::damaged(g, b, ap)?; // Metropolis Reformer
                    }
                    if blocker_power(g) > 0 && !repl::no_damage(g, a) && !t0(g, a) && !repl::source_prevented(g, a) {
                        crate::impls::t0_giada::damaged(g, a, blocker_power(g))?;
                    }
                    // --- Tiers 4/5 (urza-yawgmoth): wither: the damage is -1/-1 counters, on a creature it kills too
                    // (Necroskitter sees them); a first striker that kills its foe takes none
                    let bp = blocker_power(g);
                    for (src, to, k) in [(a, b, ap), (b, a, bp)] {
                        if k > 0 && kw(g, src, "wither") && !kw(g, src, "infect") && !repl::no_damage(g, to) {
                            repl::put_plus(g, to, -k);
                        }
                    }
                    // lifelink (CR 702.15b): each creature's controller gains the damage it dealt to the other creature, one
                    // gain event per damage step (CR 702.15e). Trample: what went to the blocker is gained with the
                    // player's part in one event (`ll_carry`). A first striker that kills its foe takes no damage back; a
                    // fog, protection and prevention stop the damage, and then there is no gain
                    let (la, lb) = (crate::engine::life::has_lifelink(g, a), crate::engine::life::has_lifelink(g, b));
                    if la || lb {
                        let fogged = g.fog == Some(g.turn_stamp()) && !g.unpreventable();
                        let hits_a = !a_struck && !zil && !fogged;
                        let hits_b = !b_struck && !fogged;
                        let counters = |g: &Game, src: PermId| kw(g, src, "wither") || kw(g, src, "infect");
                        let to_b = if hits_a
                            && !repl::no_damage(g, b)
                            && !t0(g, b)
                            && !protected_from(g, b, colors_of(g, a))
                            && !cardcode::prot_vs(g, b, a)
                        {
                            let one = |g: &Game, x: i32| {
                                gs(
                                    g,
                                    d,
                                    x.saturating_mul(fiery(g, p))
                                        .saturating_mul(crate::engine::life::stagger_mult(g, d)),
                                )
                            };
                            let (cnt, dt, ind) =
                                (counters(g, a), deathtouch(g, a), crate::engine::values::indestructible(g, b));
                            // trample: the blocker takes what the player does not
                            strikes(
                                ap.saturating_sub(excess),
                                damage_step.is_none() && double_strike(g, a) && !tr,
                                |x| (cnt && x >= bt) || (!ind && (x >= bt || dt && x > 0)),
                                |x| one(g, x),
                            )
                        } else {
                            [0; 2]
                        };
                        let to_a = if hits_b
                            && !repl::no_damage(g, a)
                            && !t0(g, a)
                            && !protected_from(g, a, colors_of(g, b))
                            && !cardcode::prot_vs(g, a, b)
                            && !repl::source_prevented(g, b)
                        {
                            let pw = blocker_power(g).saturating_mul(crate::impls::kuja::flare_star(g, Some(b)));
                            let one = |g: &Game, x: i32| {
                                gs(
                                    g,
                                    p,
                                    x.saturating_mul(fiery(g, d))
                                        .saturating_mul(crate::engine::life::stagger_mult(g, p)),
                                )
                            };
                            let (cnt, dt, ind) =
                                (counters(g, b), deathtouch(g, b), crate::engine::values::indestructible(g, a));
                            strikes(
                                pw.saturating_mul(if damage_step.is_none() && double_strike(g, b) { 2 } else { 1 }),
                                damage_step.is_none() && double_strike(g, b),
                                |x| (cnt && x >= at) || (!ind && (x >= at || dt && x > 0)),
                                |x| one(g, x),
                            )
                        } else {
                            [0; 2]
                        };
                        ll_carry = to_b;
                        for x in to_a {
                            crate::engine::life::lifelink(g, b, lb, x)?;
                        }
                    }
                    crate::impls::t0_captain::pair_mark(g, a, b); // Hawkeye
                    if let Some(step) = damage_step.as_mut() {
                        let fogged = g.fog == Some(g.turn_stamp()) && !g.unpreventable();
                        for (src, to, amount, controller) in [(a, b, ap, d), (b, a, bp, p)] {
                            if amount > 0
                                && !fogged
                                && !kw(g, src, "wither")
                                && !kw(g, src, "infect")
                                && !repl::source_prevented(g, src)
                                && !repl::no_damage(g, to)
                                && !t0(g, to)
                                && !protected_from(g, to, colors_of(g, src))
                                && !cardcode::prot_vs(g, to, src)
                            {
                                let dealt = gs(
                                    g,
                                    controller,
                                    amount
                                        .saturating_mul(fiery(g, g.perm(src).owner))
                                        .saturating_mul(crate::engine::life::stagger_mult(g, controller)),
                                );
                                step.marked.push((to, dealt));
                            }
                        }
                    }
                    if b_dies {
                        crate::impls::sephfs_cards::slaver_mark(g, a, b);
                        die(g, b, "destroy")?;
                    }
                    if a_dies {
                        crate::impls::sephfs_cards::slaver_mark(g, b, a);
                        die(g, a, "destroy")?;
                    }
                    // infect: damage to a creature is -1/-1 counters, which stay on a creature that survives it
                    for (src, to, k) in [(a, b, ap), (b, a, blocker_power(g))] {
                        if k > 0 && kw(g, src, "infect") && g.perm(to).on_bf && !repl::no_damage(g, to) {
                            repl::put_plus(g, to, -k);
                            if etgh(g, to) <= 0 {
                                die(g, to, "sba")?;
                            }
                        }
                    }
                    crate::impls::t0_captain::pair_after(g, a, b); // Hercules
                    dmg
                }
            };
            if dmg > 0 && g.fog == Some(g.turn_stamp()) && !g.unpreventable() {
                dmg = 0; // Spore Frog and other fogs
            }
            dmg = crate::impls::t3_aurelia::gisela_scale(g, d, dmg); // Gisela: to a player or their planeswalker
            if dmg > 0
                && let Some(&(_, w)) = to_walker.iter().find(|x| x.0 == a)
                && g.perm(w).on_bf
                && g.perm(w).owner == d
            {
                // this attacker went after a planeswalker
                let l = g.perm(w).loyalty.unwrap_or(0).saturating_sub(dmg);
                g.perm_mut(w).loyalty = Some(l);
                *tot = tot.saturating_add(dmg);
                crate::glog!(g, "    {} deals {} to {} (loyalty {})", g.perm(a).name, dmg, g.perm(w).name, l);
                carry(&mut ll_carry, dmg, twice_ok && dmg % 2 == 0); // damage to a planeswalker
                crate::impls::kr_model::jitte_steps(
                    g,
                    a,
                    &mut jit_cov,
                    &crate::impls::kr_model::damage_steps(g, a, twice_ok && dmg % 2 == 0),
                )?; // Umezawa's Jitte
                if l <= 0 {
                    leave(g, w)?;
                    to_zone_card(g, w, Zone::Gy);
                    let name = g.perm(w).name;
                    *g.player_mut(d).lost_names.entry(name).or_insert(0) += 1;
                }
                dmg = 0;
            }
            if dmg > 0
                && let Some(&(_, w)) = to_walker.iter().find(|x| x.0 == a)
                && g.perm(w).on_bf
                && g.perm(w).owner == p
                && crate::impls::card_models3::defense(g, w) > 0
            {
                crate::impls::card_models3::battle_damage(g, p, a, w, dmg)?; // --- card-models-3: a battle
                carry(&mut ll_carry, dmg, twice_ok && dmg % 2 == 0); // damage to a battle
                crate::impls::kr_model::jitte_steps(
                    g,
                    a,
                    &mut jit_cov,
                    &crate::impls::kr_model::damage_steps(g, a, twice_ok && dmg % 2 == 0),
                )?; // Umezawa's Jitte
                dmg = 0;
            }
            if dmg > 0 && crate::human::is_human(g, p) && to_walker.iter().any(|x| x.0 == a) {
                dmg = 0; // the person's attacker went after a planeswalker that is gone: no damage to the player
            }
            if dmg > 0 && crate::impls::t0_captain::sac_player(g, d, dmg) {
                carry(&mut ll_carry, dmg, twice_ok && dmg % 2 == 0); // the damage is dealt, to the chosen creature
                dmg = 0; // Heroic Sacrifice
            }
            if dmg > 0 && crate::impls::t12_lightpaws::pariah_take(g, d, dmg) {
                carry(&mut ll_carry, dmg, twice_ok && dmg % 2 == 0); // the damage is dealt, to the enchanted creature
                dmg = 0; // --- Tiers 1/2 (lightpaws): Pariah: dealt to the enchanted creature instead
            }
            // --- Tiers 1/2 (kaalia-sythis): Serra's Emissary (protection from creatures)
            if dmg > 0 && (prevents_damage(g, d, Some(p)) || crate::impls::t12_kaalia_sythis::emissary_shields(g, d)) {
                // protection / Glacial Chasm: no damage, lifelink, commander damage or triggers
                if crate::impls::cloud::judgment_shield(g, d, Some(p)) {
                    let twice = damage_step.is_none()
                        && double_strike(g, a)
                        && blocker_of(&assign, a).is_none()
                        && dmg % 2 == 0;
                    judged.extend(std::iter::repeat_n(a, if twice { 2 } else { 1 })); // its damage strikes back
                }
                g.player_mut(d).stat("dmg_prevented", dmg as i64);
                crate::glog!(
                    g,
                    "    {} combat damage from {} to {} is prevented",
                    dmg,
                    g.perm(a).name,
                    g.player(d).name
                );
                dmg = 0;
            }
            if dmg > 0 && card_name(g, a) == Some("Szadek, Lord of Secrets") {
                // instead: +1/+1 counters, and they mill that many
                repl::put_plus(g, a, dmg);
                mill(g, d, dmg as usize)?;
                conn.push(a);
                crate::glog!(g, "    Szadek: {} +1/+1 counters, {} mills {}", dmg, g.player(d).name, dmg);
                dmg = 0;
            }
            // --- c3: infect (Blightsteel Colossus, Skithiryx): poison counters instead of life loss, and still combat
            // damage dealt to the player: the "deals combat damage to a player" triggers, lifelink and commander
            // damage follow below (they were skipped for infect). No creature -1/-1 counters here: blocked damage is
            // plain damage.
            let infect = dmg > 0 && kw(g, a, "infect");
            // double strike, unblocked: two damage steps (first strike, then regular), so every "deals combat damage to a
            // player" trigger happens twice (Swords, Cloud's doubling on top: four)
            let hits =
                if damage_step.is_none() && double_strike(g, a) && blocker_of(&assign, a).is_none() && dmg % 2 == 0 {
                    2
                } else {
                    1
                };
            let full = dmg;
            for step in 0..hits {
                let dmg = full / hits;
                if dmg > 0 && g.perm(a).on_bf && g.player(d).alive {
                    let dealt = if infect {
                        crate::impls::karn_cards::infect_hit(g, a, d, dmg)?;
                        dmg // poison counters instead of life loss: the damage is still dealt
                    } else {
                        crate::engine::life::lose_life_dealt(g, d, dmg, Some(p), "combat", None)?
                    };
                    conn.push(a);
                    *tot = tot.saturating_add(dmg);
                    // Umezawa's Jitte: combat damage to the player. A blocked double striker's damage past its blocker is
                    // dealt in both steps (this loop runs once for it)
                    let blocked = blocker_of(&assign, a).is_some();
                    let steps = if let Some(step) = damage_step.as_ref() {
                        vec![usize::from(!step.first)]
                    } else if hits == 2 {
                        vec![step as usize]
                    } else {
                        crate::impls::kr_model::damage_steps(g, a, blocked)
                    };
                    crate::impls::kr_model::jitte_steps(g, a, &mut jit_cov, &steps)?;
                    crate::impls::tymna_cards::toxic_hit(g, a, d); // toxic: compiled, Mite tokens, granted by Skrelv
                    if g.dsl_on {
                        let fired = crate::dsl::Fired {
                            attacker: Some(a),
                            defender: Some(d),
                            dmg: Some(dmg),
                            ..Default::default()
                        };
                        crate::dsl::fire(g, "combat_damage", fired)?;
                    }
                    if !g.hooks.is_empty() {
                        fire_trigger(g, Event::CombatDamage, Call::CombatDamage { p, a, d, dmg })?;
                        crate::impls::noncombat_damage::combat_dealt(g, p, a, d, dmg)?;
                    }
                    if cardcode::has_combat_damage_cards(g, p, a) {
                        let mut t =
                            crate::hooks::Trigger::new(p, Some(a), crate::hooks::TrigAct::CombatCards { p, a, d, dmg });
                        t.known = true;
                        t.name = Some("combat damage abilities");
                        crate::engine::stack::queue_triggers(g, vec![t])?;
                    }
                    if g.monarch == Some(d) {
                        cardcode::become_monarch(g, p)?;
                    }
                    if card_tag(g, a, Tag::Hellkite) {
                        // These are gained, not created: Visitor must not replace a stolen artifact token.
                        let (treasures, tapped, foods, clues, bloods) = {
                            let q = g.player_mut(d);
                            (
                                std::mem::take(&mut q.treasures),
                                std::mem::take(&mut q.tapped_treasures),
                                std::mem::take(&mut q.foods),
                                std::mem::take(&mut q.clues),
                                std::mem::take(&mut q.bloods),
                            )
                        };
                        let q = g.player_mut(p);
                        q.treasures = q.treasures.saturating_add(treasures);
                        q.tapped_treasures = q.tapped_treasures.saturating_add(tapped);
                        q.foods = q.foods.saturating_add(foods);
                        q.clues = q.clues.saturating_add(clues);
                        q.bloods = q.bloods.saturating_add(bloods);
                        // Hellkite Tyrant steals their artifacts
                        let arts: Vec<PermId> = g
                            .player(d)
                            .perms
                            .iter()
                            .copied()
                            .filter(|&x| {
                                !g.is_creature(x)
                                    && !g.perm(x).phased
                                    && g.perm(x).cd.is_some_and(|c| g.db.get(c).types.has(Types::ARTIFACT))
                            })
                            .collect();
                        for x in arts {
                            crate::impls::kr_weaponry::control_changed(g, x);
                            g.player_mut(d).perms.retain(|&y| y != x);
                            let px = g.perm_mut(x);
                            px.owner = p;
                            px.attached = None;
                            g.player_mut(p).perms.push(x);
                            g.bf_ver += 1;
                        }
                    }
                    // lifelink: the damage dealt (after Fiery Emancipation, Stagger and the like), once, with what this
                    // attacker dealt to a blocker in the same step
                    let dealt = dealt.saturating_add(std::mem::take(&mut ll_carry[step as usize]));
                    crate::engine::life::lifelink(g, a, crate::engine::life::has_lifelink(g, a), dealt)?;
                    // Cecil, Dark Knight: Darkness (after lifelink: a flip here gives the other face's lifelink later)
                    crate::impls::newcards_b::cecil_deals(g, a, dmg)?;
                    if g.perm(a).is_cmd {
                        crate::engine::values::add_cmd_dmg(g, d, p, a, dmg);
                    }
                    if g.perm(a).army {
                        crate::impls::mine::army_hit_milestone(g, p); // reports: with or without Sauron out
                        if has(g, p, Tag::Sauron) {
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
                }
            }
            for x in ll_carry {
                crate::engine::life::lifelink(g, a, la0, x)?; // damage that had no hit on the player to go with
            }
        }
        crate::impls::cloud::judgment_strike(g, d, &judged)?; // --- cloud-gaps: Judgment of Alexander
        if damage_step.as_ref().is_none_or(|step| !step.first) {
            for &b in ringblk {
                if g.perm(b).on_bf {
                    die(g, b, "sac")?; // the Ring, level 3: blockers are sacrificed
                }
            }
            crate::impls::t0_captain::sac_finish(g)?; // Heroic Sacrifice
            crate::impls::t12_lightpaws::pariah_finish(g)?; // --- Tiers 1/2 (lightpaws): Pariah
            cardcode::vanguard_blocks(g, &assign)?; // Defiant Vanguard: at end of combat
            crate::impls::alela::wall_return(g, &assign)?; // Wall of Junk: back to its owner's hand at end of combat
        }
        g.blocking.clear();
        g.blocked.clear();
        if !conn.is_empty() && has(g, p, Tag::Facebreaker) {
            let n = find(g, p, Tag::Facebreaker).len() as i32;
            add_treasure(g, p, n)?; // Professional Face-Breaker
        }
        check_state(g)
    })();
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
        check_state(g)?;
    }
    Ok(conn)
}

/// Fblthp observes simultaneous damage across defenders and resolves before the next damage step.
fn fblthp_combats(g: &mut Game, p: PlayerId, combats: &[DamageCombat]) -> Res<Vec<PermId>> {
    let mut step = DamageStep { first: true, first_strikers: vec![], marked: vec![] };
    for c in combats {
        for &a in &c.atk {
            if first_strike(g, a) {
                step.first_strikers.push(a);
            }
        }
        for &(a, b) in &c.assign {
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
    let mut totals = vec![0; combats.len()];
    for first in if split { &[true, false][..] } else { &[false][..] } {
        step.first = *first;
        let sources = crate::impls::library_out::fblthp_sources(g, p);
        let mut connected = vec![];
        for (i, c) in combats.iter().enumerate() {
            if g.over || !g.player(p).alive || !g.player(c.d).alive || g.end_combat {
                continue;
            }
            g.blocking = c.assign.iter().map(|x| x.1).collect();
            g.blocked = c.assign.iter().map(|x| x.0).collect();
            connected.extend(resolve_damage(g, p, c, &mut totals[i], if split { Some(&mut step) } else { None })?);
        }
        crate::impls::library_out::fblthp_damage_step(g, p, &sources, &connected)?;
        conn.extend(connected);
        if g.over || !g.player(p).alive || g.end_combat {
            break;
        }
    }
    for (c, total) in combats.iter().zip(totals) {
        crate::glog!(
            g,
            "  {} attacks {} with {} creature(s): {} damage (life now {})",
            g.player(p).name,
            g.player(c.d).name,
            c.atk.len(),
            total,
            g.player(c.d).life
        );
    }
    Ok(conn)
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
                && g.perm(m).cd.is_some_and(|c| g.db.get(c).types.has(Types::PLANESWALKER))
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
        for a in avail {
            if need <= 0 || cap <= 0 {
                break;
            }
            cap -= 1;
            out.push((a, w));
            need -= epow(g, a).saturating_mul(if double_strike(g, a) { 2 } else { 1 });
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
            let haste_all = g.player(p).haste_all;
            let mut atk: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| {
                    let x = g.perm(m);
                    g.is_creature(m)
                        && !x.tapped
                        && !x.phased
                        && (!x.sick || haste_all || has_haste(g, m))
                        && (!x.noatk || epow(g, m) >= 3 || vig_utility(g, p, m)) // pumped dorks attack (casual speed)
                        && (epow(g, m) > 0 || crate::impls::eldrazi_core::must_attack(g, m)) // CR 508.1d: still has to
                        && !kw(g, m, "defender") // CR 702.3b: a Wall of Omens pumped to power 3 or more still can't attack
                        && !crate::impls::mine::ring_loot_decks(g, p, m)
                })
                .collect();
            if !g.auras.is_empty() {
                atk.retain(|&m| !cardcode::locked(g, m, "pacify")); // Arrest
            }
            if chasm(g, p) {
                atk.clear(); // Glacial Chasm: creatures you control can't attack
            }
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
                if can_pay(g, p, 4, "", false) && pay(g, p, 4, "", false)? {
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
        let new = attack_triggers(g, p, &atk, d)?; // once for the whole attack, naming the main defender
        atk.extend(&new);
        crate::impls::t0_zurgo::route_new_attackers(g, p, &atk, &new, d, &mut groups)?; // t0-zurgo: tokens attack their own player
        cardcode::ring_attack(g, p, &atk)?; // the Ring, level 2: loot
        cardcode::hand_attack(g, p, &atk, d)?;
        if g.over || !groups.iter().any(|x| g.player(x.0).alive) {
            continue;
        }
        g.in_combat = atk.clone(); // attacking creatures (Divine Verdict's targets)
        let mut conn = vec![];
        let r = (|| -> Res {
            let fblthp = !crate::impls::library_out::fblthp_sources(g, p).is_empty();
            let mut pending = vec![];
            for (gd, xs) in &groups {
                // Without Fblthp, preserve the existing per-defender combat path.
                if g.over || !g.player(p).alive || !g.player(*gd).alive || g.end_combat {
                    continue;
                }
                if fblthp {
                    resolve_combat_inner(g, p, xs, *gd, &unbl, &mut 0, Some(&mut pending))?;
                } else {
                    conn.extend(resolve_combat(g, p, xs, *gd, &unbl)?);
                }
            }
            if fblthp {
                conn.extend(fblthp_combats(g, p, &pending)?);
            }
            Ok(())
        })();
        let r = r.and_then(|_| crate::impls::t0_zurgo::end_of_combat(g, p)); // t0-zurgo: myriad tokens are exiled
        let r = r.and_then(|_| crate::impls::kr_weaponry::end_of_combat(g, p)); // Thran Weaponry: a held-back Key ends the pump
        g.in_combat.clear();
        if g.end_combat {
            g.end_combat = false; // the attackers and blockers are out of combat; later combat phases still happen
            g.blocking.clear();
            g.blocked.clear();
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
