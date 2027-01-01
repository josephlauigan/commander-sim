//! --- generic-paths (2026-11-01): plays that only a deck's hand-written AI offered, for any deck holding the card.
//! The hand AI of eleven decks was deleted on 2026-11-01 (`documents/audit/phase4/hand-off-design.md`, "Deleted"); these
//! cards' only play path went with it. The audit and what was done per card: `documents/audit/phase4/generic-paths-2026-11-01.md`.
//!
//! - **Jace's Archivist** ({U}, {T}: each player discards their hand, then draws as many as the most anyone
//!   discarded): the wheel when it pays: a punisher of the opponents' draws or casts is out (Orcish Bowmasters,
//!   Sheoldred, the Apocalypse, Kaervek the Merciless), or p's hand is nearly empty against a full one. It was
//!   Sauron's hand AI (`decks::sauron_options`).
//! - **Yawgmoth's Will**: cast when the graveyard pays for it: a storm card (Brain Freeze, Grapeshot) with the mana
//!   to cast it after the Will, or three cheap spells that fit in the mana left. It was Kefka's hand AI
//!   (`kefka::will_options`, already written for "a deck that isn't built around it").
//! - **Susurian Voidborn**, **Haliya, Guided by Light**: cast from exile on a later turn after their warp (the warp itself
//!   is `kefka::voidborn_hand` and `t45_heliod_zur::haliya_hand`).
//!   It was Kefka's hand AI (`kefka::kefka_options`); `brain::hook_options` calls `exile_options`.

use crate::cards::CardDb;
use crate::engine::cast::cast_card;
use crate::engine::mana::{
    can_pay, can_pay_price, cost_of, pay_price, total_mana_spell,
};
use crate::engine::stack::trigger_window;
use crate::engine::values::has;
use crate::engine::zones::{discard_cards, draw, exile_perm};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::intern;
use crate::tag::Tag;

const ARCHIVIST: &str = "Jace's Archivist";
const WILL: &str = "Yawgmoth's Will";
const VOIDBORN: &str = "Susurian Voidborn";
const HALIYA: &str = "Haliya, Guided by Light";

fn human(g: &Game, p: PlayerId) -> bool {
    crate::human::is_human(g, p)
}

// ------------------------------------------------------------------ Jace's Archivist
/// is the wheel worth it for p now? An opponents' draw or cast punisher out, or p's hand nearly empty while some
/// hand at the table holds four or more
pub fn archivist_worth(g: &Game, p: PlayerId) -> bool {
    let most = g.players.iter().filter(|q| q.alive).map(|q| q.hand.len()).max().unwrap_or(0);
    let mine = g.player(p).hand.len();
    // Bowmasters pings each extra draw; Sheoldred drains each; refilled opponents cast into Kaervek, and into Sauron
    // (an Orc for each spell)
    has(g, p, Tag::Bowmasters)
        || has(g, p, Tag::SheoA)
        || has(g, p, Tag::Kaervek)
        || (has(g, p, Tag::Sauron) && mine <= 2 && most >= 4)
        || (mine <= 1 && most >= 4)
}

/// the Archivist's {U}, {T}, on p's turn in a main phase
fn archivist_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if x.owner != p || x.tapped || x.sick || x.phased || post.is_none() || g.active != Some(p) || human(g, p) {
        return Ok(vec![]);
    }
    if crate::engine::values::stopped(g, ARCHIVIST)
        || g.player(p).arch_t == Some(g.player(p).turns)
        || !archivist_worth(g, p)
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], 0, "U")
    {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 5.0,
        label: "Jace's Archivist wheel".into(),
        act: Some(Action::Ability { src, f: archivist_go, arg: 0 }),
    }])
}

fn archivist_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let x = g.perm(src);
    if x.owner != p || !x.on_bf || x.tapped || x.sick || !archivist_worth(g, p) || !can_pay(g, p, 0, "U", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], 0, "U")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let t = g.player(p).turns;
    g.player_mut(p).arch_t = Some(t);
    crate::glog!(g, "  {} activates Jace's Archivist", g.player(p).name);
    crate::engine::stack::ability_run_w(
        g,
        p,
        Some(src),
        None,
        "each player discards their hand, then draws",
        None,
        None,
        0.0,
        |g, _| {
            let n = g
                .players
                .iter()
                .filter(|q| q.alive)
                .map(|q| crate::engine::values::hand_count(g, q.id))
                .max()
                .unwrap_or(0) as u32;
            let alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
            for &q in &alive {
                let hand = g.player(q).hand.clone();
                discard_cards(g, q, &hand)?;
            }
            for &q in &alive {
                if g.player(q).alive && !g.over {
                    draw(g, q, n, false)?;
                }
            }
            Ok(())
        },
    )?;
    Ok(true)
}

// ------------------------------------------------------------------ Yawgmoth's Will
/// is p's graveyard worth replaying now? The option's utility: a storm card (Brain Freeze, Grapeshot) with the mana
/// to cast it after the Will, or three cheap castable spells that fit in the mana left; never into an empty yard
pub fn will_value(g: &Game, p: PlayerId) -> Option<f64> {
    let w = g.db.id("Yawgmoth's Will")?;
    let pl = g.player(p);
    if pl.yawg || g.active != Some(p) || !crate::engine::mana::can_pay_cast(g, p, w, 2, "B") {
        return None;
    }
    let left = total_mana_spell(g, p, w, false).saturating_sub(3);
    let cost = |c: CardId| {
        let cost = cost_of(g, p, c);
        cost.total()
    };
    let rituals = pl
        .gy
        .iter()
        .filter(|&&c| matches!(&*g.db.get(c).name, "Dark Ritual" | "Cabal Ritual" | "Lotus Petal" | "Jeska's Will"))
        .count() as u32;
    let storm = pl.gy.iter().any(|&c| matches!(&*g.db.get(c).name, "Brain Freeze" | "Grapeshot"));
    if storm && left + 2 * rituals >= 2 {
        return Some(7.0);
    }
    let mut costs: Vec<u32> = pl
        .gy
        .iter()
        .filter(|&&c| {
            let d = g.db.get(c);
            !d.land && !d.tag(Tag::Rean) && !d.tag(Tag::Fill) && !d.tag(Tag::Yawg)
        })
        .map(|&c| cost(c))
        .collect();
    costs.sort_unstable();
    (costs.len() >= 3 && costs.iter().take(3).sum::<u32>() <= left).then_some(5.0)
}

fn will_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !g.player(p).hand.contains(&c) || human(g, p) {
        return Ok(vec![]);
    }
    Ok(will_value(g, p)
        .map(|u| Opt {
            utility: u,
            label: "Yawgmoth's Will (replay the graveyard)".into(),
            act: Some(Action::Plan { f: will_go, arg: c.0 as i64 }),
        })
        .into_iter()
        .collect())
}

fn will_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let w = CardId(arg as u16);
    if !g.player(p).hand.contains(&w) || will_value(g, p).is_none() {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, w, 2, "B")?.checked() {
        return Ok(false);
    }
    cast_card(g, p, w, "hand", Ctx::default())?;
    Ok(true)
}

// ------------------------------------------------------------------ Susurian Voidborn, Haliya
/// the warped Voidborn or Haliya in p's exile (exiled by its warp at an end step: `kefka::voidborn_end`,
/// `t45_heliod_zur::haliya_end`), castable for its mana cost on a later turn, on p's turn in a main phase
pub fn exile_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || human(g, p) {
        return Ok(vec![]);
    }
    let st = g.turn_stamp();
    let mut out = vec![];
    out.extend(may_cast_options(g, p)?);
    for (name, utility) in [(VOIDBORN, 4.5), (HALIYA, 4.0)] {
        let Some(&when) = g.player(p).flag_turn.get(&warp_flag(name)) else { continue };
        if when == st {
            continue;
        }
        let Some(c) = g.player(p).exile.iter().copied().find(|&c| &*g.db.get(c).name == name) else { continue };
        let cost = cost_of(g, p, c);
        // (cast from exile is a cast from the "lib" zone to the can_cast hooks: Drannith Magistrate stops it)
        if !crate::engine::cast::castable(g, p, c, "exile") || !can_pay_price(g, p, c, cost.generic(), cost.pips(), false) {
            continue;
        }
        out.push(Opt {
            utility,
            label: format!("{name} (from exile)"),
            act: Some(Action::Plan { f: warped_from_exile, arg: c.0 as i64 }),
        });
    }
    Ok(out)
}

/// the cards p may cast from their own exile for as long as they remain exiled (`ExileObj::may_cast`: Emrakul, the Exigent
/// Doom): in a main phase with an empty stack (a creature), affordable and allowed (Drannith Magistrate), worth what the
/// deck's AI gives the card in hand
fn may_cast_options(g: &Game, p: PlayerId) -> Res<Vec<Opt>> {
    let mut out = vec![];
    if !matches!(g.step, crate::state::Step::Main1 | crate::state::Step::Main2) || !g.stack.is_empty() {
        return Ok(out);
    }
    let s = crate::ai::brain::Situation::new(g, p);
    for (c, _) in g.player(p).exile.entries().filter(|(_, o)| o.may_cast) {
        let d = g.db.get(c);
        if !d.creature && !d.types.has(crate::cards::Types::ARTIFACT) && !d.types.has(crate::cards::Types::ENCHANTMENT)
        {
            continue; // (an instant or sorcery would be cast at its own time: nothing here needs it yet)
        }
        let (cg, cp) = cost_of(g, p, c).parts();
        if !crate::engine::cast::castable(g, p, c, "exile") || !can_pay_price(g, p, c, cg, &cp, false) {
            continue;
        }
        let Some(u) = crate::ai::brain::card_utility(g, p, &s, c) else { continue };
        out.push(Opt {
            utility: u,
            label: format!("{} (from exile)", d.name),
            act: Some(Action::Plan { f: warped_from_exile, arg: c.0 as i64 }),
        });
    }
    Ok(out)
}

// ------------------------------------------------------------------ warp: casting the exiled card on a later turn
/// The turn flag a warped creature's end-step exile leaves on its owner: Susurian Voidborn (`kefka`), Perigee Beckoner
/// (`sheoldred`) and Elrond's warpers (`blue_cards::warped_key`).
pub(crate) fn warp_flag(name: &str) -> crate::sym::Sym {
    match name {
        VOIDBORN => intern("voidborn_warped"),
        HALIYA => intern("haliya_warped"),
        "Perigee Beckoner" => intern("beckoner_warped"),
        _ => intern(&format!("elrond_warped_{name}")),
    }
}

/// p's warped cards in their exile that p may now cast for their mana cost: each was exiled by its warp on an earlier
/// turn (warp: "you may cast it from exile on a later turn"). Timing and mana are the caller's to check.
pub fn warped_in_exile(g: &Game, p: PlayerId) -> Vec<CardId> {
    let st = g.turn_stamp();
    let pl = g.player(p);
    pl.exile
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).has_kw("warp"))
        .filter(|&c| pl.flag_turn.get(&warp_flag(&g.db.get(c).name)).is_some_and(|&w| w != st))
        .chain(pl.exile.entries().filter(|(_, o)| o.may_cast).map(|(c, _)| c)) // Emrakul, the Exigent Doom: for as long as it is exiled
        .fold(vec![], |mut v, c| {
            if !v.contains(&c) {
                v.push(c);
            }
            v
        })
}

/// A warped permanent's delayed exile (Warp: "Exile this creature at the beginning of the next end step, then you may cast
/// it from exile on a later turn"), made by the cast as the spell resolved: it does not depend on the permanent's
/// abilities, and `caster` controls it. `turn::end_step` puts one `TrigAct::WarpExile` on the stack for each permanent
/// marked `DataKey::WarpExile` (captured as the step begins), together with the other beginning-of-end-step triggers
/// (Haliya's draw), so its controller orders them; it is probed like a hook, so it changes nothing before its window
/// (`end_step` removes the mark: used up either way). The card goes to its owner's exile (a commander to the command
/// zone: no later cast), and its owner may cast it on a later turn.
pub fn warp_exile(g: &mut Game, caster: PlayerId, m: PermId) -> Res {
    if !g.perm(m).on_bf || g.perm(m).phased {
        return Ok(());
    }
    let Some(c) = g.perm(m).cd else { return Ok(()) };
    let name = format!("exile the warped {}", g.db.get(c).name);
    if !trigger_window(g, caster, Some(m), &name, None)? || !g.perm(m).on_bf || g.perm(m).phased {
        return Ok(());
    }
    crate::glog!(g, "    {} (warp) is exiled", g.db.get(c).name);
    exile_perm(g, m)?;
    let owner = g.perm(m).orig;
    if g.player(owner).exile.contains(&c) {
        let (st, key) = (g.turn_stamp(), warp_flag(&g.db.get(c).name));
        g.player_mut(owner).flag_turn.insert(key, st);
    }
    Ok(())
}

/// a warped card leaves p's exile as p casts it (and is no longer waiting there)
pub fn warp_leaves_exile(g: &mut Game, p: PlayerId, c: CardId) {
    // the object p may cast for as long as it remains exiled (Emrakul, the Exigent Doom) is the one cast, not the oldest
    // copy of the card; the land it gave "{T}: Add {C}{C}" loses it now that the card is cast from exile (after the cost
    // was paid, so the land could pay for it), and the cast counts as one from exile
    if let Some(&(_, id)) = g.player(p).exile.may_cast_ids().iter().find(|x| x.0 == c) {
        if let Some(i) = g.player(p).exile.find(id) {
            g.player_mut(p).exile.remove(i);
        }
        crate::impls::exigent_doom::grant_ends(g, p, id);
        crate::impls::t45_prosper::mark_exile_cast(g, p, c);
        return;
    }
    let key = warp_flag(&g.db.get(c).name);
    let pl = g.player_mut(p);
    pl.exile.take(c);
    pl.flag_turn.shift_remove(&key);
}

fn warped_from_exile(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let cost = cost_of(g, p, c);
    if !g.player(p).exile.contains(&c)
        || !crate::engine::cast::castable(g, p, c, "exile")
        || !can_pay_price(g, p, c, cost.generic(), cost.pips(), false)
    {
        return Ok(false);
    }
    let mut ctx = Ctx::default();
    if !crate::impls::vivi_cards::free_choices(g, p, c, "lib", &mut ctx)?
        || crate::ai::guards::kills_caster(g, p, c, |h| warped_from_exile(h, p, arg))
    {
        return Ok(false); // not cast: nothing is paid and it stays in exile, still warped
    }
    if !pay_price(g, p, c, cost.generic(), cost.pips(), false)? {
        return Ok(false);
    }
    warp_leaves_exile(g, p, c);
    g.cleared = Some(c);
    cast_card(g, p, c, "lib", ctx)?;
    Ok(true)
}

// ================================================================== registry
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, ARCHIVIST)?.options = Some(archivist_options);
    r.card(db, WILL)?.hand_options = Some(will_options);
    Ok(())
}
