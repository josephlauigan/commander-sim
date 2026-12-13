//! The cards that cast from a graveyard (--- gycast, P2a). The model, the prices and the casts are `engine::gycast`; this file
//! is each card's hooks.
//!
//! - **Emet-Selch of the Third Seat**: "Spells you cast from your graveyard cost {2} less to cast." A `cost` hook: every
//!   cast from the graveyard the engine prices (`cost_of_x`, `cost_of_alt`: flashback, escape, Yawgmoth's Will, Lurrus ...)
//!   sees it, once for each Emet-Selch its controller has, on top of the other reductions and taxes (CR 601.2f: the reduction
//!   takes generic mana only, never below {0}). The recast trigger is the later P2b PR.
//! - **Lurrus of the Dream-Den** and **Noctis, Prince of Lucis**: the permission is `gycast::ways`; here the AI's option, one
//!   for each source (the card it likes best), cast through `gycast::ai_cast`. A person casts from the graveyard menu
//!   (`human::legal`, `GyKind::Way`), so the hook offers a person nothing.
//! - **Rona, Sheoldred's Faithful**: the discard way is on Rona's own graveyard hook (the AI); the cast trigger is compiled.
//!
//! AI (PROVISIONAL, `engine::gycast` constants): an option is the card's `card_utility` less the way's price; a way that
//! pays life only above `PHYREXIAN_LIFE_FLOOR`.

use crate::ai::brain::{Situation, card_utility};
use crate::cards::CardDb;
use crate::engine::gycast::{self, GyWay, Way};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

const EMET: &str = "Emet-Selch of the Third Seat";
pub const LURRUS: &str = "Lurrus of the Dream-Den";
pub const NOCTIS: &str = "Noctis, Prince of Lucis";
pub const RONA: &str = "Rona, Sheoldred's Faithful";

// ------------------------------------------------------------------ Emet-Selch
/// the generic mana off a spell its controller casts from a graveyard
fn emet_cost(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    if g.perm(src).owner == caster && gycast::from_gy(g, caster, c) { -2 } else { 0 }
}

// ------------------------------------------------------------------ Lurrus and Noctis (the AI's options)
/// the AI's best graveyard cast under source `src` (Lurrus or Noctis): the card whose `card_utility` less the way's price is
/// highest. `post`: None is the end-of-turn window, where nothing here is cast (a permanent spell without flash is a sorcery
/// and Lurrus works on its controller's turn)
fn source_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>, noctis: bool) -> Res<Vec<Opt>> {
    if post.is_none() || crate::human::is_human(g, p) || g.perm(src).owner != p || g.active != Some(p) {
        return Ok(vec![]);
    }
    let cs: Vec<CardId> = g.player(p).gy.clone();
    let mut cands: Vec<(CardId, GyWay)> = vec![];
    for c in cs {
        for w in gycast::ways(g, p, c) {
            let mine = match w.way {
                Way::Lurrus(m) => !noctis && m == src,
                Way::Noctis(m) => noctis && m == src,
                Way::Rona => false,
            };
            if mine && gycast::ai_life_ok(g, p, &w) && !crate::ai::brain::special(g, c) {
                cands.push((c, w));
            }
        }
    }
    if cands.is_empty() {
        return Ok(vec![]);
    }
    let s = Situation::new(g, p);
    let mut best: Option<(f64, CardId, GyWay)> = None;
    for (c, w) in cands {
        let Some(x) = gycast::ai_x(g, p, c, &w) else { continue };
        let (gn, pips) = gycast::price(g, p, c, x);
        if !crate::engine::cast::castable(g, p, c, "mgy") || !gycast::affordable(g, p, c, gn, &pips) {
            continue;
        }
        let Some(u) = card_utility(g, p, &s, c) else { continue };
        let u = u - gycast::ai_penalty(g, c, &w);
        if best.as_ref().is_none_or(|b| u > b.0) {
            best = Some((u, c, w));
        }
    }
    let Some((u, c, w)) = best else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: u,
        label: format!("{} from the graveyard ({})", g.db.get(c).name, gycast::label(g, &w)),
        act: Some(Action::Ability { src, f: source_go, arg: c.0 as i64 }),
    }])
}

fn lurrus_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    source_options(g, src, p, post, false)
}

fn noctis_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    source_options(g, src, p, post, true)
}

/// cast the card under the permission of `src` (a Lurrus or a Noctis)
fn source_go(g: &mut Game, src: crate::ids::PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if g.perm(src).owner != p {
        return Ok(false);
    }
    let Some(w) = gycast::ways(g, p, c).into_iter().find(|w| matches!(w.way, Way::Lurrus(m) | Way::Noctis(m) if m == src))
    else {
        return Ok(false);
    };
    gycast::ai_cast(g, p, c, &w)
}

// ------------------------------------------------------------------ Rona
/// "You may cast this card from your graveyard by discarding two cards in addition to paying its other costs." The AI casts
/// her in a main phase when it has the cards to spare (the same worth test Demonic Embrace's discard uses)
fn rona_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || crate::human::is_human(g, p) || g.active != Some(p) {
        return Ok(vec![]);
    }
    let Some(w) = gycast::ways(g, p, c).into_iter().find(|w| w.way == Way::Rona) else { return Ok(vec![]) };
    let Some(x) = gycast::ai_x(g, p, c, &w) else { return Ok(vec![]) };
    let (gn, pips) = gycast::price(g, p, c, x);
    if !crate::engine::cast::castable(g, p, c, "mgy") || !gycast::affordable(g, p, c, gn, &pips) {
        return Ok(vec![]);
    }
    let s = Situation::new(g, p);
    let Some(u) = card_utility(g, p, &s, c) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: u - gycast::ai_penalty(g, c, &w),
        label: "Rona, Sheoldred's Faithful (graveyard, discarding two cards)".into(),
        act: Some(Action::Plan { f: rona_go, arg: c.0 as i64 }),
    }])
}

fn rona_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some(w) = gycast::ways(g, p, c).into_iter().find(|w| w.way == Way::Rona) else { return Ok(false) };
    gycast::ai_cast(g, p, c, &w)
}

// ------------------------------------------------------------------ Noctis and Tergrid's Lantern (a person only)
/// Noctis lets a person cast Tergrid's Lantern (the artifact back face of Tergrid, God of Fright, {3}{B}) from the graveyard
/// by paying 3 life; the Lantern enters with a finality counter. The card in the graveyard is Tergrid (the permanent is the
/// engine-made Lantern with Tergrid as its `phys`, as `opp_discard::lantern_go` makes it). The graveyard is Tergrid's, so
/// the price is the Lantern's {3}{B} as the base of the pipeline (`cost_of_alt`: Emet-Selch's {2} and every tax apply). The
/// AI never casts the back face of Tergrid (its policy, `opp_discard`), so only a person is offered it.
fn tergrid_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !crate::human::is_human(g, p) || lantern_block(g, p, c).is_some() {
        return Ok(vec![]);
    }
    let Some(l) = g.db.id(crate::impls::opp_discard::LANTERN) else { return Ok(vec![]) };
    let (gn, pips) = lantern_price(g, p, c, l);
    Ok(vec![Opt {
        utility: 1.0,
        label: format!(
            "Tergrid's Lantern ({}): the back face from the graveyard (Noctis: 3 life, finality counter)",
            crate::human::mana::cost_text(gn, &pips)
        ),
        act: Some(Action::Plan { f: lantern_gy_go, arg: c.0 as i64 }),
    }])
}

/// What p pays to cast Tergrid's Lantern from the graveyard card c: {3}{B} as the base of the pipeline, priced as the artifact
/// spell it is (the Lantern's card `l`, so Thalia's and the artifact taxes and reducers see an artifact, not Tergrid's
/// creature face), with Emet-Selch's {2} off for each of p's Emet-Selch: its hook asks where the card is, and `l` is in no
/// zone, so the reduction is applied here for the card in the graveyard (c), then the Trinisphere minimum again.
fn lantern_price(g: &Game, p: PlayerId, c: CardId, l: CardId) -> (u32, String) {
    let (gn, pips) = crate::engine::mana::cost_of_alt(g, p, l, 3, "B");
    let off = 2 * gycast::sources(g, p, EMET).len() as u32 * gycast::from_gy(g, p, c) as u32;
    let mut gn = gn.saturating_sub(off);
    if off > 0 && !g.hooks.is_empty() {
        let floor = crate::engine::hooks::max_min_cost(g, p, l);
        gn = gn.max((floor as u32).saturating_sub(pips.chars().count() as u32));
    }
    (gn, pips)
}

/// why p can't cast the Lantern from the graveyard card c now (None: they can)
fn lantern_block(g: &Game, p: PlayerId, c: CardId) -> Option<&'static str> {
    use crate::engine::mana::{can_pay_life, can_pay_spell};
    let Some(l) = g.db.id(crate::impls::opp_discard::LANTERN) else { return Some("no Lantern") };
    if !gycast::from_gy(g, p, c) || !g.player(p).perms.iter().any(|&m| gycast::noctis_live(g, p, m)) {
        return Some("no Noctis");
    }
    let (gn, pips) = lantern_price(g, p, c, l);
    if !can_pay_life(g, p, 3) || !can_pay_spell(g, p, l, gn, &pips, false) || !crate::engine::cast::castable(g, p, l, "mgy")
    {
        return Some("can't pay");
    }
    None
}

fn lantern_gy_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    use crate::engine::cast::on_cast;
    use crate::engine::mana::pay_spell;
    use crate::engine::stack::counter_window_by;
    use crate::engine::zones::{Enter, enter};
    let c = CardId(arg as u16);
    if lantern_block(g, p, c).is_some() {
        return Ok(false);
    }
    let l = g.db.id(crate::impls::opp_discard::LANTERN).unwrap();
    let (gn, pips) = lantern_price(g, p, c, l);
    if !pay_spell(g, p, l, gn, &pips, false)? {
        return Ok(false);
    }
    crate::impls::partials::remove_card(&mut g.player_mut(p).gy, c);
    crate::engine::life::lose_life(g, p, 3, Some(p), "life", None)?;
    g.player_mut(p).spells_this_turn += 1;
    crate::glog!(g, "  {} casts Tergrid's Lantern from the graveyard (Noctis)", g.player(p).name);
    on_cast(g, p, l)?;
    let (ok, by) = counter_window_by(g, p, l, 3.0, vec![])?;
    if !ok {
        // countered: the card (Tergrid) goes where the counter sends it, the graveyard for an ordinary counter
        crate::engine::cast::countered_to_zone(g, p, c, "mgy", &crate::state::Ctx::default(), by)?;
        return Ok(true);
    }
    let m = enter(g, p, l, Enter { was_cast: true, sick: false, finality: true, ..Enter::default() })?;
    g.perm_mut(m).phys = Some(c);
    Ok(true)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, EMET)?.cost = Some(emet_cost);
    r.card(db, LURRUS)?.options = Some(lurrus_options);
    r.card(db, NOCTIS)?.options = Some(noctis_options);
    r.card(db, RONA)?.gy_options = Some(rona_options);
    r.card(db, "Tergrid, God of Fright // Tergrid's Lantern")?.gy_options = Some(tergrid_options);
    Ok(())
}
