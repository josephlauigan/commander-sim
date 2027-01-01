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
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay, pay_price};
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;
use std::borrow::Cow;

/// `actor`'s spell or ability targets permanent `m`: false if a ward on it counters the spell or ability (the
/// effect does not happen), true if there is no ward or it was paid. Targeting your own permanent never wards.
pub fn pay_ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    crate::engine::damage::ward(g, actor, m)
}

pub(crate) fn pay_ward_once(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    let prev = g.pay_for.take();
    // (a ward cost is no ability's own: an activation around it keeps its restricted mana for its own cost)
    let result = crate::engine::mana::not_for_ability(g, |g| pay_ward_inner(g, actor, m));
    g.pay_for = prev;
    result
}

fn pay_ward_inner(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    let owner = g.perm(m).owner;
    if actor == owner || !g.perm(m).on_bf || g.perm(m).phased {
        return Ok(true);
    }
    let name = g.perm(m).name;
    let countered = |g: &mut Game| {
        crate::glog!(g, "    ward counters the effect on {}", name);
        Ok(false)
    };
    // ward {N}
    let ward = mana_ward(g, m);
    if ward > 0 {
        if crate::human::is_human(g, actor) {
            let prompt = format!("{}: ward {{{ward}}}: pay it or the spell or ability is countered?", shown(g, m));
            if !crate::human::mana::pay_tax_ask(g, actor, ward, "ward", Some(prompt))?.ok() {
                return countered(g);
            }
        } else {
            if !(can_pay(g, actor, ward, "", false) && pay(g, actor, ward, "", false)?.checked()) {
                return countered(g);
            }
        }
    }
    if crate::engine::chars::abilities_on(g, m) && card_tag(g, m, Tag::Sauron) {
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
    // Forum Necroscribe's "Ward—Discard a card" and Strife Scholar's "Ward—Pay 2 life"
    match card_ward(g, m) {
        Some(CardWard::Discard) if !pay_discard_ward(g, actor, m)? => return countered(g),
        Some(CardWard::Life) if !pay_life_ward(g, actor, m)? => return countered(g),
        _ => {}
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

/// the wards printed on one card each that are not mana and not permanents
#[derive(Clone, Copy, PartialEq)]
enum CardWard {
    /// Forum Necroscribe: discard a card
    Discard,
    /// Strife Scholar: pay 2 life
    Life,
}

fn card_ward(g: &Game, m: PermId) -> Option<CardWard> {
    let name = &g.db.get(g.perm(m).cd?).name;
    let ward = match name.split(" // ").next() {
        Some("Forum Necroscribe") => CardWard::Discard,
        Some("Strife Scholar") => CardWard::Life,
        _ => return None,
    };
    crate::engine::chars::abilities_on(g, m).then_some(ward)
}

fn pay_discard_ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    let hand = hand_proper(g, actor);
    if hand.is_empty() {
        return Ok(false);
    }
    if crate::human::is_human(g, actor) {
        let prompt = format!("{}: ward - discard a card, or it is countered", shown(g, m));
        let cancel = Some("let it be countered");
        let Some(c) = crate::human::gaps_t2::pick_card(g, actor, &hand, &prompt, cancel)? else { return Ok(false) };
        discard_cards(g, actor, &[c])?;
    } else {
        crate::engine::cast::discard_worst(g, actor, 1)?;
    }
    Ok(true)
}

/// (the AI keeps its life above 0; a person may pay with 2 life or more)
fn pay_life_ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    let human = crate::human::is_human(g, actor);
    if !crate::engine::mana::can_pay_life(g, actor, 2) || (!human && g.player(actor).life <= 2) {
        return Ok(false);
    }
    if human {
        let prompt = format!("Ward (pay 2 life) on {}: pay 2 life, or the spell is countered?", shown(g, m));
        if !crate::human::choices::yes_no(g, actor, &prompt)? {
            return Ok(false);
        }
    }
    crate::engine::life::lose_life(g, actor, 2, Some(actor), "life", Some(false))?;
    Ok(true)
}

/// a discard or 2-life ward that `actor` cannot pay; `spell`: the card it is casting, no longer in the hand to discard
pub(crate) fn card_ward_blocks(g: &Game, actor: PlayerId, m: PermId, spell: Option<CardId>) -> bool {
    match card_ward(g, m) {
        Some(CardWard::Discard) => {
            let hand = hand_proper(g, actor);
            hand.len() <= usize::from(spell.is_some_and(|c| hand.contains(&c)))
        }
        Some(CardWard::Life) => !crate::engine::mana::can_pay_life(g, actor, 2) || g.player(actor).life <= 2,
        None => false,
    }
}

/// the ward {N} on m now: its card's own while it has its abilities, plus what is granted to it
pub(crate) fn mana_ward(g: &Game, m: PermId) -> u32 {
    let own = if crate::engine::chars::abilities_on(g, m) { g.perm(m).cd.map_or(0, |c| g.db.get(c).ward) } else { 0 };
    own + cardcode::aura_ward(g, m)
}

/// the name of what m shows (a land permanent has no name of its own)
fn shown(g: &Game, m: PermId) -> String {
    g.perm(m).cd.map_or_else(|| g.perm(m).name.to_string(), |c| g.db.get(c).name.to_string())
}

/// Does `m` have a ward of any kind (a pure check, nothing is paid): ward {N} (the card's own and an Aura's), Sauron's
/// "sacrifice a legendary artifact or creature", Hexing Squelcher's "pay 2 life", Prismari's "pay 5 life" and Valgavoth's
/// "sacrifice three nonland permanents": the wards `pay_ward` pays
pub fn has_ward(g: &Game, m: PermId) -> bool {
    if !g.perm(m).on_bf || g.perm(m).phased {
        return false;
    }
    mana_ward(g, m) > 0
        || (crate::engine::chars::abilities_on(g, m) && card_tag(g, m, Tag::Sauron))
        || card_ward(g, m).is_some()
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
    let ward = mana_ward(g, m);
    if ward > 0 && !can_pay(g, actor, extra_generic + ward, pips, false) {
        return false;
    }
    if crate::engine::chars::abilities_on(g, m) && card_tag(g, m, Tag::Sauron) && ward_legends(g, actor).is_empty() {
        return false;
    }
    !crate::impls::t12_kaalia_sythis::ward_blocks(g, actor, m)
        && !card_ward_blocks(g, actor, m, None)
        && !sac_ward_blocks(g, actor, m)
        && !crate::impls::fullauto_fixes::mv_ward_blocks(g, actor, m)
}

/// The AI's targets for one spell or ability with several (CR 702.21a: one unpaid ward counters all of it). `ranked`
/// is (candidate, its group), best first; `max[group]` is how many targets that group takes. A candidate is kept only
/// when `actor` can and will pay its ward on top of the wards of those already kept: each is paid in turn, on a copy of
/// the game, by the code that pays at resolution. Returned in that order, which is the order to settle the wards in.
pub(crate) fn ward_picks(g: &Game, actor: PlayerId, ranked: &[(PermId, usize)], max: &[usize]) -> Vec<PermId> {
    picks(g, actor, ranked, max, false).into_iter().map(|x| x.0).collect()
}

/// `ward_picks` for up to n targets of one kind
pub(crate) fn pick_n(g: &Game, actor: PlayerId, best_first: &[PermId], n: usize) -> Vec<PermId> {
    let ranked: Vec<(PermId, usize)> = best_first.iter().map(|&m| (m, 0)).collect();
    ward_picks(g, actor, &ranked, &[n])
}

/// can actor target all of these at once: every ward paid on top of those before it
pub(crate) fn pays_all(g: &Game, actor: PlayerId, ms: &[PermId]) -> bool {
    pick_n(g, actor, ms, ms.len()).len() == ms.len()
}

/// one target for each of the groups, every one mandatory ("target artifact, target creature ..."; one permanent may
/// be the target of two of them): in the groups' order, or None if they cannot all be paid for. Unwarded candidates
/// are tried first when the best ones cannot be.
pub(crate) fn ward_picks_each(g: &Game, actor: PlayerId, groups: &[Vec<PermId>]) -> Option<Vec<PermId>> {
    let mut ranked: Vec<(PermId, usize)> =
        groups.iter().enumerate().flat_map(|(i, ms)| ms.iter().map(move |&m| (m, i))).collect();
    let max = vec![1; groups.len()];
    for unwarded_first in [false, true] {
        if unwarded_first {
            ranked.sort_by_key(|&(m, i)| (i, has_ward(g, m)));
        }
        let got = picks(g, actor, &ranked, &max, true);
        if got.len() == groups.len() {
            let mut out = got;
            out.sort_by_key(|x| x.1);
            return Some(out.into_iter().map(|x| x.0).collect());
        }
    }
    None
}

fn picks(g: &Game, actor: PlayerId, ranked: &[(PermId, usize)], max: &[usize], again: bool) -> Vec<(PermId, usize)> {
    let mut left = max.to_vec();
    let mut paid: Option<Game> = None;
    let mut out: Vec<(PermId, usize)> = vec![];
    // a person is asked as the wards are settled: here only what their mana can pay for together (a copy of the game
    // would pay as the AI does, and not from their pool)
    let person = crate::human::is_human(g, actor);
    let mut mana = 0;
    for &(m, group) in ranked {
        if left[group] == 0 || out.iter().any(|x| x.0 == m && (!again || x.1 == group)) {
            continue;
        }
        let now = paid.as_ref().unwrap_or(g);
        // (a ward already paid for this spell or ability is not paid again)
        if now.perm(m).owner != actor
            && has_ward(now, m)
            && crate::engine::damage::ward_paid(now, actor, m) != Some(true)
        {
            if person {
                let n = mana + mana_ward(g, m);
                if n > 0 && !crate::human::mana::can_tap_to_pay(g, actor, n, "") {
                    continue;
                }
                mana = n;
                left[group] -= 1;
                out.push((m, group));
                continue;
            }
            let mut next = crate::impls::near_death::copy_of(now);
            // as `damage::targeted` settles them: one event, what a payment triggers waits for its end
            next.resolving += 1;
            next.dmg_event.get_or_insert_with(Default::default);
            if !matches!(crate::engine::damage::ward(&mut next, actor, m), Ok(true)) {
                continue;
            }
            paid = Some(next);
        }
        left[group] -= 1;
        out.push((m, group));
    }
    out
}

/// The board as it is once `p` has paid for the spell it is about to cast (`pay`): what is left for the wards of its
/// targets. g itself when no opponent's permanent has a ward; None if `pay` cannot pay.
pub(crate) fn once_paid(g: &Game, p: PlayerId, pay: impl FnOnce(&mut Game) -> Res<bool>) -> Option<Cow<'_, Game>> {
    if !g.opps(p).any(|q| g.player(q).perms.iter().chain(&g.player(q).lands).any(|&m| has_ward(g, m))) {
        return Some(Cow::Borrowed(g));
    }
    let mut paid = crate::impls::near_death::copy_of(g);
    paid.resolving += 1; // nothing the payment triggers resolves before the spell is cast
    matches!(pay(&mut paid), Ok(true)).then_some(Cow::Owned(paid))
}

/// `once_paid` for how much a card is worth casting, which is also asked when nobody is about to cast it (a tutor, a
/// discard): the board as it is when its cost cannot be paid now
pub(crate) fn once_cast(g: &Game, p: PlayerId, c: CardId) -> Cow<'_, Game> {
    once_paid(g, p, |g| pay_printed(g, p, c)).unwrap_or(Cow::Borrowed(g))
}

/// pay c's cost (a spell with no X, for `once_paid`)
pub(crate) fn pay_printed(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let (gn, pips) = cost_of(g, p, c).parts();
    let paid = can_pay_price(g, p, c, gn, &pips, false) && pay_price(g, p, c, gn, &pips, false)?;
    // on the stack now: not a card a discard ward could take
    if let Some(i) = g.player(p).hand.iter().position(|&x| x == c) {
        g.player_mut(p).hand.remove(i);
    }
    Ok(paid)
}

// ================================================================== Ward—Sacrifice N permanents
/// The cards with "Ward—Sacrifice N permanents" (any permanents, lands and Treasure, Food, Clue and Blood tokens included),
/// by name, with N. Ulamog, the Defiler's "Ward—Sacrifice two permanents" uses the same path.
/// Valgavoth's nonland version is `t12_kaalia_sythis::sac_ward`.
pub const SAC_WARDS: &[(&str, usize)] = &[("Emrakul, the Exigent Doom", 3), ("Ulamog, the Defiler", 2)];

/// PROVISIONAL: what the AI counts as lost with a token it sacrifices (a Treasure is worth the most: it is mana)
const WARD_TOKEN_WORTH: [(&str, f64); 4] = [("Food", 0.3), ("Blood", 0.3), ("Clue", 0.6), ("Treasure", 1.0)];
/// PROVISIONAL: what a land the AI sacrifices to a ward counts as lost, while it keeps more than `WARD_KEEP_LANDS`
const WARD_LAND_WORTH: f64 = 1.5;
/// PROVISIONAL: the AI sacrifices no land to a ward that would leave it fewer lands than this
pub const WARD_KEEP_LANDS: usize = 4;

/// N, if m has a sacrifice-N-permanents ward
pub fn sac_ward_n(g: &Game, m: PermId) -> Option<usize> {
    if !crate::engine::chars::abilities_on(g, m) {
        return None;
    }
    let name = &*g.perm(m).name;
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
