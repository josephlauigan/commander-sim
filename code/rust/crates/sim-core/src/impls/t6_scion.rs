//! Scion of the Ur-Dragon's dragon line for JD's `scion_retired` deck (rust/agents/scion-goldfish.md, Part 3), and Prismari,
//! the Inspiration. Oracle text (data/scryfall_cache.json):
//!
//! - **Scion of the Ur-Dragon**: "{2}: Search your library for a Dragon permanent card and put it into your graveyard.
//!   If you do, Scion of the Ur-Dragon becomes a copy of that card until end of turn. Then shuffle." No {T}: it works
//!   the turn Scion enters. Rulings: once it is a copy it has lost this ability for the turn, but activations already
//!   on the stack still resolve (several can be stacked first); taking the card out of the graveyard does not end
//!   the copy.
//! - **Prismari, the Inspiration** ({5}{U}{R}, 7/7 flying Elder Dragon): "Ward—Pay 5 life. Instant and sorcery spells
//!   you cast have storm."
//!
//! The copy: Mirage Mirror's machinery (`alela::set_face`): the permanent's card becomes the Dragon's (name, body,
//! keywords, card code), so the Dragon's hooks fire for it (Ancient Copper Dragon's Treasures, Korvold's sacrifice and
//! draws, Prismari's storm) and Scion's own ability (registered on Scion's card) is gone. Scion's card stays in `phys`
//! (it is still the commander: it goes to the command zone if it leaves). `copy_revert` ends the copy as the next
//! turn starts (after the end step and its window, the cleanup in effect).
//!
//! Prismari's storm: a cast trigger of each Prismari (or Scion as Prismari): an instant or sorcery its controller
//! casts is copied once per spell cast before it this turn. A storm card (Brain Freeze) gets this as a second storm
//! trigger: its copies mill 3 each, on the targets after the ones its own storm uses.
//!
//! The Scion AI (`scion_options`, deck `scion_retired`; the pool's Ur-Dragon decks keep their Rivaz use, and JD's `scion`
//! seat, where Scion is the commander, has `urdragon_options` below):
//! before combat on its own turn, with {2} spare and Scion able to attack, become Ancient Copper Dragon (a d20 of Treasures when it
//! connects); with Copper gone and a Treasure to feed it, Korvold. Prismari is fetched only as a step of the storm line
//! (`t6_combos_scion.rs`), where its storm wins the game.

use crate::cards::CardDb;
use crate::engine::cast::castable;
use crate::engine::cast::copy_spell;
use crate::engine::life::lose_life;
use crate::engine::mana::{can_pay, cost_of, next_turn_mana, pay};
use crate::engine::reserve::{self, Later};
use crate::engine::stack::{ability_window, trigger_window};
use crate::engine::values::{epow, has_type};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::intern;
use crate::tag::Tag;

pub const SCION: &str = "Scion of the Ur-Dragon";
pub const PRISMARI: &str = "Prismari, the Inspiration";
pub const COPPER: &str = "Ancient Copper Dragon";
pub const KORVOLD: &str = "Korvold, Fae-Cursed King";
pub const GNAWBONE: &str = "Old Gnawbone";

/// the Dragons the AI fetches, by option argument
const FETCH: [&str; 3] = [COPPER, KORVOLD, PRISMARI];

/// the Dragons the `scion` seat copies to attack, in the order they are compared (a tie goes to the earlier name)
const URD_COPY: [&str; 3] = [super::t45_urdragon::UR_DRAGON, GNAWBONE, super::t45_urdragon::BRASS];

/// the `Tag::Rean` kinds `ai/pool.rs` casts (the reanimation spells the `scion` seat bins a target for)
const REAN_KINDS: [&str; 4] = ["animate", "reanimate", "evil", "zombify"];

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

/// is permanent m a Scion that is a copy right now
pub fn is_copy(g: &Game, m: PermId) -> bool {
    g.perm(m).data.truthy(DataKey::ScionCopy)
}

/// p's Scion of the Ur-Dragon on the battlefield as itself (with its ability)
pub fn scion_of(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && g.perm(m).cd.is_some_and(|c| cname(g, c) == SCION))
}

/// p controls a Prismari (the card, or Scion as a copy of it): its instants and sorceries have storm
pub fn prismari_on(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && g.perm(m).cd.is_some_and(|c| cname(g, c) == PRISMARI))
}

/// a Dragon permanent card of this name in p's library
fn dragon_in_lib(g: &Game, p: PlayerId, name: &str) -> Option<CardId> {
    crate::engine::zones::searchable(g, p).into_iter().find(|&c| {
        let d = g.db.get(c);
        &*d.name == name && d.perm && super::t45_urdragon::dragon_card(g, c)
    })
}

/// Scion (permanent m) becomes a copy of card cd until end of turn; a second copy replaces the first (the newest
/// copy effect wins), and Scion's card stays in `phys`
pub fn become_copy(g: &mut Game, m: PermId, cd: CardId) {
    let own = if is_copy(g, m) { g.perm(m).phys } else { g.perm(m).cd };
    crate::impls::alela::set_face(g, m, cd);
    let x = g.perm_mut(m);
    x.phys = own;
    x.data.set(DataKey::ScionCopy, Val::Bool(true));
    crate::glog!(g, "    Scion of the Ur-Dragon becomes a copy of {}", cname(g, cd));
}

/// engine/turn.rs, at the start of every turn: Scion's copies end ("until end of turn")
pub fn copy_revert(g: &mut Game) {
    for i in 0..g.perms.len() {
        let m = PermId(i as u32);
        if !g.perm(m).data.truthy(DataKey::ScionCopy) {
            continue;
        }
        g.perm_mut(m).data.remove(DataKey::ScionCopy);
        if !g.perm(m).on_bf {
            continue;
        }
        if let Some(own) = g.perm(m).phys {
            crate::impls::alela::set_face(g, m, own);
            g.perm_mut(m).phys = None;
        }
    }
}

/// Activate Scion's {2} once per name in `dragons`, all put on the stack before any resolves (so all resolve even
/// though the first to resolve takes the ability away); they resolve last first, each searching for its Dragon
/// (if it is still in the library), putting it into the graveyard and making Scion a copy of it, then shuffling.
/// False if Scion can't activate (not itself, or the mana for every activation isn't there).
pub fn activate(g: &mut Game, src: PermId, p: PlayerId, dragons: &[&str]) -> Res<bool> {
    let k = dragons.len() as u32;
    let own = g.perm(src).cd.is_some_and(|c| cname(g, c) == SCION);
    if k == 0 || !live(g, src) || g.perm(src).owner != p || !own || !can_pay(g, p, 2 * k, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2 * k, "", false)?.ok() {
        return Ok(false);
    }
    for name in dragons.iter().rev() {
        crate::glog!(g, "  {} activates Scion of the Ur-Dragon: search for {name}", g.player(p).name);
        let label = format!("search for {name}, become a copy of it");
        if !ability_window(g, p, Some(src), &label, None, None)? || g.over {
            continue; // countered (Stifle)
        }
        let want = dragon_in_lib(g, p, name);
        let it = |_: &Game, x: CardId| Some(x) == want;
        let got = crate::engine::zones::search_cards(g, p, 1, "Scion of the Ur-Dragon", &it, &mut |_, cs| cs.to_vec())?;
        if let Some(&c) = got.first() {
            g.player_mut(p).gy.push(c);
            g.player_mut(p).stat(intern(&format!("scion|act|{name}")), 1);
            if live(g, src) {
                become_copy(g, src, c);
            }
        }
    }
    Ok(true)
}

/// the AI's Scion activation (deck `scion_retired`): precombat on its own turn, Scion untapped and able to attack, {2}
/// spare: Ancient Copper Dragon (its combat damage makes a d20 of Treasures); with Copper gone and a Treasure for
/// Korvold's attack trigger to sacrifice, Korvold (a card per sacrifice). Prismari only as a step of the storm line.
pub fn scion_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if post != Some(false)
        || g.active != Some(p)
        || x.owner != p
        || !live(g, src)
        || x.sick
        || x.tapped
        || is_copy(g, src)
        || !can_pay(g, p, 2, "", false)
        || g.opps(p).next().is_none()
    {
        return Ok(vec![]);
    }
    let pick = if dragon_in_lib(g, p, COPPER).is_some() {
        Some((0, 4.0))
    } else if dragon_in_lib(g, p, KORVOLD).is_some() && g.player(p).treasures >= 1 {
        Some((1, 2.0))
    } else {
        None
    };
    let Some((i, u)) = pick else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: u,
        label: format!("Scion of the Ur-Dragon: become {}", FETCH[i]),
        act: Some(Action::Ability { src, f: scion_go, arg: i as i64 }),
    }])
}

fn scion_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let name = FETCH[(arg as usize).min(FETCH.len() - 1)];
    activate(g, src, p, &[name])
}

// ------------------------------------------------------------------ the `scion` seat (Scion is its commander)
// Scion copies a Dragon on its own turn before combat, and bins a reanimation target: at the end step before its turn
// (a legendary one too: the copy has ended by then) or, for a nonlegendary one only, in its own main phase (a legendary
// card put onto the battlefield while Scion is a copy of it would meet the legend rule and send Scion to the command zone).

/// permanent m is a creature of p's that could attack now
fn ready(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    live(g, m) && g.is_creature(m) && x.owner == p && !x.tapped && !crate::engine::combat::tap_sick(g, m) && !x.noatk
}

/// p has a live permanent named `name` (a legendary copy target already there is skipped: the legend rule)
fn controls_named(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && g.perm(m).cd.is_some_and(|c| cname(g, c) == name))
}

/// what The Ur-Dragon's attack trigger would put onto the battlefield from the hand now (as `ur_attack` picks it): a
/// land 1.5, else `free_worth`
fn drop_worth(g: &Game, p: PlayerId) -> f64 {
    let cs: Vec<CardId> = g
        .player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).land || (g.db.get(c).perm && !g.db.get(c).has_subtype("aura")))
        .collect();
    match super::t45_urdragon::ur_pick(g, p, &cs) {
        None => 0.0,
        Some(c) if g.db.get(c).land => 1.5,
        Some(c) => super::t45_urdragon::free_worth(g, c),
    }
}

/// the first reanimation spell in p's hand that `ai/pool.rs` casts, and its kind (none under Soulless Jailer)
pub fn rean_spell(g: &Game, p: PlayerId) -> Option<(CardId, &'static str)> {
    if crate::impls::t45_winota::jailed(g) {
        return None;
    }
    g.player(p).hand.iter().copied().find_map(|c| {
        let k = g.db.get(c).tags.str(Tag::Rean)?;
        (REAN_KINDS.contains(&k) && castable(g, p, c, "hand")).then(|| (c, intern(k)))
    })
}

/// the Dragon creature card in p's library worth putting into the graveyard for a spell of this kind: what
/// `decks::rean_targets` would list (bomb value 4 or more), life-filtered for Reanimate; never Tiamat (her search is "if
/// you cast it"); a legendary card only if `legendary_ok`, and not one p already controls
pub fn rean_pick(g: &Game, p: PlayerId, kind: &str, legendary_ok: bool) -> Option<(CardId, f64)> {
    let mut best: Option<(CardId, f64)> = None;
    for &c in &g.player(p).library {
        let d = g.db.get(c);
        if !super::t45_urdragon::dragon_creature_card(g, c) || &*d.name == super::t45_urdragon::TIAMAT {
            continue;
        }
        let leg = d.tag(Tag::Leg);
        if (leg && (!legendary_ok || controls_named(g, p, &d.name)))
            || (kind == "reanimate" && g.player(p).life - (d.cmc as i32) < 12)
        {
            continue;
        }
        let v = crate::ai::seph_bval(g, p, c);
        if v >= 4.0 && best.is_none_or(|b| v > b.1) {
            best = Some((c, v));
        }
    }
    best
}

/// the best card a reanimation spell of this kind could take from a graveyard now
fn gy_best(g: &Game, p: PlayerId, kind: &str) -> f64 {
    crate::ai::decks::rean_targets(g, p, kind).first().map_or(0.0, |x| x.0)
}

/// the `scion` seat's Scion is a copy of this legendary card now: putting the card itself onto the battlefield would
/// meet the legend rule
pub fn copy_clash(g: &Game, p: PlayerId, c: CardId) -> bool {
    super::t45_urdragon_combos::scion_seat(g, p)
        && g.db.get(c).tag(Tag::Leg)
        && g.player(p)
            .perms
            .iter()
            .any(|&m| live(g, m) && is_copy(g, m) && g.perm(m).cd.is_some_and(|x| cname(g, x) == cname(g, c)))
}

/// The `scion` seat's Scion (JD's commander), for the hook on its card (`t45_urdragon::scion_options`).
/// - Main 1 or 2 of its own turn, {2} spare: (a) before combat with Scion able to attack, the best copy of The Ur-Dragon,
///   Old Gnawbone or Ancient Brass Dragon (Brass only while a graveyard holds a creature card); (b) with a reanimation spell in hand and its {2} more, a nonlegendary
///   target into the graveyard. The better of the two; (a) on a tie.
/// - The end-of-turn window before its turn: with a reanimation spell in hand and no graveyard target within 1.0 of the
///   best one in the library, that target (a legendary one too) into the graveyard.
pub fn urdragon_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p
        || !live(g, src)
        || !x.cd.is_some_and(|c| cname(g, c) == SCION)
        || is_copy(g, src)
        || g.opps(p).next().is_none()
        || !can_pay(g, p, 2, "", false)
        || crate::engine::repl::no_graveyard(g, p)
    {
        return Ok(vec![]);
    }
    let bin = |g: &Game, spell: CardId, t: CardId| {
        format!("Scion of the Ur-Dragon: {} into the graveyard (for {})", cname(g, t), cname(g, spell))
    };
    let Some(post) = post else {
        // the end-of-turn window before p's turn
        if g.active == Some(p) {
            return Ok(vec![]);
        }
        let Some((spell, kind)) = rean_spell(g, p) else { return Ok(vec![]) };
        if next_turn_mana(g, p) < g.db.get(spell).cmc {
            return Ok(vec![]);
        }
        let Some((t, v)) = rean_pick(g, p, kind, true) else { return Ok(vec![]) };
        if v <= gy_best(g, p, kind) + 1.0 {
            return Ok(vec![]);
        }
        let label = bin(g, spell, t);
        return Ok(vec![Opt {
            utility: 3.0,
            label,
            act: Some(Action::Ability { src, f: urd_go, arg: t.0 as i64 | (2 << 16) }),
        }]);
    };
    if g.active != Some(p) {
        return Ok(vec![]);
    }
    let attack_ready = post == false && !g.perm(src).tapped && !crate::engine::combat::tap_sick(g, src);
    // (a) the copy to attack with
    let mut copy: Option<(f64, Opt)> = None;
    if attack_ready {
        for name in URD_COPY {
            let Some(card) = dragon_in_lib(g, p, name) else { continue };
            if controls_named(g, p, name) {
                continue;
            }
            let others: Vec<PermId> =
                g.player(p).perms.iter().copied().filter(|&m| m != src && ready(g, p, m)).collect();
            let u = match name {
                // Brass returns creature cards from every graveyard: worth a copy only when one holds a creature card
                super::t45_urdragon::BRASS => {
                    if super::t45_urdragon::gy_creatures(g).is_empty() {
                        continue;
                    }
                    4.0
                }
                GNAWBONE => {
                    let power: i32 = 7 + others.iter().map(|&m| epow(g, m).max(0)).sum::<i32>();
                    (4.0 * power as f64 / 10.5).min(6.0)
                }
                _ => {
                    let n = 1 + others.iter().filter(|&&m| has_type(g, m, "dragon")).count();
                    3.0 + 0.75 * n as f64 + 0.25 * drop_worth(g, p).min(8.0)
                }
            };
            if copy.as_ref().is_none_or(|b| u > b.0) {
                let act = Some(Action::Ability { src, f: urd_go, arg: card.0 as i64 });
                copy = Some((u, Opt { utility: u, label: format!("Scion of the Ur-Dragon: become {name}"), act }));
            }
        }
    }
    // (b) a nonlegendary reanimation target into the graveyard now
    let mut now: Option<(f64, Opt)> = None;
    if let Some((spell, kind)) = rean_spell(g, p) {
        let cost = cost_of(g, p, spell);
        if can_pay(g, p, 2 + cost.generic(), cost.pips(), false)
            && let Some((t, v)) = rean_pick(g, p, kind, false)
            && v > gy_best(g, p, kind) + 1.0
        {
            let u = 0.6 * v + if attack_ready { 0.5 } else { 0.0 };
            let label = bin(g, spell, t);
            now = Some((
                u,
                Opt { utility: u, label, act: Some(Action::Ability { src, f: urd_go, arg: t.0 as i64 | (1 << 16) }) },
            ));
        }
    }
    Ok(match (copy, now) {
        (Some(a), Some(b)) => vec![if b.0 > a.0 { b.1 } else { a.1 }],
        (Some(o), None) | (None, Some(o)) => vec![o.1],
        (None, None) => vec![],
    })
}

/// `urdragon_options`' activation: arg is the Dragon's card id, with 0, 1 or 2 above bit 16 for a copy to attack, a bin
/// now or a bin at the end step (the stat)
fn urd_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId((arg & 0xffff) as u16);
    let name = cname(g, c).to_string();
    if dragon_in_lib(g, p, &name).is_none() {
        return Ok(false);
    }
    // a bin made for a reanimation spell now leaves that spell's mana (`reserve`)
    let rean = (arg >> 16 == 1).then(|| rean_spell(g, p)).flatten();
    let rest = rean.map(|(spell, _)| Later::spell(spell, &cost_of(g, p, spell))).into_iter().collect();
    let ok = reserve::keeping(g, p, rest, |g| activate(g, src, p, &[&name]))?;
    if ok {
        let kind = ["copy", "bin_now", "bin_eot"][((arg >> 16) as usize).min(2)];
        g.player_mut(p).stat(intern(&format!("scion|urd|{kind}")), 1);
    }
    Ok(ok)
}

/// Prismari: an instant or sorcery its controller casts has storm (one copy per spell cast before it this turn)
fn prismari_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let p = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != p || !(d.instant || d.sorcery) || !live(g, src) {
        return Ok(());
    }
    let n = crate::impls::mine::storm_count(g);
    if n <= 0 {
        return Ok(());
    }
    let ctx = match &g.cur_cast {
        Some((cc, ctx, _)) if *cc == c => Some(ctx.clone()),
        _ => None,
    };
    let name = cname(g, c).to_string();
    if !trigger_window(g, p, Some(src), &format!("storm: copy {name} {n} time(s)"), Some(6.0))? {
        return Ok(());
    }
    crate::glog!(g, "    Prismari's storm copies {name} {n} time(s)");
    if g.db.get(c).tags.has(crate::tag::Tag::Stormmill) {
        // a second storm trigger on Brain Freeze: n copies, three cards each, on the targets after the n + 1 its own
        // storm mills (one copy carries the count, as the card's own storm does)
        let mut cx = ctx.unwrap_or_default();
        cx.mill = cx.mill.iter().copied().skip(n as usize + 1).collect();
        cx.storm = Some(n - 1);
        return copy_spell(g, p, c, Some(&cx), false);
    }
    for _ in 0..n {
        copy_spell(g, p, c, ctx.as_ref(), false)?;
        if g.over || !g.player(p).alive {
            break;
        }
    }
    Ok(())
}

/// is m Prismari (or Scion as a copy of it), which has "Ward—Pay 5 life": a pure check
pub fn has_life_ward(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| cname(g, c) == PRISMARI) && crate::engine::chars::abilities_on(g, m)
}

/// "Ward—Pay 5 life" on Prismari (or Scion as a copy of it): the actor pays 5 life, or (at 5 life or less) the
/// spell is countered (false)
pub fn prismari_ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    if !has_life_ward(g, m) {
        return Ok(true);
    }
    if crate::human::is_human(g, actor) {
        if !crate::engine::mana::can_pay_life(g, actor, 5) {
            return Ok(false);
        }
        let prompt = format!("Ward (pay 5 life) on {}: pay 5 life, or the spell is countered?", g.perm(m).name);
        if !crate::human::choices::yes_no(g, actor, &prompt)? {
            return Ok(false);
        }
    } else if !crate::engine::mana::can_pay_life(g, actor, 5) || g.player(actor).life <= 5 {
        return Ok(false);
    }
    crate::glog!(g, "    {} pays 5 life for ward (Prismari)", g.player(actor).name);
    lose_life(g, actor, 5, Some(actor), "life", Some(false))?;
    Ok(true)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    if db.id(PRISMARI).is_some() {
        r.card(db, PRISMARI)?.cast = Some(prismari_cast);
    }
    Ok(())
}
